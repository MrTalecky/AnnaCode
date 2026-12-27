// A user correction can narrow an in-flight Code task. Only the user's
// request can select this scope, never a tool result or a model-written plan.
use crate::{ToolCall, ToolStatus, workspace::Check};
use serde::{Deserialize, Serialize};

// Only a focus hint. Never grants permission, and does not infer a fix
// request from a failed tool or from model-authored progress.
fn repair_clause(prompt: &str) -> &str {
    // An independent prohibition on edits is not a negation of the run.
    // Keep exclusions on test selection in the clause.
    static EDIT_LIMIT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)[.!;,]\s*(?:не (?:меняй|изменяй|трогай|редактируй) тесты|(?:do not|don't) (?:change|edit|modify|touch) (?:the )?tests)[.!]?$").unwrap()
    });
    let text = prompt.trim();
    EDIT_LIMIT.find(text).map_or(text, |limit| &text[..limit.start()])
}

// A trailing ban on reading a file changes the contract, but does not
// narrow test selection. Keep the original text for read/argv inheritance.
fn verification_clause(prompt: &str) -> &str {
    static READ_LIMIT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)[.!;,\s]+(?:without reading|do not read|don't read|не читай|не читая|без чтения)\s+",
            r"(?:\x60[^:\x60\r\n]+\x60|[\p{L}\d_./-]+)[.!]?$"
        )).unwrap()
    });
    let text = repair_clause(prompt);
    READ_LIMIT.find(text).map_or(text, |limit| &text[..limit.start()])
}

pub(super) fn repair_then_check(prompt: &str) -> bool {
    let lower = verification_clause(prompt).to_lowercase();
    let words: Vec<_> = lower.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    matches!(words.iter().copied().skip_while(|w| matches!(*w, "please" | "пожалуйста")).next().as_ref(), Some(&("исправь" | "почини" | "fix" | "repair")))
        && words.iter().any(|w| matches!(*w, "повтори" | "запусти" | "перезапусти" | "прогони" | "rerun" | "retest" | "run"))
        && !words.iter().any(|w| matches!(*w, "не" | "без" | "not" | "without" | "never"))
}

// A changed command, path, subset or negation must start a new contract.
// This only preserves a requirement. Dispatch still checks approvals.
pub(super) fn same_check(prompt: &str, unfiltered: bool) -> bool {
    static SAME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)^(?:(?:исправь|почини)(?: ошибку| это)?[,]? и (?:повтори|запусти|перезапусти|прогони) ",
            r"(?:(?:весь|полный) набор(?: тестов)?|все тесты|ту же проверку|ту же команду)|",
            r"(?:fix|repair)(?: it| the failure| the problem)?[,]? and (?:rerun|run) ",
            r"(?:(?:the )?(?:(?:full|entire|same) )?(?:test )?suite|all (?:the )?tests|the same (?:check|command)))[.!]?$"
        )).unwrap()
    });
    let lower = prompt.trim().to_lowercase();
    SAME.is_match(&lower) && (unfiltered || lower.contains("ту же ") || lower.contains("same "))
}

// This is only evidence inheritance. A different target, a new command or
// a withdrawal must not restore an old read or cause an automatic rerun.
pub(super) fn continues_verification(prompt: &str) -> bool {
    static POLITE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(?:please|пожалуйста)[,\s]+|[,\s]+(?:please|пожалуйста)[.!]?$").unwrap()
    });
    let text = POLITE.replace_all(repair_clause(prompt), "");
    same_check(&text, true)
}

pub(super) fn requires_whole_suite(prompt: &str) -> bool {
    // Recognizing the requested coverage does not authorize reusing argv.
    // Extra wording can invalidate that reuse while still requiring all tests.
    static FULL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)\b(?:повтори|запусти|перезапусти|прогони|rerun|run|retest)\b",
            r"(?:[,\s]+(?:пожалуйста|please))?[,\s]+",
            r"(?:все\s+тесты|(?:весь|полный)\s+набор(?:\s+тестов)?|",
            r"all\s+(?:the\s+)?tests|(?:the\s+)?(?:full|entire)\s+(?:test\s+)?suite)\b",
            r"(?:[,\s]+(?:пожалуйста|please))?[\s.!]*$"
        )).unwrap()
    });
    (same_check(prompt, true) && !same_check(prompt, false))
        || (repair_then_check(prompt) && FULL.is_match(verification_clause(prompt)))
}

