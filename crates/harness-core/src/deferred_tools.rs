use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use serde_json::json;

use crate::{
    Event, Host, ToolCall, ToolSpec, ToolStatus, tool_result::ToolFailure, visual_guidance,
};

pub(crate) const LOAD: &str = "load_tools";

fn catalog_hint(name: &str) -> Option<&'static str> {
    Some(match name {
        crate::chat_cards::PRODUCTS => "Compare verified products or show them one at a time.",
        crate::chat_cards::SPORTS => "Show sourced sports scores and standings.",
        crate::chat_cards::RECIPE => "Show a recipe with adjustable portions.",
        crate::chat_cards::LINKS => "Show a collection of verified external links already opened with web_read.",
        "show_dashboard" => "Show key metrics and charts with shared filters in chat.",
        "show_chart" => "Plot numeric data as a line, bar, or scatter chart.",
        "show_diagram" => "Draw nodes, branches and nested groups.",
        "show_visual" => "Compare choices or explore a setting with a slider.",
        crate::skill_proposals::TOOL => "Show a skill draft when earlier turns and the current task repeat a useful procedure on new inputs, or when explicitly requested.",
        crate::quiz::TOOL => "Present a knowledge quiz or flashcards. Use ask_user for subjective choices.",
        crate::translation::TOOL => crate::translation::HINT,
        "show_instructions" => "Show 3–8 ordered instructions. Use text for one or two actions.",
        "show_itinerary" => "Show a plan grouped by day.",
        "search_images" => "Find public images with credits.",
        "start_preview" => "Start a live dev server for this project.",
        "inspect_preview" => "Inspect the live page at desktop and mobile widths.",
        "run_preview_scenario" => "Test a user journey in the local preview.",
        "list_recent_chats" => "Find a recent chat.",
        "search_chat_history" => "Find matching past messages.",
        "read_chat_history" => "Read the original message and its surrounding context.",
        "replace_text" => "Propose a focused edit to a file already read.",
        "write_artifact" => "Write a file to the selected result route.",
        "run_check" => "Run a project test or check.",
        crate::system_diagnostics::TOOL => "Measure Mac resources, sample CPU contributors, inspect network settings or check a named service.",
        "start_project_process" => "Start a parallel or interactive project command.",
        "read_project_process" => "Read output and exit status from a running or finished command.",
        "write_project_process" => "Send input or EOF to a project command.",
        "stop_project_process" => "Stop a specific project command.",
        "list_project_processes" => "Reconnect to existing commands in this chat.",
        crate::task_progress::TOOL => "Save ordered milestones of a long Code task for resumption.",
        "present_artifact" => "Show an existing project artifact.",
        "delegate_explore" => "Delegate a separate read-only investigation.",
        "delegate_code" => "Delegate a code edit in an isolated worktree.",
        _ => return None,
    })
}

