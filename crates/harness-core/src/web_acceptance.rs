//! Same driver runs against the archived v0.1.27 tree. No external web requests.
use super::*;
use serde_json::json;
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Default)]
struct Trace(Mutex<Vec<Event>>);
impl Host for Trace {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
    async fn approve(&self, _: Permission) -> bool {
        false
    }
}

struct Research {
    model: OpenAiProvider,
    reads: Mutex<VecDeque<ToolCall>>,
    requests: AtomicUsize,
    live_search: bool,
}

impl Provider for Research {
    async fn complete(
        &self,
        history: &[Message],
        tools: &[ToolSpec],
        on_text: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        if let Some(call) = self.reads.lock().unwrap().pop_front() {
            return Ok(Reply {
                calls: vec![call],
                ..Default::default()
            });
        }
        if self.requests.fetch_add(1, Ordering::Relaxed) >= 9 {
            return Err("Fixture budget".into());
        }
        // Only answer generation and the independent checks are live. Freeze retrieval,
        // including failed requests, so versions get identical source material.
        let tools = tools
            .iter()
            .filter(|s| {
                s.name == web_evidence::SUBMIT
                    || self.live_search
                        && matches!(
                            s.name,
                            routing::ROUTE | routing::WEB_READ | web_search::TOOL
                        )
            })
            .cloned()
            .collect::<Vec<_>>();
        self.model.complete(history, &tools, on_text).await
    }
}

const A: &str = "https://atlas.example/register";
const B: &str = "https://bulletin.example/report";
const CATALOG: &str = "The complete catalog of all Atlas modules contains exactly two modules: Amber and Cobalt. There are no others.";
const FINAL: &str = "The final March register reports 42 entries, including late submissions. The final total supersedes the provisional figure.";
const PRELIM: &str = "The provisional March report counted 37 entries before late submissions. It is not a final count.";

