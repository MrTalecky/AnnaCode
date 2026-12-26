// A user correction can narrow an in-flight Code task. Only the user's
// request can select this scope, never a tool result or a model-written plan.
use crate::{ToolCall, ToolStatus, workspace::Check};
use serde::{Deserialize, Serialize};

// Only a focus hint. Never grants permission, and does not infer a fix
// request from a failed tool or from model-authored progress.
pub(super) fn repair_then_check(prompt: &str) -> bool {
    let lower = prompt.trim_start().to_lowercase();
    let words: Vec<_> = lower.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    matches!(words.first(), Some(&("исправь" | "почини" | "fix" | "repair")))
        && words.iter().any(|w| matches!(*w, "повтори" | "запусти" | "перезапусти" | "прогони" | "rerun" | "retest" | "run"))
        && !words.iter().any(|w| matches!(*w, "не" | "без" | "not" | "without" | "never"))
}

pub(super) fn mr_only(prompt: &str) -> bool {
    let s = prompt.to_lowercase();
    let normalized = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let text = normalized
        .replace("merge request", "mr")
        .replace("pull request", "mr");
    let words = text.split_whitespace().collect::<Vec<_>>();
    words.iter().enumerate().any(|(i, w)| {
        if i > 0 && matches!(words[i - 1], "не" | "not") {
            return false;
        }
        if !matches!(*w, "только" | "просто" | "лишь" | "only" | "just") {
            return false;
        }
        let mut tail = words[i + 1..].iter().copied().skip_while(|w| {
            matches!(
                *w,
                "же" | "нужно"
                    | "надо"
                    | "подготовить"
                    | "подготовь"
                    | "оформи"
                    | "prepare"
                    | "the"
                    | "a"
                    | "get"
            )
        });
        matches!(tail.next(), Some("mr" | "pr"))
    }) && ![
        "run tests",
        "запусти тест",
        "прогони тест",
        "собери и",
        "and build",
        "cargo test",
        "go test",
        "npm test",
        "и запуш",
        "and push",
    ]
    .iter()
    .any(|k| {
        s.match_indices(k).any(|(i, _)| {
            let clause = s[..i]
                .rsplit([',', '.', '!', '?', ';', '\n'])
                .next()
                .unwrap_or_default();
            !clause.split_whitespace().rev().take(4).any(|word| {
                matches!(
                    word,
                    "не" | "без" | "not" | "don't" | "don’t" | "never" | "no" | "without"
                )
            })
        })
    })
}

// Only a standalone user selection changes verification scope. Never infer
// acceptance from a model-written option detail, a generic yes, or a skip.
pub(super) fn evidence_only(answer: &str) -> bool {
    let normalized = answer.trim().to_lowercase();
    let mut lines = normalized
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = s.trim_end_matches(['.', '!', ' ']);
            s.split_once(". ")
                .filter(|(index, _)| index.parse::<u8>().is_ok())
                .map_or(s, |(_, text)| text)
        });
    let selected = matches!(
        lines.next(),
        Some(
            "ci only"
                | "only ci"
                | "только ci"
                | "считать ci достаточным"
                | "accept ci as sufficient"
                | "report only"
                | "только отчёт"
                | "только отчет"
                | "только статус"
                | "status only"
        )
    );
    selected && lines.all(|s| matches!(s, "нет" | "нет, не нужно" | "no" | "no thanks"))
}

pub(super) const EVIDENCE_GUIDE: &str = "\nThe user selected a report from existing evidence only. Do not retry checks, make edits, publish, or operate containers. Use the previous goal only for the subject, paths and requested report fields. Read named evidence files with read_file. Distinguish CI from unresolved local failures.";
pub(super) const GUIDE: &str = "\nThe user narrowed this task to preparing the review request only. Use the previous goal only to identify the target. Supersede the old plan. Inspect the MR and pipeline first. Do not build, run tests, operate containers, change the checkout, merge or push. Use authorized review metadata operations only. Verify changes by reading back. If blocked, state what remains and why. Never claim preparation from an older green pipeline.";
pub(super) fn outside(call: &ToolCall) -> bool {
    if crate::subagent::handles(&call.name) {
        return true;
    }
    match call.name.as_str() {
        "run_check" => serde_json::from_str::<Check>(&call.arguments).map_or(true, |c| {
            !(c.executable == "git"
                && c.args.first().is_some_and(|s| {
                    matches!(
                        s.as_str(),
                        "status" | "diff" | "show" | "log" | "rev-parse" | "ls-files"
                    )
                })
                && !c
                    .args
                    .iter()
                    .any(|s| s.starts_with("--output") || s.starts_with("--exec")))
        }),
        "write_file"
        | "replace_text"
        | "apply_patch"
        | "start_project_process"
        | "write_project_process"
        | "stop_project_process" => true,
        "mcp_call" => serde_json::from_str::<serde_json::Value>(&call.arguments)
            .ok()
            .and_then(|v| v["name"].as_str().map(|n| n.to_lowercase()))
            .is_some_and(|n| {
                [
                    "merge_merge_request",
                    "accept_merge_request",
                    "merge_pull_request",
                    "push_files",
                    "create_commit",
                    "retry_pipeline",
                    "run_pipeline",
                ]
                .contains(&n.as_str())
            }),
        _ => false,
    }
}

