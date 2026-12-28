//! Synthetic read-only reconciliation workload. No injected model responses.
use super::*;
use std::sync::OnceLock;
use std::time::Duration;
static START: OnceLock<Instant> = OnceLock::new();
pub(super) fn elapsed() -> u128 {
    START.get_or_init(Instant::now).elapsed().as_millis()
}
struct Trace(usize);
impl Host for Trace {
    async fn approve(&self, _: Permission) -> bool {
        false
    }
    fn emit(&self, e: Event) {
        let row = match e {
            Event::ToolFinished { name, status, .. } => {
                json!({"tool":name,"status":format!("{status:?}")})
            }
            Event::SubagentStarted { .. } => json!({"child_start":true}),
            Event::SubagentFinished { outcome, .. } => json!({"child_end":outcome}),
            Event::SubagentActivity {
                event: SubagentEvent::ToolStarted { name, .. },
                ..
            } => json!({"child_tool":name}),
            Event::SubagentActivity {
                event: SubagentEvent::ToolFinished { status, .. },
                ..
            } => json!({"child_status":format!("{status:?}")}),
            Event::SubagentActivity {
                event: SubagentEvent::ModelRequested { .. },
                ..
            } => json!({"child_request":true}),
            Event::ContextCompacted { .. } => json!({"compact":true}),
            Event::ContextCompactionFailed { .. } => json!({"compact":false}),
            _ => return,
        };
        println!("{}", json!({"turn":self.0,"at":elapsed(),"event":row}));
    }
}
struct Difference(String, u64, u64);
impl Difference {
    fn paired(&self, answer: &str) -> bool {
        answer.lines().any(|line| {
            let Some((_, rest)) = line.split_once(&self.0) else {
                return false;
            };
            let mut numbers = rest
                .split(|c: char| !c.is_ascii_digit())
                .filter(|n| !n.is_empty());
            numbers.next() == Some(self.1.to_string().as_str())
                && numbers.next() == Some(self.2.to_string().as_str())
        })
    }
}
#[test]
fn paired_requires_both_values_in_order() {
    let row = Difference("REF".into(), 71, 72);
    assert!(row.paired("|REF|71|72|"));
    assert!(!row.paired("REF 72 71"));
    assert!(!row.paired("REF 71\n72"));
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
        let mut x = u64::from_le_bytes(seed);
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
    let mut checkpoint = Extensions::default().context_checkpoint;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let mut total = 0;
    let mut errors = 0;
    for turn in 1..=150 {
        if tokio::time::Instant::now() >= deadline || total >= 1400 || errors >= 3 {
            break;
        }
        let count = if turn == 1 { 12 } else { 4 };
        let (prompt, ids) = batch(dir.path(), turn, count).map_err(|e| e.to_string())?;
        let w = Workspace::open(dir.path())?;
        p.trial.store(turn, SeqCst);
        p.calls.store(0, SeqCst);
        println!(
            "{}",
            json!({"turn":turn,"begin":elapsed(),"expected":count,"parallel":turn%2==1})
        );
        let host = Trace(turn);
        let result = tokio::time::timeout_at(
            deadline,
            run_session(
                p,
                Some(&w),
                &history,
                TurnInput {
                    id: format!("batch-{turn}"),
                    prompt,
                    plan: false,
                },
                &host,
                Default::default(),
                Extensions {
                    code_journal: Some((state.path().join("journal"), "audit".into())),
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
        total += p.calls.load(SeqCst);
        match result {
            Err(_) => {
                println!("{}", json!({"turn":turn,"deadline":elapsed()}));
                break;
            }
            Ok(Err(_)) => {
                errors += 1;
                println!("{}", json!({"turn":turn,"error_at":elapsed()}));
            }
            Ok(Ok(t)) => {
                errors = 0;
                let answer = match t.messages.last() {
                    Some(Message::Assistant(r)) => r.text.as_str(),
                    _ => "",
                };
                let hits = ids
                    .iter()
                    .filter(|id| answer.contains(id.0.as_str()))
                    .count();
                println!(
                    "{}",
                    json!({"turn":turn,"end":elapsed(),"hits":hits,"paired":ids.iter().filter(|d| d.paired(answer)).count(),"paused":t.paused,"chars":answer.chars().count()})
                );
                checkpoint = t.checkpoint;
                history = t.messages;
            }
        }
    }
    println!(
        "{}",
        json!({"done":elapsed(),"attempts":total,"errors":errors})
    );
    Ok(())
}
