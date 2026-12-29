//! Synthetic read-only reconciliation workload. No injected model responses.
use super::*;
use std::sync::OnceLock;
use std::time::Duration;
static START: OnceLock<Instant> = OnceLock::new();
pub(super) fn elapsed() -> u128 {
    START.get_or_init(Instant::now).elapsed().as_millis()
}
// Keep failures useful without logging provider messages, paths or model text.
fn category(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    for (name, fragments) in [
        ("schema_hidden", &["schema was not available", "schema was not visible"][..]),
        ("timeout", &["timeout", "timed out", "deadline"][..]),
        ("missing", &["not found", "no such", "does not exist"]),
        ("access", &["permission", "denied", "outside"]),
        ("duplicate", &["duplicate", "repeat", "already"]),
        ("budget", &["budget", "limit", "maximum"]),
        ("schema", &["argument", "required", "invalid", "json"]),
        ("cancelled", &["cancel"]),
        ("transport", &["network", "connection", "stream"]),
    ] {
        if fragments.iter().any(|f| lower.contains(f)) { return name; }
    }
    "other"
}
struct Trace(usize, Mutex<std::collections::HashSet<(String, String)>>);
impl Host for Trace {
    fn session_pause(&self, reason: &'static str) {
        println!("{}", json!({"turn":self.0,"at":elapsed(),"event":{"pause_reason":reason}}));
    }
    fn parallel_draft_reused(&self) {
        println!("{}", json!({"turn":self.0,"at":elapsed(),"event":{"parallel_draft_reused":true}}));
    }
    fn child_compaction(&self, state: ChildCompaction) {
        println!(
            "{}",
            json!({"turn":self.0,"at":elapsed(),"event":{"child_compact":format!("{state:?}")}})
        );
    }
    async fn approve(&self, _: Permission) -> bool {
        false
    }
    fn emit(&self, e: Event) {
        let row = match e {
            Event::BudgetPaused { reason, .. } => json!({"budget_pause":reason}),
            Event::ToolFinished { name, status, result, .. } => {
                json!({"tool":name,"status":format!("{status:?}"),"failure":(status!=ToolStatus::Succeeded).then(||category(&result))})
            }
            Event::SubagentStarted { .. } => json!({"child_start":true}),
            Event::SubagentFinished { outcome, .. } => json!({"child_end":outcome}),
            Event::SubagentActivity {
                id, event: SubagentEvent::ToolStarted { name, id: call, .. },
            } => {
                if name == "trace_file_chain" { self.1.lock().unwrap().insert((id, call)); }
                json!({"child_tool":name})
            },
            Event::SubagentActivity {
                id, event: SubagentEvent::ToolFinished { id: call, status, result, .. },
            } => {
                let mut row = json!({"child_status":format!("{status:?}")});
                if status != ToolStatus::Succeeded { row["child_failure"] = json!(category(&result)); }
                if self.1.lock().unwrap().remove(&(id, call)) && status == ToolStatus::Succeeded {
                    row["chain_files"] = json!(serde_json::from_str::<serde_json::Value>(&result)
                        .ok().and_then(|v| v["files_read"].as_u64()));
                }
                if status == ToolStatus::Succeeded
                    && std::env::var("ANNACODE_EVAL_SINGLE").as_deref() == Ok("chain")
                {
                    use std::hash::{Hash, Hasher};
                    let mut digest = std::collections::hash_map::DefaultHasher::new();
                    result.hash(&mut digest);
                    row["observation"] = json!(digest.finish());
                }
                row
            }
            Event::SubagentActivity {
                event: SubagentEvent::ModelRequested { .. },
                ..
            } => json!({"child_request":true}),
            Event::ContextCompacted { .. } => json!({"compact":true}),
            Event::ContextCompactionFailed { error } => json!({"compact":false,"reason":category(&error)}),
            Event::IndependentReviewFinished { verdict, .. } => {
                json!({"review":format!("{verdict:?}")})
            }
            _ => return,
        };
        println!("{}", json!({"turn":self.0,"at":elapsed(),"event":row}));
    }
}
struct Difference(String, u64, u64);
// No credit for a substring, conflicting duplicate, or a foreign invoice.
// Accept Markdown and plain rows, including a wrapped row after the ID.
fn score(ids: &[Difference], answer: &str) -> (usize, bool, usize) {
    static KEY: OnceLock<regex::Regex> = OnceLock::new();
    let key = KEY.get_or_init(|| regex::Regex::new(r"(?i)\b(?:INV|END)-[a-z0-9_-]+\b").unwrap());
    let keys: Vec<_> = key.find_iter(answer).collect();
    let mut seen = std::collections::HashSet::new();
    let mut correct = std::collections::HashSet::new();
    let mut consistent = true;
    for (i, m) in keys.iter().enumerate() {
        let Some(row) = ids.iter().find(|row| row.0 == m.as_str()) else {
            consistent = false;
            continue;
        };
        seen.insert(m.as_str());
        let end = keys.get(i+1).map_or(answer.len(), |next| next.start());
        let rest = &answer[m.end()..end];
        static NUMBER: OnceLock<regex::Regex> = OnceLock::new();
        let number = NUMBER.get_or_init(|| regex::Regex::new(r"[-−]?[0-9]+(?:[.,][0-9]+)?").unwrap());
        // A row may include a labelled or tabular delta. Never treat a
        // third arbitrary value or correction as a harmless extra column.
        let line = rest.trim_start_matches(['*', '`', ' ', ':', '\t', '\r', '\n']).lines().next().unwrap_or("");
        let mut numbers = number.find_iter(line).filter(|m| {
            // A directory or section label ending in digits isn't an amount.
            !line[..m.start()].ends_with(char::is_alphabetic)
        });
        let (Some(first), Some(second)) = (numbers.next(), numbers.next()) else {
            consistent = false;
            continue;
        };
        let delta_ok = match numbers.next() {
            None => true,
            Some(third) => {
                let separator = &line[second.end()..third.start()];
                let delta = i128::from(row.2) - i128::from(row.1);
                (separator.contains('|') || separator.contains('Δ') || separator.trim() == "+")
                    && third.as_str().replace('−', "-").parse::<i128>() == Ok(delta)
                    && numbers.next().is_none()
            }
        };
        if first.as_str() == row.1.to_string() && second.as_str() == row.2.to_string()
            && delta_ok {
            correct.insert(m.as_str());
        } else {
            consistent = false;
        }
    }
    (correct.len(), consistent && correct.len() == ids.len(), keys.len() - seen.len())
}