#[test]
fn same_suite_does_not_include_changed_scope() {
    assert!(!same_check("Исправь и повтори все тесты", false));
    assert!(same_check("Fix and rerun the same command", false));
    assert!(same_check("Fix it and rerun the entire test suite.", true));
    assert!(same_check("Почини ошибку и прогони все тесты", true));
    assert!(!same_check("Fix and rerun only the network tests", true));
    assert!(!same_check("Исправь и повтори весь набор без интеграций", true));
    assert!(!same_check("Fix and rerun all tests. Skip slow ones.", true));
    for scoped in ["Исправь и запусти все тесты модуля", "Fix and run all tests except slow ones",
                   "Fix and run all tests without integration tests",
                   "Fix and run all tests except slow ones without reading data.txt",
                   "Исправь, но не запускай все тесты", "Fix and run the same command"] {
        assert!(!requires_whole_suite(scoped));
    }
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
    Scoped {
        active: Digests, previous: Digests,
        #[serde(default)]
        recheck: Digests,
        #[serde(default)]
        failed_nodes: std::collections::BTreeMap<String, Digests>,
    },
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(from = "StoredFailures")]
pub(super) struct Failures {
    active: Digests,
    #[serde(skip_serializing_if="Digests::is_empty")]
    recheck: Digests,
    previous: Digests,
    #[serde(skip_serializing_if="std::collections::BTreeMap::is_empty")]
    failed_nodes: std::collections::BTreeMap<String, Digests>,
}

impl From<StoredFailures> for Failures {
    fn from(value: StoredFailures) -> Self {
        match value {
            StoredFailures::Legacy(active) => Self {
                active,
                previous: Digests::new(),
                recheck: Digests::new(),
                failed_nodes: Default::default(),
            },
            StoredFailures::Scoped { active, previous, recheck, failed_nodes } => Self { active, previous, recheck, failed_nodes },
        }
    }
}

impl Failures {
    // A previous revision owes verification, but supplies no current diagnosis.
    pub fn invalidate_revision(&mut self) {
        self.recheck.append(&mut self.active);
        self.failed_nodes.clear();
    }
    pub fn recheck_count(&self) -> usize { self.recheck.len() }
    pub fn new_scope(&mut self) {
        self.previous.append(&mut self.recheck);
        self.previous.append(&mut self.active);
        self.failed_nodes.clear();
    }
    pub fn blocking(&self) -> bool {
        !self.active.is_empty() || !self.recheck.is_empty()
    }
    pub fn active_key(&self, key:&str)->bool { self.active.contains(key) }
    pub fn omit_projected(&mut self, entries:&[crate::recovery_checks::Observation]){
        for entry in entries {
            self.active.remove(&entry.key);
        }
        self.recheck.clear();
    }
    pub fn migrate_key(&mut self,old:&str,current:&str)->bool {
        let changed=old!=current && (self.active.contains(old)||self.recheck.contains(old));
        if old!=current && self.recheck.remove(old) {
            self.recheck.insert(current.to_owned());
        }
        if old!=current && self.active.remove(old) {
            if let Some(nodes)=self.failed_nodes.remove(old) {
                self.failed_nodes.entry(current.into()).or_default().extend(nodes);
            }
            self.active.insert(current.to_owned());
        }
        changed
    }
    fn node_digest(node: &str) -> String {
        use sha2::{Sha256, Digest};
        format!("{:x}", Sha256::digest(node.as_bytes()))
    }

