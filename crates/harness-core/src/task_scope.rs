// A user correction can narrow an in-flight Code task. Only the user's
// request can select this scope, never a tool result or a model-written plan.
use crate::{ToolCall, ToolStatus, workspace::Check};
use serde::{Deserialize, Serialize};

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

pub(super) const GUIDE: &str = "\nThe user narrowed this task to preparing the review request only. Supersede the old plan. Inspect the MR and pipeline first. Do not build, run tests, operate containers, change the checkout, merge or push. Use authorized review metadata operations only. Verify changes by reading back. If blocked, state what remains and why. Never claim preparation from an older green pipeline.";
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
#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Failures(std::collections::BTreeSet<String>);
impl Failures {
    pub fn observe(&mut self, call: &ToolCall, status: ToolStatus, result: &str) {
        if call.name != "run_check" {
            return;
        }
        let Ok(c) = serde_json::from_str::<Check>(&call.arguments) else {
            return;
        };
        let wrapper = matches!(
            c.executable.as_str(),
            "docker" | "podman" | "sh" | "bash" | "zsh" | "env"
        );
        let runner = |a: &str, b: Option<&str>| {
            matches!(
                (a, b),
                ("go" | "npm" | "cargo" | "pnpm" | "yarn", Some("test"))
                    | ("go", Some("vet"))
                    | ("pytest", _)
            )
        };
        let nested = wrapper
            && (c
                .args
                .iter()
                .enumerate()
                .any(|(i, w)| runner(w, c.args.get(i + 1).map(String::as_str)))
                || c.args.iter().any(|arg| {
                    arg.split(['&', ';', '|', '\n']).any(|segment| {
                        let mut words = segment.split_whitespace().skip_while(|w| w.contains('='));
                        runner(words.next().unwrap_or_default(), words.next())
                    })
                }));
        if !crate::code_completion::is_verification_command(call) && !nested {
            return;
        }
        let key = c.receipt_hash();
        if result.lines().any(|l| {
            l.starts_with("--- FAIL:")
                || l.starts_with("FAIL\t")
                || l.starts_with("test result: FAILED")
        }) || (result
            .trim_start_matches("Tool error: ")
            .starts_with("exit status:")
            && !result.starts_with("exit status: 0\n"))
        {
            self.0.insert(key);
        } else if status == ToolStatus::Succeeded && result.starts_with("exit status: 0\n") {
            self.0.remove(&key);
        }
    }
    pub fn pending(&self) -> bool {
        !self.0.is_empty()
    }
}