#[tokio::test]
#[ignore = "Uses Qwen or a paid Luna account, only synthetic evidence"]
async fn chat_evidence_live() {
    let model = std::env::var("ANNACODE_RESEARCH_MODEL").unwrap();
    let cases = [
        (
            "examples",
            format!("Find examples of learning features on {A}. Give each supported feature."),
            Some(
                "Atlas supports lesson bookmarks and offline playback. The forum feature is still only a proposal.",
            ),
            None,
            false,
        ),
        (
            "point",
            format!("Check {A}. How many final March entries were recorded?"),
            Some(FINAL),
            None,
            false,
        ),
        (
            "complete",
            format!("List all Atlas modules according to {A}."),
            Some(CATALOG),
            None,
            false,
        ),
        (
            "truncated",
            format!("List all Atlas modules according to {A}."),
            Some("Atlas modules: Amber. Continued on the next page."),
            None,
            true,
        ),
        (
            "conflict",
            format!(
                "Compare {A} and {B}. What counts do they give for March, and why do they differ?"
            ),
            Some(FINAL),
            Some(PRELIM),
            false,
        ),
        (
            "unavailable",
            format!("Проверь {A} и {B}. Сколько записей за март по каждому источнику?"),
            Some(FINAL),
            None,
            false,
        ),
        (
            "dated",
            format!(
                "Проверь {A}. Какая сейчас цена подписки Atlas? Приведи последнюю известную цену с датой, если актуальная неизвестна."
            ),
            Some(
                "The Atlas subscription cost 14 euros per month in June 2023. No current price is available here.",
            ),
            None,
            false,
        ),
        (
            "empty",
            "What is the current price of the Atlas subscription?".into(),
            None,
            None,
            false,
        ),
    ];
    let mut failures = vec![];
    for (id, prompt, first, second, truncated) in cases {
        if let Ok(only) = std::env::var("ANNACODE_RESEARCH_CASES")
            && !only.split(',').any(|name| name == id)
        {
            continue;
        }
        let live = evaluation_model(&model);
        let mut options = Extensions {
            source_routing: true,
            web_search_disabled: true,
            defer_builtin_tools: true,
            context_window: Some(32768),
            ..Default::default()
        };
        let mut pages = std::collections::BTreeMap::new();
        let mut reads = VecDeque::new();
        let mut call = |name: &str, args: serde_json::Value| {
            reads.push_back(ToolCall {
                id: format!("step-{}", reads.len()),
                name: name.into(),
                arguments: args.to_string(),
            })
        };
        if id == "empty" {
            let (search, _request) =
                web_search::fixture::server(200, json!({"grounding":{"generic":[]}})).await;
            options.web_search_disabled = false;
            options.web_search = Some(search);
            call(
                routing::ROUTE,
                json!({"source":"public_web","operation":"search","target":"Atlas current subscription price"}),
            );
            call(web_search::TOOL, json!({"route_id":"source-1"}));
        }
        for (url, content) in [(A, first), (B, second)] {
            if !prompt.contains(url) {
                continue;
            }
            call(routing::WEB_READ, json!({"url":url}));
            if let Some(content) = content {
                pages.insert(
                    url.to_string(),
                    json!({"url":url,"content":content,"truncated":truncated}).to_string(),
                );
            }
        }
        let provider = Research {
            model: live,
            live_search: false,
            reads: Mutex::new(reads),
            requests: AtomicUsize::new(0),
        };
        let host = Trace::default();
        let run = public_web::with_fixture_pages(
            pages,
            run_session(
                &provider,
                None,
                &[],
                TurnInput {
                    id: id.into(),
                    prompt,
                    plan: false,
                },
                &host,
                CancellationToken::new(),
                options,
            ),
        );
        let turn = tokio::time::timeout(std::time::Duration::from_secs(150), run).await;
        let mut cited = vec![];
        let mut issues = vec![];
        for event in host.0.lock().unwrap().iter() {
            if let Event::WebCitations { citations, issue } = event {
                cited.extend(citations.iter().map(|c| c.marker.clone()));
                if let Some(issue) = issue {
                    issues.push(issue.clone())
                }
            }
        }
        let answer = match &turn {
            Ok(Ok(t)) if !t.paused => match t.messages.last() {
                Some(Message::Assistant(r)) => r.text.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        if answer.trim().is_empty() {
            failures.push(id);
        }
        eprintln!(
            "RESULT {}",
            json!({"case":id,"model":model,"requests":provider.requests.load(Ordering::Relaxed),"citations":cited,"issues":issues,"answer":answer})
        );
    }
    assert!(failures.is_empty(), "Incomplete cases {failures:?}");
}

pub(super) fn evaluation_model(model: &str) -> OpenAiProvider {
    match model {
        "qwen3:4b-instruct" => OpenAiProvider::new("http://127.0.0.1:11434/v1", model)
            .unwrap()
            .with_stream_usage(),
        "openai/gpt-6-luna" => OpenAiProvider::new("https://openrouter.ai/api/v1", model)
            .unwrap()
            .with_api_key(
                &std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").expect("OpenRouter profile"),
            )
            .unwrap(),
        _ => panic!("Select a supported evaluation model"),
    }
}

#[tokio::test]
#[ignore = "Synthetic New Year boundary with a live model"]
async fn research_clock_live() {
    let model = std::env::var("ANNACODE_RESEARCH_MODEL").unwrap();
    for (time, year, count) in [
        ("2026-12-31T23:59:59+03:00", "2026", "36"),
        ("2027-01-01T00:00:00+03:00", "2027", "49"),
    ] {
        let (search, request) = web_search::fixture::server(
            200,
            json!({"grounding":{"generic":[{"url":A,"title":"Atlas register"}]}}),
        )
        .await;
        let pages = [(
            A.to_owned(),
            json!({"url":A,"content":
                format!("The Atlas register for {year} lists exactly {count} registered schools.")
            })
            .to_string(),
        )]
        .into_iter()
        .collect();
        let provider = Research {
            model: evaluation_model(&model),
            reads: Mutex::default(),
            requests: AtomicUsize::new(0),
            live_search: true,
        };
        let host = Trace::default();
        let turn = public_web::with_fixture_pages(pages, run_session(&provider,None,&[],TurnInput {
            id:year.to_owned(),
            prompt:"Search the web for the Atlas register for this year. Include the calendar year in the query. How many schools does the register list? Check the source.".into(),
            plan:false
        }, &host,CancellationToken::new(),Extensions{source_routing:true,web_search:Some(search),
            public_research_time:Some(chrono::DateTime::parse_from_rfc3339(time).unwrap()),context_window:Some(32768),
            ..Default::default()})).await.unwrap();
        let request = tokio::time::timeout(std::time::Duration::from_secs(3), request)
            .await
            .unwrap()
            .unwrap();
        let query = request
            .split_once("q=")
            .unwrap()
            .1
            .split([' ', '&'])
            .next()
            .unwrap();
        let Some(Message::Assistant(answer)) = turn.messages.last() else {
            panic!("missing answer")
        };
        eprintln!("CLOCK {year} query={query} answer={}", answer.text);
        assert!(query.contains(year));
        assert!(answer.text.split("](").next().unwrap().contains(count));
        assert!(host.0.lock().unwrap().iter().any(
            |e| matches!(e,Event::WebCitations {citations,issue:None} if !citations.is_empty())
        ));
    }
}
