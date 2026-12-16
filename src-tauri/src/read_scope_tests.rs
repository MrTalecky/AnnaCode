// Scoped read acceptance. All inputs, files and journals are synthetic.
use harness_core::{
    Event, Extensions, HarnessMode, Host, Message, ModelPolicy, OpenAiProvider, Permission,
    Provider, Reply, ToolCall, ToolSpec, TurnInput, Workspace, run_session,
};
use serde_json::{Value, json};
use std::{
    fs,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio_util::sync::CancellationToken;

const CASES: &str = include_str!("../../test/read-scope/scenarios.txt");
const FILES: [&str; 6] = [
    "a.txt",
    "b.txt",
    "my notes.txt",
    "release QA.md",
    "план работ.md",
    "итог дня.md",
];
const MARKS: [&str; 6] = [
    "Amber871", "Pine592", "Cedar181", "Oak727", "Lime591", "Maple259",
];

#[derive(Default)]
struct Trace(Mutex<Vec<String>>);
impl Host for Trace {
    fn emit(&self, e: Event) {
        if let Event::ToolStarted { name, input, .. } = e {
            if name == "read_file" {
                let v = serde_json::from_str::<Value>(&input).unwrap();
                self.0
                    .lock()
                    .unwrap()
                    .push(v["path"].as_str().unwrap_or("?").to_string());
            } else if name != "load_tools" && name != "record_task_progress" {
                self.0.lock().unwrap().push(name);
            }
        }
    }
    async fn approve(&self, _: Permission) -> bool {
        false
    }
}
struct Count<'a> {
    model: Option<&'a OpenAiProvider>,
    requests: AtomicUsize,
    mode: HarnessMode,
}
impl Provider for Count<'_> {
    fn model_policy(&self) -> ModelPolicy {
        ModelPolicy {
            mode: self.mode,
            ..Default::default()
        }
    }
    fn model_id(&self) -> &str {
        self.model.map_or("fixture", Provider::model_id)
    }
    async fn complete(
        &self,
        h: &[Message],
        tools: &[ToolSpec],
        delta: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        let id = self.requests.fetch_add(1, Ordering::SeqCst);
        if id >= 9 {
            return Err("Scoped read test request limit".into());
        }
        if let Some(model) = self.model {
            return model.complete(h, tools, delta).await;
        }
        if tools.iter().any(|t| t.name == "read_file") {
            return Ok(Reply {
                calls: vec![ToolCall {
                    id: id.to_string(),
                    name: "read_file".into(),
                    arguments: "{}".into(),
                }],
                ..Default::default()
            });
        }
        Ok(Reply {
            text: "Done".into(),
            ..Default::default()
        })
    }
}

