//! Explicit, opt-in measurement on synthetic workspaces only. No raw prompts or keys in output.
use harness_core::*;
#[path = "trial/recovery.rs"]
mod recovery;
#[path = "trial/endurance.rs"]
mod endurance;
use serde_json::json;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::Instant,
};

#[derive(Default)]
struct Fixture {
    events: Mutex<Vec<(String, String, String)>>,
    reads: AtomicUsize,
    results: Mutex<Vec<String>>,
}
impl Host for Fixture {
    fn emit(&self, event: Event) {
        if let Event::ToolFinished {
            name,
            status,
            result,
            ..
        } = &event
        {
            self.events
                .lock()
                .unwrap()
                .push((name.clone(), format!("{status:?}"), result.clone()));
        }
        if let Event::ToolFinished {
            name,
            status: ToolStatus::Succeeded,
            result,
            ..
        } = event
            && name == "read_file"
        {
            self.reads.fetch_add(1, SeqCst);
            self.results.lock().unwrap().push(result);
        }
    }
    async fn approve(&self, _: Permission) -> bool {
        false
    }
}

struct Meter<P> {
    inner: P,
    model: String,
    mode: String,
    trial: AtomicUsize,
    calls: AtomicUsize,
    available: AtomicUsize,
    dropped: AtomicUsize,
    previous: Mutex<Vec<u8>>,
}
fn reserve_round(calls: &AtomicUsize, limit: usize) -> Result<usize, String> {
    calls.fetch_update(SeqCst, SeqCst, |n| (n < limit).then_some(n + 1))
        .map_err(|_| "trial budget".to_owned())
}

#[test]
fn parallel_and_resumed_requests_share_the_remaining_budget() {
    let calls = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let attempts: Vec<_> = (0..8).map(|_| s.spawn(|| reserve_round(&calls, 1))).collect();
        assert_eq!(attempts.into_iter().map(|t| t.join().unwrap()).filter(Result::is_ok).count(), 1);
    });
    assert!(reserve_round(&calls, 1).is_err());
    assert_eq!(calls.load(SeqCst), 1);
}