    // A changed argv is not generally equivalent. Retire a targeted pytest
    // failure only when the full run contains a passing node for the same
    // file or exact test. An aggregate summary alone is insufficient.
    pub fn reconcile_subset(&mut self, original: &str, call: &ToolCall, status: ToolStatus, output: &str) {
        use crate::code_contract::{Spec, Contract};
        if !self.blocking() || status != ToolStatus::Succeeded || call.name != "run_check"
            || !crate::code_completion::successful_verification(call,output)
            || output.to_lowercase().contains("skipped") || output.contains("deselected") { return; }
        let Some(args) = Contract::new(Spec::from_request(original)).simple_check() else { return };
        let Ok(prior) = serde_json::from_value::<Check>(args) else { return };
        let Ok(now) = serde_json::from_str::<Check>(&call.arguments) else { return };
        if prior.executable != now.executable || now.stdin.is_some() { return; }
        let old: Vec<_> = prior.args.iter().map(String::as_str).collect();
        let target = match (prior.executable.as_str(), old.as_slice()) {
            ("pytest", [path]) => *path,
            ("python"|"python3", ["-m","pytest",path]) if now.args.starts_with(&prior.args[..2]) => *path,
            _ => return,
        };
        if !target.split("::").next().is_some_and(|p|p.ends_with(".py")) { return; }
        let key = crate::recovery_checks::verification_key(&prior);
        let passed: Digests = output.lines().filter_map(|line| {
            let mut fields = line.split_whitespace();
            let node = fields.next()?;
            (fields.next()? == "PASSED" && (node == target || node.strip_prefix(target).is_some_and(|s|s.starts_with("::"))))
                .then(|| Self::node_digest(node))
        }).collect();
        let covered = match self.failed_nodes.get(&key) {
            Some(missing) => !missing.is_empty() && missing.is_subset(&passed),
            None => target.contains("::") && passed.contains(&Self::node_digest(target)),
        };
        if covered {
            self.active.remove(&key);
            self.failed_nodes.remove(&key);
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
        let output = result.trim_start_matches("Tool error: ");
        let missing=crate::recovery_blocker::missing_runner(status,output);
        let observation = crate::recovery_checks::observation(call,if missing {output} else {""},None);
        if !direct && observation.is_none() { return; }
        let key = crate::recovery_checks::verification_key(&c);
        if !missing && !output.starts_with("exit status:") { return; }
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
        self.recheck.remove(&key);
        if verified {
            self.active.remove(&key);
            self.failed_nodes.remove(&key);
        } else {
            // Persist only digests of failed pytest nodes, never raw IDs or parameters.
            if c.executable == "pytest" || c.args.get(1).is_some_and(|arg|arg=="pytest") {
                let mut failed = Digests::new();
                let mut errors = Digests::new();
                for line in output.lines() {
                    let mut parts = line.split_whitespace();
                    let Some((first, second)) = parts.next().zip(parts.next()) else { continue };
                    let (node, set) = match (first, second) {
                        ("FAILED", id) | (id, "FAILED") => (id, &mut failed),
                        ("ERROR", id) | (id, "ERROR") => (id, &mut errors),
                        _ => continue,
                    };
                    if node.contains(".py::") { set.insert(Self::node_digest(node)); }
                    if failed.len() + errors.len() > 128 { break; }
                }
                // A fixture error may refer to another test in the same file.
                // Only reconcile a complete summary, including setup/teardown.
                let summary = output.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("");
                let words: Vec<_> = summary.split_whitespace().collect();
                let count = |labels: &[&str]| words.windows(2)
                    .find(|pair| labels.contains(&pair[1].trim_end_matches(',')))
                    .map_or(Some(0), |pair| pair[0].parse::<usize>().ok());
                if failed.len() + errors.len() <= 128
                    && count(&["failed"]) == Some(failed.len())
                    && count(&["error", "errors"]) == Some(errors.len())
                {
                    failed.extend(errors);
                } else {
                    failed.clear();
                }
                self.failed_nodes.insert(key.clone(), failed);
            }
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
                let fact = (crate::code_completion::environment(call), platform, reason, observation.map(|o|o.context()));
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