async fn case(
    n: usize,
    prompt: &str,
    mode: HarnessMode,
    model: Option<&OpenAiProvider>,
) -> Result<Value, String> {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir(&root).unwrap();
    for (path, body) in FILES.iter().zip(MARKS) {
        fs::write(root.join(path), body).unwrap();
    }
    fs::File::open(root.join("a.txt"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    let w = Workspace::open(&root)?;
    let host = Trace::default();
    let provider = Count {
        model,
        mode,
        requests: AtomicUsize::new(0),
    };
    let (first, second) = match n {
        3 | 7 => (2, 3),
        4 | 8 => (4, 5),
        _ => (0, 1),
    };
    let expected = match n {
        1..=4 | 16 | 20 => vec![first, second],
        5..=9 => vec![],
        11 => vec![second],
        _ => vec![first],
    };
    let follow = match n {
        5..=8 => Some(FILES[first]),
        9 => Some("Read a.txt and b.txt."),
        10 | 19 => Some("Yes"),
        _ => None,
    };
    let mut history = vec![];
    let mut turns = vec![];
    let mut passed = true;
    for (step, text) in std::iter::once(prompt).chain(follow).enumerate() {
        let t = run_session(
            &provider,
            Some(&w),
            &history,
            TurnInput {
                id: format!("test-{n}-{step}"),
                prompt: text.into(),
                plan: false,
            },
            &host,
            CancellationToken::new(),
            Extensions {
                defer_builtin_tools: true,
                verify_code_completion: true,
                context_window: Some(32000),
                web_search_disabled: true,
                code_journal: Some((tmp.path().join("journal.json"), "matrix".into())),
                ..Default::default()
            },
        )
        .await?;
        let mut paths = std::mem::take(&mut *host.0.lock().unwrap());
        let ids = if step == 0 {
            expected.clone()
        } else if n == 9 {
            vec![0, 1]
        } else if n >= 10 {
            vec![second]
        } else {
            vec![first]
        };
        let mut want = ids.iter().map(|&i| FILES[i]).collect::<Vec<_>>();
        paths.sort();
        want.sort();
        let answer = match t.messages.last() {
            Some(Message::Assistant(a)) => a.text.trim(),
            _ => "",
        };
        let question = step == 0 && follow.is_some();
        let results = t
            .messages
            .iter()
            .rev()
            .take_while(|m| !matches!(m, Message::User(_)))
            .filter_map(|m| {
                if let Message::Tool { result, .. } = m {
                    Some(result.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        let marks = (0..6)
            .filter(|&i| results.iter().any(|s| s.contains(MARKS[i])))
            .collect::<Vec<_>>();
        // The first turn of a clarification can end locally. Verify the live
        // answer as well as ToolStarted and the actual tool results.
        let exact = ids.iter().all(|&i| answer.contains(MARKS[i]));
        let ok = paths == want
            && exact
            && ids == marks
            && !t.paused
            && !answer.is_empty()
            && if question {
                answer.matches('?').count() == 1
            } else {
                !answer.ends_with('?')
            };
        passed &= ok;
        turns.push(json!({"paths":paths,"markers":marks,"question":question,"ok":ok,"exact":exact,"answer":answer.chars().take(450).collect::<String>()}));
        history = t.messages;
    }
    let requests = provider.requests.load(Ordering::SeqCst);
    Ok(json!({"pass":passed && requests>0,"turns":turns,"requests":requests}))
}

async fn matrix(model: &str) {
    let key = (model == "openai/gpt-6-luna")
        .then(|| crate::providers::optimization_key().expect("OpenRouter profile"));
    let profile = || match model {
        "offline" => None,
        "qwen3:4b-instruct" => Some(
            OpenAiProvider::new("http://127.0.0.1:11434/v1", model)
                .unwrap()
                .with_stream_usage(),
        ),
        "openai/gpt-6-luna" => Some(
            OpenAiProvider::new("https://openrouter.ai/api/v1", model)
                .unwrap()
                .with_api_key(key.as_deref().unwrap())
                .unwrap(),
        ),
        _ => panic!("Unknown evaluation model"),
    };
    let mut failures = vec![];
    let mut count = 0;
    for mode in [
        HarnessMode::Standard,
        HarnessMode::Guided,
        HarnessMode::Auto,
    ] {
        let selected = profile().map(|p| {
            p.with_policy(ModelPolicy {
                mode,
                ..Default::default()
            })
            .unwrap()
        });
        for (i, prompt) in CASES.lines().enumerate() {
            let n = i + 1;
            let id = format!("{mode:?}-{n}");
            if selected.is_some()
                && let Ok(only) = std::env::var("ANNACODE_READ_CASES")
                && !only.split(',').any(|s| s == id)
            {
                continue;
            }
            count += 1;
            let row = match tokio::time::timeout(
                Duration::from_secs(180),
                case(n, prompt, mode, selected.as_ref()),
            )
            .await
            {
                Ok(Ok(row)) => row,
                Ok(Err(e)) => {
                    eprintln!(
                        "case {id} error: {}",
                        e.chars().take(200).collect::<String>()
                    );
                    json!({"pass":false,"error":"session"})
                }
                Err(_) => json!({"pass":false,"error":"timeout"}),
            };
            eprintln!("D2 {}", json!({"id":id,"model":model,"result":row}));
            if row["pass"] != true {
                failures.push(id)
            }
            if row["error"].is_string() && failures.len() >= 3 {
                panic!("Stopping on provider errors")
            }
        }
    }
    if model != "offline" && std::env::var_os("ANNACODE_READ_CASES").is_some() {
        assert!(count > 0);
    } else {
        assert_eq!(count, 60);
    }
    assert!(failures.is_empty(), "{failures:?}");
}
#[tokio::test]
async fn scoped_reads_offline() {
    matrix("offline").await
}
#[tokio::test]
#[ignore = "Synthetic files only. Requires Ollama or paid Luna via the configured OpenRouter profile."]
async fn scoped_reads_live() {
    matrix(&std::env::var("ANNACODE_READ_MODEL").unwrap()).await
}