#[derive(Default)]
pub(crate) struct DeferredTools {
    catalog: BTreeMap<&'static str, ToolSpec>,
    loaded: HashSet<&'static str>,
    trace_sequence: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoadRequest {
    names: Vec<String>,
}

const BLOCKED_CHECK: &str = "Schema available. The project check is blocked. Do not retry or probe the environment. Use run_check only for a separate outstanding user request. Otherwise report the existing evidence.";

pub(crate) fn hidden_call_hint(name: &str, blocked_inspection: bool) -> String {
    if name == "run_check" && blocked_inspection {
        return format!("No action ran. {BLOCKED_CHECK}");
    }
    "This tool’s schema was not available in the request that made this call. It is now loaded automatically. No action ran. Call it directly with valid arguments next, without load_tools.".into()
}

impl DeferredTools {
    pub(crate) fn configure(enabled: bool, tools: &mut Vec<ToolSpec>, system: &mut String, compact: bool) -> Self {
        let mut catalog = BTreeMap::new();
        if enabled {
            // Derive the catalog from the already authorized tool list for this turn.
            let (deferred, ready): (Vec<_>, Vec<_>) = std::mem::take(tools)
                .into_iter()
                .partition(|tool| catalog_hint(tool.name).is_some());
            *tools = ready;
            catalog.extend(deferred.into_iter().map(|tool| (tool.name, tool)));
        }
        if !catalog.is_empty() {
            tools.push(ToolSpec {
                name: LOAD,
                description: "Load the full schemas of the named available built-in tools. Call those tools in your next response. Do not narrate this setup.",
                schema: json!({"type":"object","properties":{
                    "names":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"string"}}
                },"required":["names"],"additionalProperties":false}),
            });
            system.push_str("\nDeferred built-in tools. If a needed name is absent from the callable tools, call load_tools with the exact name before using it. Already callable tools need no setup.\n");
            if compact {
                system.push_str(&catalog.keys().copied().collect::<Vec<_>>().join(", "));
                system.push('\n');
            } else {
                for name in catalog.keys() {
                    system.push_str(&format!("- {name}: {}\n", catalog_hint(name).unwrap_or_default()));
                }
            }
        }
        Self {
            catalog,
            ..Self::default()
        }
    }

    pub(crate) fn reset(&mut self, tools: &mut Vec<ToolSpec>) {
        tools.retain(|tool| !self.loaded.contains(tool.name));
        self.loaded.clear();
    }

    pub(crate) fn hidden(&self) -> HashSet<&'static str> {
        self.catalog
            .keys()
            .copied()
            .filter(|name| !self.loaded.contains(name))
            .collect()
    }

    pub(crate) fn guides(&self, prompt: &str) -> impl Iterator<Item = visual_guidance::Guide> + '_ {
        let prompt = prompt.to_lowercase();
        self.catalog.keys().copied().filter_map(move |name| {
            self.loaded
                .contains(name)
                .then(|| visual_guidance::guide(name, &prompt))
                .flatten()
        })
    }

    // Schema discovery has no project side effects. Detect a redundant
    // request before dispatch, including reordered names and fresh IDs.
    pub(crate) fn correction(&self, call:&ToolCall) -> Option<(&'static str, String)> {
        if call.name != LOAD { return None; }
        let Ok(request)=serde_json::from_str::<LoadRequest>(&call.arguments) else {
            return Some((LOAD, "load_tools accepts only names, an array of one to four catalog names. Omit all other fields.".into()));
        };
        if !(1..=4).contains(&request.names.len()) {
            return Some((LOAD, "Supply one to four deferred tool names.".into()));
        }
        let mut ready=None;
        for name in request.names {
            let (&tool,_) = self.catalog.get_key_value(name.as_str())?;
            if !self.loaded.contains(tool) {return None}
            ready.get_or_insert(tool);
        }
        ready.map(|name|(name,format!("{name} is already callable. Use its schema directly or finish with existing evidence. Do not request it again.")))
    }

    pub(crate) fn load(
        &mut self,
        call: &ToolCall,
        tools: &mut Vec<ToolSpec>,
        prompt: &str,
        blocked_inspection: bool,
        connector_focus: bool,
    ) -> Result<String, ToolFailure> {
        let request: LoadRequest = serde_json::from_str(&call.arguments)
            .map_err(|_| "Supply the names of up to four deferred built-in tools.")?;
        if !(1..=4).contains(&request.names.len()) {
            return Err("Supply one to four deferred tool names.".into());
        }
        let names = request.names.iter().map(|name| {
            self.catalog.get_key_value(name.as_str()).map(|(&name, _)| name)
                .or_else(|| tools.iter().find(|t| t.name != LOAD && t.name == name).map(|t| t.name))
                .ok_or_else(|| ToolFailure::new(ToolStatus::Unavailable, "A requested tool is not in this turn’s deferred catalog. Use an exact name from the available list."))
        }).collect::<Result<Vec<_>, _>>()?;
        let after_blocker = blocked_inspection && names.contains(&"run_check");
        let remote_check = connector_focus && names.contains(&"run_check");
        Ok(self.activate(names, tools, prompt, after_blocker, remote_check))
    }

    pub(crate) fn automatic(
        &mut self,
        name: &str,
        reason: &'static str,
        tools: &mut Vec<ToolSpec>,
        prompt: &str,
        host: &impl Host,
    ) {
        let Some((&name, _)) = self.catalog.get_key_value(name) else {
            return;
        };
        if self.loaded.contains(name) {
            return;
        }
        self.trace_sequence += 1;
        let id = format!("builtin-schema-{}", self.trace_sequence);
        host.emit(Event::ToolStarted {
            id: id.clone(),
            name: LOAD.into(),
            input: json!({"names":[name],"reason":reason}).to_string(),
        });
        let result = self.activate([name], tools, prompt, false, false);
        host.emit(Event::ToolFinished {
            id,
            name: LOAD.into(),
            result,
            status: ToolStatus::Succeeded,
        });
    }

    fn activate(
        &mut self,
        names: impl IntoIterator<Item = &'static str>,
        tools: &mut Vec<ToolSpec>,
        prompt: &str,
        after_blocker: bool,
        remote_check: bool,
    ) -> String {
        let mut loaded = Vec::new();
        let mut already_loaded = Vec::new();
        let lower = prompt.to_lowercase();
        for name in names {
            if !self.catalog.contains_key(name) || !self.loaded.insert(name) {
                already_loaded.push(name);
            } else {
                tools.push(self.catalog[name].clone());
                loaded.push(json!({"name":name,"profile":visual_guidance::guide(name, &lower).map(|guide| guide.name)}));
            }
        }
        let next = if after_blocker {
            BLOCKED_CHECK
        } else if remote_check {
            "Schema ready. Continue with the connector for remote evidence and changes. Only run a project command for a separate local requirement from the user. Local commands cannot establish remote state."
        } else {
            "All requested schemas are ready. Call the tool directly. Do not reload it."
        };
        json!({"loaded":loaded,"already_loaded":already_loaded,"next":next}).to_string()
    }
}