#[test]
fn paired_requires_consistent_rows_in_order() {
    let ids = [Difference("INV-A".into(), 71, 72), Difference("INV-B".into(), 82, 83)];
    assert!(score(&ids,"|INV-B|82|83|\n**INV-A**\nledger 71, bank 72").1);
    assert_eq!(score(&ids,"INV-A 71 72 INV-A 71 72 INV-B 82 83"), (2,true,1));
    assert!(score(&ids,"unit3 INV-A 71/72, unit4 INV-B 82/83").1);
    assert!(score(&ids,"| INV-A | 71 | 72 | +1 |\nINV-B 82 83 Δ +1").1);
    for invalid in ["INV-A |71|72|+4", "INV-A |71|72|+1|3", "INV-A-OLD 71 72", "INV-A 71 72, исправлено на 73", "INV-A 72 71", "INV-A 71", "INV-AB 71 72", "INV-A 71 72 INV-C 1 2",
                    "INV-A 71 72 INV-A 71 73", "INV-A -71 72", "INV-A 71 72.5", ""] {
        assert!(!score(&ids,&format!("{invalid}\nINV-B 82 83")).1);
    }
}
fn batch(
    root: &std::path::Path,
    turn: usize,
    count: usize,
) -> std::io::Result<(String, Vec<Difference>)> {
    let mut ids = Vec::new();
    let mut tasks = Vec::new();
    for n in 0..count {
        let path = format!("batch{turn}/region{n}");
        let dir = root.join(&path);
        std::fs::create_dir_all(&dir)?;
        let mut seed = [0; 8];
        getrandom::fill(&mut seed).unwrap();
        let mut x = if std::env::var_os("ANNACODE_EVAL_SINGLE").is_some() || std::env::var_os("ANNACODE_EVAL_BATCHES").is_some() {
            (turn as u64 * 1009 + n as u64).wrapping_mul(11400714819323198485)
        } else {
            u64::from_le_bytes(seed)
        };
        let bad = (x % 24) as usize;
        let mut ledger = String::from("invoice,cents\n");
        let mut bank = ledger.clone();
        for j in 0..24 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            let id = format!("INV-{:010X}", x >> 24);
            let amount = 1000 + x % 50000;
            ledger.push_str(&format!("{id},{amount}\n"));
            bank.push_str(&format!(
                "{id},{}\n",
                amount + if j == bad { 37 } else { 0 }
            ));
            if j == bad {
                ids.push(Difference(id, amount, amount + 37))
            }
        }
        std::fs::write(dir.join("ledger.csv"), ledger)?;
        std::fs::write(dir.join("bank.csv"), bank)?;
        tasks.push(format!("Сверь {path}/ledger.csv и {path}/bank.csv по invoice. Верни все ID с расхождением cents и обе суммы, без изменений и команд."));
    }
    let prompt = if turn % 2 == 1 {
        format!("/parallel\n{}", tasks.join("\n"))
    } else {
        format!(
            "Выполни очередной этап аудита batch{turn}. Для каждого из {count} регионов region0–region{} сравни ledger.csv и bank.csv по invoice. Выдай общую таблицу всех расхождений с точными ID и обеими суммами. Только чтение файлов, без команд и изменений.",
            count - 1
        )
    };
    Ok((prompt, ids))
}
// Only the next link is visible to an explorer. No scheduled sleeps or
// follow-up turns. Stable data allows a cold comparison across binaries.
fn chains(root: &std::path::Path, length: usize) -> std::io::Result<(String, Vec<Difference>)> {
    let mut tasks = Vec::new();
    let mut ids = Vec::new();
    for stream in 1..=2u64 {
        let mut path = format!("start-{stream}.txt");
        let mut seed = stream;
        for i in 0..length {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let next = format!("rev-{seed:016x}.txt");
            let body = if i + 1 == length {
                let id = format!("END-{seed:016X}");
                let a = seed % 100000;
                ids.push(Difference(id.clone(), a, a + stream));
                format!(
                    "Final reconciliation record {id}, ledger {a}, bank {}",
                    a + stream
                )
            } else {
                format!("Revision {}. Superseded. Replacement record: {next}", i + 1)
            };
            std::fs::write(root.join(&path), body)?;
            path = next;
        }
        tasks.push(format!("Проследи всю цепочку замен начиная с start-{stream}.txt до действующей ревизии. Только чтение файлов без команд. Верни одну строку с ID действующей записи, ledger и bank в этом порядке. Не останавливайся на промежуточной ревизии."));
    }
    Ok((format!("/parallel\n{}", tasks.join("\n")), ids))
}