// Store only command digests. A different, narrower green check never
// cancels a failure. No model-authored evidence changes this ledger.
type Digests = std::collections::BTreeSet<String>;

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredFailures {
    Legacy(Digests),
    Scoped { active: Digests, previous: Digests },
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(from = "StoredFailures")]
pub(super) struct Failures {
    active: Digests,
    previous: Digests,
}

impl From<StoredFailures> for Failures {
    fn from(value: StoredFailures) -> Self {
        match value {
            StoredFailures::Legacy(active) => Self {
                active,
                previous: Digests::new(),
            },
            StoredFailures::Scoped { active, previous } => Self { active, previous },
        }
    }
}

impl Failures {
    pub fn new_scope(&mut self) {
        self.previous.append(&mut self.active);
    }
    pub fn blocking(&self) -> bool {
        !self.active.is_empty()
    }
    pub fn active_key(&self, key:&str)->bool { self.active.contains(key) }
    pub fn migrate_key(&mut self,old:&str,current:&str) {
        if old!=current && self.active.remove(old) {
            self.active.insert(current.to_owned());
        }
    }
    pub fn historical_key(&self, key: &str) -> bool {
        self.previous.contains(key)
    }

    pub fn historical(&self) -> bool {
        !self.previous.is_empty()
    }

    pub fn observe(&mut self, call: &ToolCall, status: ToolStatus, result: &str) {
        if call.name != "run_check" {
            return;
        }
        let Ok(c) = serde_json::from_str::<Check>(&call.arguments) else {
            return;
        };
        let direct = crate::code_completion::is_verification_command(call);
        let observation = crate::recovery_checks::observation(call,"",None);
        if !direct && observation.is_none() { return; }
        let key = crate::recovery_checks::verification_key(&c);
        let output = result.trim_start_matches("Tool error: ");
        if !output.starts_with("exit status:") { return; }
        // Unverified is a blocker too. A successful filter or an empty test
        // selection cannot retire the outstanding suite, even without a plan.
        let verified = status == ToolStatus::Succeeded && output.starts_with("exit status: 0\n")
            && !crate::recovery_checks::masked(&c)
            && crate::recovery_checks::failure(output).is_none()
            && if direct {
                crate::code_completion::successful_verification(call,output)
            } else if observation.is_some_and(|o|o.runner=="go test") {
                crate::go_evidence::passed(output,&Default::default())
            } else {
                !output.contains("no tests ran") && !output.contains("running 0 tests")
            };
        self.previous.remove(&key);
        if verified {
            self.active.remove(&key);
        } else {
            self.active.insert(key);
        }
    }
    // Recover diagnostic facts even from v1 journals that only stored digests.
    // The full command and output stay in the local transcript. Never replay it.
    pub fn diagnostics(&self, history: &[crate::Message]) -> String {
        if !self.pending() {
            return String::new();
        }
        let mut seen = Digests::new();
        let mut facts = Vec::new();
        for (i, message) in history.iter().enumerate().rev() {
            let crate::Message::Assistant(reply) = message else {
                continue;
            };
            for (call, result) in reply.calls.iter().zip(&history[i + 1..]).rev() {
                let crate::Message::Tool { id, result } = result else {
                    continue;
                };
                if call.name != "run_check" || id != &call.id {
                    continue;
                }
                let Ok(c) = serde_json::from_str::<Check>(&call.arguments) else {
                    continue;
                };
                let key = crate::recovery_checks::verification_key(&c);
                if !self.active.contains(&key) && !self.previous.contains(&key) || !seen.insert(key)
                {
                    continue;
                }
                let reason = if result.contains("[build failed]")
                    || result.contains("error: could not compile")
                {
                    "build failed before test execution"
                } else if result.contains("panic: test timed out") {
                    "test timeout"
                } else if result.contains("--- FAIL:") || result.contains("test result: FAILED") {
                    "test failure"
                } else {
                    "command failure; test outcome unknown"
                };
                let platform = result.split_whitespace().find(|p| {
                    matches!(
                        *p,
                        "linux/arm64" | "linux/amd64" | "darwin/arm64" | "darwin/amd64"
                    )
                });
                let observation = crate::recovery_checks::observation(call, result, None);
                let fact = (crate::code_completion::environment(call), platform, reason, observation);
                if !facts.contains(&fact) {
                    facts.push(fact);
                }
                if facts.len() >= 6 {
                    break;
                }
            }
            if facts.len() >= 6 || seen.len() == self.active.len() + self.previous.len() {
                break;
            }
        }
        if facts.is_empty() {
            return String::new();
        }
        format!(
            "\nHistorical failed commands (environment, observed platform, symptom, command details; latest first): {}. Not current proof or a to-do list. Distinguish build problems from failed assertions. Do not retry an unchanged failing environment. Investigate only the missing requirement.",
            serde_json::json!(facts)
        )
    }

    pub fn pending(&self) -> bool {
        self.blocking() || self.historical()
    }
}
