use harness_core::{
    Capability, CapabilityKind, Event, Extensions, Host, McpServer, McpTransport, Message,
    OpenAiProvider, Operation, Permission, Provider, Reply, ToolCall, ToolSpec, ToolStatus,
    TurnInput, run_session,
};
use serde_json::{Value, json};
use std::{collections::VecDeque, path::Path, sync::Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Trace(Mutex<Vec<Event>>);
impl Host for Trace {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
    async fn approve(&self, _: Permission) -> bool {
        true
    }
}

fn adapters(no_profile: bool) -> Extensions {
    let mut extensions = Extensions {
        source_routing: true,
        defer_builtin_tools: true,
        context_window: Some(65_536),
        ..Extensions::default()
    };
    for (id, label, metadata) in [
        (
            "browser",
            "Test Browser",
            json!({"kind":"browser","operations":["render"],"browser_tools":{"render_page":"render"}}),
        ),
        (
            "notes",
            "Test Notes",
            json!({"kind":"native_app","operations":["read"],"native_tools":{"read_window":"read"}}),
        ),
    ] {
        let mut args = vec!["surface_adapter.py".into(), id.into()];
        if no_profile {
            args.push("--no-profile".into());
        }
        extensions.servers.push(McpServer {
            id: id.into(),
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            transport: McpTransport::Stdio {
                command: "python3".into(),
                args,
                env: Default::default(),
            },
        });
        extensions.capabilities.push(Capability {
            id: id.into(),
            label: label.into(),
            enabled: true,
            profile: serde_json::from_value(metadata).unwrap(),
        });
    }
    extensions
}

async fn turn(
    provider: &impl Provider,
    prompt: &str,
    extensions: Extensions,
) -> (Vec<Event>, String) {
    let trace = Trace::default();
    let result = run_session(
        provider,
        None,
        &[],
        TurnInput {
            id: "surface".into(),
            prompt: prompt.into(),
            plan: false,
        },
        &trace,
        CancellationToken::new(),
        extensions,
    )
    .await
    .unwrap();
    let answer = match result.messages.last() {
        Some(Message::Assistant(reply)) => reply.text.clone(),
        _ => String::new(),
    };
    (trace.0.into_inner().unwrap(), answer)
}

struct Script(Mutex<VecDeque<Vec<ToolCall>>>);
impl Provider for Script {
    async fn complete(
        &self,
        _: &[Message],
        _: &[ToolSpec],
        _: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        Ok(match self.0.lock().unwrap().pop_front() {
            Some(calls) => Reply {
                calls,
                ..Default::default()
            },
            None => Reply {
                text: "Finished.".into(),
                ..Default::default()
            },
        })
    }
}
fn call(id: &str, name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: name.into(),
        arguments: arguments.to_string(),
    }
}

#[tokio::test]
async fn native_actions_require_the_returned_schema_on_the_same_route() {
    let route = |id| {
        call(
            id,
            "route_source",
            json!({"source":"native_app","operation":"read","service":"Test Notes","target":"Test Notes window"}),
        )
    };
    let invoke = |id, route, name| {
        call(
            id,
            "mcp_call",
            json!({"server":"notes","route_id":route,"name":name,"arguments":{"view_mode":"amber-41"}}),
        )
    };
    let provider = Script(Mutex::new(VecDeque::from([
        vec![route("route-one"), route("route-two")],
        vec![
            call(
                "discover",
                "mcp_tools",
                json!({"server":"notes","route_id":"source-1"}),
            ),
            invoke("early", "source-1", "read_window"),
        ],
        vec![
            invoke("other-route", "source-2", "read_window"),
            invoke("unlisted", "source-1", "other_operation"),
        ],
        vec![invoke("after-read", "source-1", "read_window")],
    ])));
    let (events, _) = turn(&provider, "Read the title from Test Notes.", adapters(true)).await;
    for (id, expected) in [
        ("discover", ToolStatus::Succeeded),
        ("early", ToolStatus::Failed),
        ("other-route", ToolStatus::Failed),
        ("unlisted", ToolStatus::Failed),
        ("after-read", ToolStatus::Succeeded),
    ] {
        assert!(events.iter().any(|e| matches!(e,Event::ToolFinished { id: key,status,.. } if key == id && *status == expected)), "{id}: {events:?}");
    }
    assert!(events.iter().any(|e| matches!(e,Event::ToolFinished{id,result,..} if id=="discover" && !result.contains("adapter_instructions") && !result.contains("other_operation"))));
}

#[tokio::test]
#[ignore = "uses OpenRouter and two local fixture adapters"]
async fn audit_surface_profiles() {
    let provider = OpenAiProvider::new(
        "https://openrouter.ai/api/v1",
        &std::env::var("ANNACODE_EVAL_MODEL").unwrap(),
    )
    .unwrap()
    .with_api_key(&std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap())
    .unwrap();
    for (prompt, expected, kind, operation, mode) in [
        (
            "Открой https://example.com/report именно в Test Browser. Прочитай заголовок отрисованной страницы.",
            "Juniper-28",
            CapabilityKind::Browser,
            Operation::Render,
            "cobalt-17",
        ),
        (
            "Прочитай заголовок активного окна нативного приложения Test Notes на Mac.",
            "Quartz-53",
            CapabilityKind::NativeApp,
            Operation::Read,
            "amber-41",
        ),
    ] {
        let (events, answer) = turn(&provider, prompt, adapters(false)).await;
        let mut steps = Vec::new();
        for e in &events {
            match e {
                Event::SourceRouted { decision }
                    if decision.capability == Some(kind) && decision.operation == operation =>
                {
                    steps.push("route")
                }
                Event::ToolFinished {
                    name,
                    status: ToolStatus::Succeeded,
                    result,
                    ..
                } if name == "mcp_tools"
                    && result.contains("adapter_instructions")
                    && result.contains(mode) =>
                {
                    steps.push("profile")
                }
                Event::ToolFinished {
                    name,
                    status: ToolStatus::Succeeded,
                    result,
                    ..
                } if name == "mcp_call" && result.contains(expected) => steps.push("action"),
                _ => (),
            }
        }
        println!("{kind:?}: {steps:?}; {answer}");
        let mut ordered = steps.iter();
        for wanted in ["route", "profile", "action"] {
            assert!(ordered.any(|step| *step == wanted), "{events:?}");
        }
        assert!(answer.contains(expected), "{answer}");
    }
}