impl DeferredTools {
    pub(crate) fn put_back(&mut self, name: &str, tools: &mut Vec<ToolSpec>) {
        if self.loaded.remove(name) {
            tools.retain(|tool| tool.name != name);
        }
    }
}

#[test]
fn blocked_check_can_be_reloaded_without_resetting_reads_or_static_tools() {
    let spec = |name| ToolSpec { name, description: "", schema: json!({}) };
    for enabled in [true, false] {
        let mut tools = vec![spec("run_check"), spec("read_file")];
        let mut catalog = DeferredTools::configure(enabled, &mut tools, &mut String::new(), false);
        if enabled {
            catalog.activate(["run_check"], &mut tools, "", false, false);
        }
        catalog.put_back("run_check", &mut tools);
        assert_eq!(tools.iter().filter(|t| t.name == "read_file").count(), 1);
        assert_eq!(catalog.hidden().contains("run_check"), enabled);
        if enabled {
            let call = ToolCall { id: "load".into(), name: LOAD.into(), arguments: json!({"names":["run_check"]}).to_string() };
            let result = catalog.load(&call, &mut tools, "", true, false).unwrap();
            assert!(result.contains("separate outstanding user request"));
            assert!(!result.contains("Call the tool directly"));
        }
        assert_eq!(tools.iter().filter(|t| t.name == "run_check").count(), 1);
    }
}

#[test]
fn direct_hidden_check_does_not_prompt_retry_after_blocker() {
    let hint = hidden_call_hint("run_check", true);
    assert!(hint.contains("No action ran") && hint.contains(BLOCKED_CHECK));
    assert!(!hint.contains("Call it directly"));
    assert!(hidden_call_hint("run_check", false).contains("Call it directly"));
    assert!(hidden_call_hint("read_file", true).contains("Call it directly"));
}

#[test]
fn mixed_load_is_atomic_and_preserves_callable_tools() {
    let mut tools = vec![crate::read_file_tool(), ToolSpec {
        name: "show_chart", description: "chart", schema: json!({}),
    }];
    let mut state = DeferredTools::configure(true, &mut tools, &mut String::new(), false);
    let load = |name| ToolCall {
        id: "request".into(), name: LOAD.into(),
        arguments: json!({"names":["show_chart",name]}).to_string(),
    };
    assert!(state.load(&load("unknown"), &mut tools, "", false, false).is_err());
    assert_eq!(tools.len(), 2);
    assert!(state.load(&load("read_file"), &mut tools, "", false, false).is_ok());
    assert_eq!(tools.len(), 3);
    assert_eq!(tools.iter().filter(|t| t.name == "read_file").count(), 1);
}

#[test]
fn remote_schema_does_not_instruct_local_execution() {
    let mut tools = vec![ToolSpec {name:"run_check", description:"check", schema:json!({})}];
    let mut state = DeferredTools::configure(true, &mut tools, &mut String::new(), false);
    let load = ToolCall {id:"a".into(), name:LOAD.into(), arguments:json!({"names":["run_check"]}).to_string()};
    for _ in 0..2 {
        let response=state.load(&load, &mut tools, "", false, true).unwrap();
        assert!(response.contains("separate local requirement"));
    }
    assert_eq!(tools.iter().filter(|t| t.name=="run_check").count(), 1);
}