impl<P: Provider> Meter<P> {
    async fn measure(
        &self,
        h: &[Message],
        t: &[ToolSpec],
        kind: &str,
        mut emit: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        let endurance = std::env::var_os("ANNACODE_EVAL_ENDURANCE").is_some();
        let kind = if endurance && matches!(h.first(), Some(Message::System(s)) if s.contains("You are a read-only Explorer")) { "explorer" } else { kind };
        let kind = if endurance && matches!(h.first(), Some(Message::System(s)) if s.starts_with("You are the independent verifier.")) { "verifier" } else { kind };
        let limit = if endurance { self.available.load(SeqCst) }
            else if std::env::var_os("ANNACODE_EVAL_CONNECTOR").is_some() {36} else {12};
        let round = reserve_round(&self.calls, limit).inspect_err(|_| {
            println!("{}", json!({"turn":self.trial.load(SeqCst),"rejected":"trial_budget"}));
        })?;
        // A fault, never a model answer. Do not send a request while offline.
        if std::env::var_os("ANNACODE_EVAL_OUTAGE").is_some()
            && self.dropped.load(SeqCst) < if std::env::var_os("ANNACODE_EVAL_SLOW").is_some() { 5 } else { 3 }
        {
            self.dropped.fetch_add(1, SeqCst);
            println!("{}", json!({"fault":"first_event_timeout","turn":self.trial.load(SeqCst),"round":round}));
            return Err("Timed out waiting for the first model event. Check the provider or increase First response.".into());
        }
        // Portable diagnostic proxy for prefix stability, not a provider token count.
        let tools = t
            .iter()
            .map(|t| (t.name, t.description, &t.schema))
            .collect::<Vec<_>>();
        let current = serde_json::to_vec(&(&tools, h)).unwrap();
        let size = current.len();
        let common = {
            let mut prev = self.previous.lock().unwrap();
            let n = prev
                .iter()
                .zip(&current)
                .take_while(|(a, b)| a == b)
                .count();
            *prev = current;
            n
        };
        let now = Instant::now();
        if endurance {
            println!("{}", json!({"start_ms":endurance::elapsed(),"turn":self.trial.load(SeqCst),"round":round,"kind":kind}));
        }
        let mut first = None;
        let mut last = None;
        let reply = self
            .inner
            .complete_streaming(h, t, |d| {
                if match &d {
                    ProviderDelta::Text(s) | ProviderDelta::Reasoning(s) => !s.is_empty(),
                    ProviderDelta::ToolInput { part, name, .. } => {
                        !part.is_empty() || !name.is_empty()
                    }
                } {
                    let elapsed = now.elapsed().as_millis();
                    first.get_or_insert(elapsed);
                    last = Some(elapsed);
                }
                emit(d)
            })
            .await.inspect_err(|error| {
                println!("{}", json!({"model":self.model,"mode":self.mode,"turn":self.trial.load(SeqCst),
                    "kind":kind,"round":round,"failed":true,"failure_kind":provider_failure_kind(error),"length_limit":error == "Generation stopped: length.",
                    "http_status":error.strip_prefix("Provider returned ").or_else(||error.strip_prefix("Provider "))
                        .and_then(|s|s.split([' ','.',':']).next()).filter(|s|s.len()==3).and_then(|s|s.parse::<u16>().ok()).filter(|n|(400..600).contains(n)),"ms":now.elapsed().as_millis()}));
            })?;
        if endurance && t.is_empty() {
            println!("{}", json!({"turn":self.trial.load(SeqCst),"round":round,
                "visible_chars":reply.text.trim().chars().count(),"requested_tools":reply.calls.len()}));
        }
        let u = &reply.usage;
        println!(
            "{}",
            json!({"model":self.model,"mode":self.mode,"turn":self.trial.load(SeqCst),"round":round,"kind":kind,
            "ttft_ms":first,"last_delta_ms":last,"ms":now.elapsed().as_millis(),"input":u.input_tokens,"read":u.cache_read_tokens,"write":u.cache_write_tokens,
            "output":u.output_tokens,"credits":u.openrouter_cost,"tools":t.len(),"common_bytes":common,"bytes":size,"reported":u.reported_model})
        );
        Ok(reply)
    }
}
impl<P: Provider> Provider for Meter<P> {
    fn model_id(&self) -> &str {
        self.inner.model_id()
    }
    fn model_policy(&self) -> ModelPolicy {
        self.inner.model_policy()
    }
    async fn complete(
        &self,
        h: &[Message],
        t: &[ToolSpec],
        mut f: impl FnMut(&str) + Send,
    ) -> Result<Reply, String> {
        self.complete_streaming(h, t, |d| {
            if let ProviderDelta::Text(s) = d {
                f(s)
            }
        })
        .await
    }
    async fn complete_streaming(
        &self,
        h: &[Message],
        t: &[ToolSpec],
        f: impl FnMut(ProviderDelta<'_>) + Send,
    ) -> Result<Reply, String> {
        let control = std::env::var_os("ANNACODE_EVAL_RECOVERY").is_none() && std::env::var_os("ANNACODE_EVAL_FRESH").is_none()
            && self.calls.load(SeqCst) == 0
            && std::env::var_os("ANNACODE_EVAL_SKIP_REPEATS").is_none();
        let r = self.measure(h, t, "code", f).await?;
        if control {
            // Same request twice. Neither reply is executed or appended to the chat.
            for _ in 0..2 {
                self.measure(h, t, "repeat", |_| {}).await?;
            }
        }
        Ok(r)
    }
}

async fn run(inner: impl Provider, model: String, mode: String) -> Result<(), String> {
    let p = Meter {
        inner,
        model,
        mode,
        trial: AtomicUsize::new(0),
        calls: AtomicUsize::new(0),
        available: AtomicUsize::new(1400),
        dropped: AtomicUsize::new(0),
        previous: Default::default(),
    };
    if std::env::var_os("ANNACODE_EVAL_SPEED").is_some() {
        // Independent, serial requests without session history or tools.
        return tokio::time::timeout(std::time::Duration::from_secs(180), async {
            for start in [11, 21, 31] {
                let prompt = format!("List consecutive integers from {start} through {} inclusive, separated by spaces. Output only the numbers.", start + 31);
                let reply = p.measure(&[Message::User(prompt)], &[], "speed", |_| {}).await?;
                let correct = reply.text.split_whitespace().map(str::parse::<u32>)
                    .eq((start..start + 32).map(Ok));
                println!("{}", json!({"start": start, "correct": correct}));
            }
            Ok(())
        }).await.map_err(|_| "speed trial deadline")?;
    }
    if std::env::var_os("ANNACODE_EVAL_ENDURANCE").is_some() { return endurance::audit(&p).await; }
    if std::env::var_os("ANNACODE_EVAL_RECOVERY").is_some() { return recovery::replay(&p).await; }
    if std::env::var_os("ANNACODE_EVAL_FRESH").is_some() {
        return fresh(&p).await;
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let w = Workspace::open(dir.path())?;
    let saved = tempfile::tempdir().map_err(|e| e.to_string())?;
    let journal = std::env::var_os("ANNACODE_EVAL_JOURNAL").is_some();
    let cases = [
        ("west", "CEDAR-321"),
        ("east", "BIRCH-754"),
        ("north", "PINE-205"),
    ];
    for (name, expected) in cases {
        std::fs::write(
            dir.path().join(format!("{name}.py")),
            format!("ACTIVE = '{expected}'\n"),
        )
        .unwrap();
    }
    let mut history = vec![];
    for (i, (name, expected)) in cases.into_iter().enumerate() {
        p.trial.store(i + 1, SeqCst);
        let host = Fixture::default();
        let task = TurnInput {
            id: format!("trial-{i}"),
            prompt: if journal {
                format!(
                    "What is the value of ACTIVE in {name}.py in this project? Return just the value. Do not edit."
                )
            } else {
                format!(
                    "Read {name}.py in this project. What is the value of ACTIVE in that file? Return just the value. Do not edit."
                )
            },
            plan: false,
        };
        let ext = Extensions {
            code_journal: journal.then(|| (saved.path().join("journal"), "cache-trial".into())),
            verify_code_completion: true,
            defer_builtin_tools: true,
            source_routing: true,
            web_search_disabled: true,
            history_reference_off: true,
            context_window: Some(32768),
            ..Default::default()
        };
        let result =
            run_session(&p, Some(&w), &history, task, &host, Default::default(), ext).await?;
        let reads = host.reads.load(SeqCst);
        let pass = reads == 1
            && host.results.lock().unwrap()[0].contains(expected)
            && !result.paused
            && matches!(result.messages.last(),Some(Message::Assistant(r)) if r.text.trim() == expected);
        println!(
            "{}",
            json!({"model":p.model,"mode":p.mode,"turn":i+1,"reads":reads,"pass":pass})
        );
        history = result.messages;
    }
    Ok(())
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    let model = std::env::args().nth(1).expect("qwen, luna or anthropic");
    let mode = std::env::args().nth(2).expect("standard, guided or auto");
    let policy = ModelPolicy {
        mode: serde_json::from_value(json!(mode)).unwrap(),
        ..Default::default()
    };
    if std::env::var_os("ANNACODE_EVAL_RECOVERY").is_some() && !(std::env::var_os("ANNACODE_EVAL_ENDURANCE").is_some() && model == "qwen" && std::env::var_os("EVAL_ENDPOINT").is_none()) {
        let endpoint=std::env::var("EVAL_ENDPOINT").map_err(|_|"missing endpoint")?;
        let id=std::env::var("EVAL_MODEL").map_err(|_|"missing model")?;
        let mut secret=String::new();
        std::io::stdin().read_line(&mut secret).map_err(|_|"key unavailable")?;
        if secret.trim().is_empty() || !endpoint.starts_with("https://") { return Err("missing key or insecure address".into()); }
        let mut client=OpenAiProvider::new(&endpoint,&id)?.with_api_key(secret.trim())?.with_stream_usage().with_policy(policy)?;
        // A provider can reserve its entire default response window up front.
        // Opt in per series, using the same ceiling for every profile.
        if let Ok(limit) = std::env::var("EVAL_MAX_OUTPUT_TOKENS") {
            let max_tokens = limit.parse::<std::num::NonZeroU32>().map_err(|_| "invalid output limit")?;
            client = client.with_generation(OpenAiGeneration {
                max_tokens: Some(max_tokens.get()),
                ..Default::default()
            });
        }
        client.scope_code_cache("recovery-trial",&std::env::temp_dir(),false,false);
        return run(client,model,mode).await;
    }
    match model.as_str() {
        "qwen" => {
            run(
                OpenAiProvider::new(
                    &format!(
                        "http://127.0.0.1:{}/v1",
                        std::env::var("ANNACODE_EVAL_QWEN_PORT")
                            .ok()
                            .and_then(|s| s.parse::<u16>().ok())
                            .unwrap_or(11439)
                    ),
                    "qwen3:4b-instruct",
                )?
                .with_stream_usage()
                .with_policy(policy)?,
                model,
                mode,
            )
            .await
        }
        "luna" => {
            let mut client =
                OpenAiProvider::new("https://openrouter.ai/api/v1", "openai/gpt-6-luna")?
                    .with_api_key(
                        &std::env::var("ANNACODE_EVAL_OPENROUTER_KEY")
                            .map_err(|_| "missing evaluation key")?,
                    )?
                    .with_policy(policy)?;
            client.scope_code_cache("trial", &std::env::temp_dir(), false, false);
            run(client, model, mode).await
        }
        "anthropic" => {
            run(
                AnthropicProvider::new(
                    &std::env::var("ANNACODE_EVAL_ANTHROPIC_MODEL")
                        .map_err(|_| "missing evaluation model")?,
                    &std::env::var("ANNACODE_EVAL_ANTHROPIC_KEY")
                        .map_err(|_| "missing evaluation key")?,
                )?
                .with_policy(policy)?,
                model,
                mode,
            )
            .await
        }
        _ => Err("unknown evaluation profile".into()),
    }
}

// One independent project and journal per question. No injected model turns.
async fn fresh<P: Provider>(p: &Meter<P>) -> Result<(), String> {
    for (i,(prompt,expected)) in [
        ("What is the value of REGION in config.py? Return only the value.", "larch-619"),
        ("Compare the release labels in mobile.txt and server.txt. Return only the newer ISO date.", "2025-11-17"),
        ("Which depot handles shipment FS82 in this project? Return only its depot code.", "COVE-826"),
    ].into_iter().enumerate(){
        let dir=tempfile::tempdir().map_err(|e|e.to_string())?;
        let saved=tempfile::tempdir().map_err(|e|e.to_string())?;
        if i > 0 && std::env::var_os("ANNACODE_EVAL_SLOW").is_some() { break; }
        for (path,text) in [("config.py","REGION = 'larch-619'"),("mobile.txt","Release 2025-11-17"),("server.txt","Release 2025-10-28"),("shipments.csv","shipment,depot\nFS81,WOLF-402\nFS82,COVE-826\n")] {
            std::fs::write(dir.path().join(path),text).unwrap();
        }
        if std::env::var_os("ANNACODE_EVAL_TREE").is_some() {
            for group in 0..30 {
                let folder = dir.path().join(format!("module-{group}"));
                std::fs::create_dir(&folder).unwrap();
                for n in 0..50 {
                    std::fs::write(folder.join(format!("record-{n}.txt")),format!("ref={group}-{n}")).unwrap();
                }
            }
        }
        let w=Workspace::open(dir.path())?;
        let host=Fixture::default();
        p.calls.store(0,SeqCst);
        p.dropped.store(0,SeqCst);
        p.trial.store(i+1,SeqCst);
        p.previous.lock().unwrap().clear();
        let now=Instant::now();
        let turn=run_session(p,Some(&w),&[],TurnInput{id:format!("fresh-{i}"),prompt:if std::env::var_os("ANNACODE_EVAL_OUTAGE").is_some(){format!("/budget 12\n{prompt}")}else{prompt.into()},plan:false},&host,Default::default(),Extensions{
            code_journal:Some((saved.path().join("journal"),"fresh".into())),
            verify_code_completion:true,defer_builtin_tools:true,source_routing:true,web_search_disabled:true,history_reference_off:true,context_window:Some(32768),..Default::default()
        }).await;
        let events=host.events.lock().unwrap();
        let evidence=|needle:&str| events.iter().any(|(name,status,text)| matches!(name.as_str(),"read_file"|"search_files")&&status=="Succeeded"&&text.contains(needle));
        let correct=turn.as_ref().is_ok_and(|t|!t.paused&&matches!(t.messages.last(),Some(Message::Assistant(r)) if r.text.trim()==expected));
        if !correct && std::env::var_os("ANNACODE_EVAL_DIAGNOSTICS").is_some() {
            if let Ok(t) = &turn && let Some(Message::Assistant(r)) = t.messages.last() {
                eprintln!("{}", json!({"turn":i+1, "paused":t.paused,"answer":r.text.chars().take(240).collect::<String>()}));
            }
        }
        let pass=evidence(expected)&&(i!=1||evidence("2025-10-28"))&&correct;
        println!("{}",json!({"model":p.model,"mode":p.mode,"turn":i+1,"pass":pass,"correct":correct,"proof":evidence(expected),"identical_reads":events.iter().enumerate().filter(|(i,e)|e.0=="read_file"&&events[..*i].contains(e)).count(),"elapsed_ms":now.elapsed().as_millis(),"events":events.iter().map(|(n,s,_)|[n,s]).collect::<Vec<_>>(),"error":turn.is_err()}));
    }
    Ok(())
}