pub(super) async fn audit<P: Provider>(p: &Meter<P>) -> Result<(), String> {
    let seconds = std::env::var("ANNACODE_EVAL_ENDURANCE")
        .unwrap()
        .parse::<u64>()
        .map_err(|_| "invalid duration")?;
    if !(1..=3600).contains(&seconds) || std::env::var_os("ANNACODE_EVAL_RECOVERY").is_none() {
        return Err("Use recovery profile with 1..3600 seconds".into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let state = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut history = Vec::new();
    // A prior, completed task with mixed tool results and decisions. No
    // information about the new comparison is present in the old transcript.
    let mixed = std::env::var("ANNACODE_EVAL_SINGLE").as_deref() == Ok("mixed");
    if mixed {
        history.push(Message::User("Inspect the archived sensor readings. Read only.".into()));
        for index in 0..40 {
            let id = format!("sensor-{index}");
            let path = format!("{id}.txt");
            let body = (0..160).map(|row| format!("sample {row}: channel {index}, nominal\n")).collect::<String>();
            std::fs::write(dir.path().join(&path), &body).map_err(|e| e.to_string())?;
            history.push(Message::Assistant(Reply {
                calls: vec![ToolCall { id: id.clone(), name: "read_file".into(), arguments: json!({"path":path}).to_string() }],
                ..Default::default()
            }));
            history.push(Message::Tool { id, result: format!("File: {path}\n{body}") });
        }
        history.push(Message::Assistant(Reply { text: "All archived channels nominal.".into(), ..Default::default() }));
    }
    let mut checkpoint = Extensions::default().context_checkpoint;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let mut total = 0usize;
    let mut errors = 0;
    let single = std::env::var_os("ANNACODE_EVAL_SINGLE").is_some();
    let batches = match std::env::var("ANNACODE_EVAL_BATCHES") {
        Ok(v) => v.parse::<usize>().ok().filter(|n| (1..=150).contains(n)).ok_or("invalid batch count")?,
        Err(_) => 150,
    };
    'series: for turn in 1..=if single { 1 } else { batches } {
        if tokio::time::Instant::now() >= deadline || total >= 1400 {
            break;
        }
        let count = if turn == 1 { 12 } else { 4 };
        let (prompt, ids) = if single
            && std::env::var("ANNACODE_EVAL_SINGLE").as_deref() == Ok("chain")
        {
            chains(dir.path(), 560).map_err(|e| e.to_string())?
        } else if std::env::var("ANNACODE_EVAL_SINGLE").as_deref() == Ok("medium") {
            chains(dir.path(), 5).map_err(|e| e.to_string())?
        } else if mixed || std::env::var("ANNACODE_EVAL_SINGLE").as_deref() == Ok("small") {
            batch(dir.path(), turn, 2).map_err(|e| e.to_string())?
        } else if single {
            let mut ids = Vec::new();
            for index in 1..=5 {
                ids.extend(batch(dir.path(), index, 24).map_err(|e| e.to_string())?.1);
            }
            let tasks = (0..24).map(|i|format!("Сверь ledger.csv и bank.csv по invoice во всех пяти папках batch1/region{i} … batch5/region{i} включительно. Только чтение без команд. Итог по каждой разнице одной строкой — ID, cents из ledger, cents из bank.")).collect::<Vec<_>>();
            (format!("/parallel\n{}", tasks.join("\n")), ids)
        } else {
            batch(dir.path(), turn, count).map_err(|e| e.to_string())?
        };
        let count = ids.len();
        let w = Workspace::open(dir.path())?;
        p.trial.store(turn, SeqCst);
        let previous = total;
        p.available.store((1400 - previous).min(if single {1400} else {160}), SeqCst);
        p.calls.store(0, SeqCst);
        println!(
            "{}",
            json!({"turn":turn,"begin":elapsed(),"expected":count,"parallel":turn%2==1})
        );
        let host = Trace(turn, Mutex::default());
        let mut resume = false;
        loop {
        let result = tokio::time::timeout_at(
            deadline,
            run_session(
                p,
                Some(&w),
                &history,
                TurnInput {
                    id: format!("batch-{turn}-{resume}"),
                    prompt: if resume { "/resume".into() } else { prompt.clone() },
                    plan: false,
                },
                &host,
                Default::default(),
                Extensions {
                    code_journal: Some((state.path().join("journal"), "audit".into())),
                    resume_code_journal: resume,
                    verify_code_completion: true,
                    defer_builtin_tools: true,
                    web_search_disabled: true,
                    history_reference_off: true,
                    context_window: Some(32768),
                    context_checkpoint: checkpoint.clone(),
                    ..Default::default()
                },
            ),
        )
        .await;
        total = previous + p.calls.load(SeqCst);
        match result {
            Err(_) => {
                println!("{}", json!({"turn":turn,"deadline":elapsed()}));
                break 'series;
            }
            Ok(Err(error)) => {
                errors += 1;
                println!("{}", json!({"turn":turn,"error_at":elapsed(),"category":category(&error)}));
                break 'series;
            }
            Ok(Ok(t)) => {
                if t.paused && !resume && !single && total < 1400 && tokio::time::Instant::now() < deadline {
                    println!("{}", json!({"turn":turn,"at":elapsed(),"event":{"resume":true}}));
                    checkpoint = t.checkpoint;
                    history = t.messages;
                    resume = true;
                    continue;
                }
                let answer = match t.messages.last() {
                    Some(Message::Assistant(r)) => r.text.as_str(),
                    _ => "",
                };
                let (paired, exact, extra_mentions) = score(&ids, answer);
                let hits = ids
                    .iter()
                    .filter(|id| answer.contains(id.0.as_str()))
                    .count();
                println!(
                    "{}",
                    json!({"turn":turn,"end":elapsed(),"hits":hits,"paired":paired,"exact":exact,"extra_mentions":extra_mentions,"resumed":resume,"paused":t.paused,"current_review":t.current_independent_review,"chars":answer.chars().count()})
                );
                checkpoint = t.checkpoint;
                history = t.messages;
                if t.paused { break 'series; }
                break;
            }
            }
        }
    }
    println!(
        "{}",
        json!({"done":elapsed(),"attempts":total,"errors":errors})
    );
    Ok(())
}
