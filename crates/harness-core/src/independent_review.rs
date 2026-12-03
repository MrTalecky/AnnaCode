use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{
    Attachment, Event, Host, Message, Provider, SubagentEvent, ToolCall, Workspace, subagent,
    tool_result, workspace,
};

const PROMPT: &str = include_str!("../prompts/independent-review.md");
const MAX_PACKET_TEXT: usize = 24 * 1024;
const MAX_DIFF: usize = 12 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    Passed,
    Failed,
    Blocked,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    status: ReviewVerdict,
    summary: String,
}

pub(crate) fn requested(task: &str) -> bool {
    let lower = task.trim().to_lowercase();
    lower.starts_with("/review ")
        || lower.lines().any(|line| {
            let line = line.trim();
            !line.starts_with(['>', '`'])
                && ![
                    "without an independent",
                    "no independent",
                    "skip independent",
                    "без независим",
                    "не делай независим",
                    "не нужна независим",
                    "не нужна отдельная проверка",
                ]
                .iter()
                .any(|phrase| line.contains(phrase))
                && [
                    "require independent review",
                    "with independent review",
                    "with an independent review",
                    "request an independent review",
                    "independent verification",
                    "independent review please",
                    "independently verify",
                    "independent verifier",
                    "независимую проверку",
                    "независимой проверкой",
                    "независимая проверка",
                    "отдельным агентом",
                    "отдельного проверяющего",
                ]
                .iter()
                .any(|phrase| line.contains(phrase))
        })
}

pub(crate) struct Candidate<'a> {
    pub id: &'a str,
    pub result: &'a str,
    pub visual: Option<&'a str>,
    pub workspace: Option<&'a Workspace>,
    pub artifacts: Option<&'a Workspace>,
}

pub(crate) async fn review(
    provider: &impl Provider,
    host: &impl Host,
    cancel: &CancellationToken,
    task: &str,
    attachments: &[Attachment],
    input: Candidate<'_>,
) -> Result<String, String> {
    let russian = task
        .chars()
        .any(|character| matches!(character, 'А'..='я' | 'ё' | 'Ё'));
    let id = format!("verifier-{}", input.id);
    let diff = if let Some(workspace) = input.workspace {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err("Turn canceled.".into()),
            diff = workspace.diff() => diff.ok(),
        }
    } else {
        None
    };
    let patch = diff
        .as_ref()
        .map(|value| value.patch.as_str())
        .filter(|patch| !patch.is_empty());
    let named_source = input.workspace.or(input.artifacts).zip(named_file(task));
    let mut evidence: Vec<String> = attachments
        .iter()
        .filter(|file| file.content.is_some())
        .map(|file| file.name.clone())
        .collect();
    if let Some(patch) = patch {
        evidence.push(
            if patch.len() > MAX_DIFF {
                "Git diff excerpt"
            } else {
                "Git diff snapshot"
            }
            .into(),
        );
    }
    if input.visual.is_some() {
        evidence.push("Rendered visual specification".into());
    }
    if input.workspace.is_some() {
        evidence.push("Read-only Code worktree".into());
    } else if input.artifacts.is_some() {
        evidence.push("Read-only chat artifacts".into());
    }
    if let Some((_, path)) = named_source {
        evidence.push(path.into());
    }
    host.emit(Event::IndependentReviewStarted {
        id: id.clone(),
        task: task.into(),
        candidate: input.result.into(),
        evidence,
        history_messages: 0,
    });
    let report = if input.result.trim().is_empty() && input.visual.is_none() && patch.is_none() {
        Err("No candidate result was available to verify.".into())
    } else if task.len() + input.result.len() + input.visual.map_or(0, str::len) > MAX_PACKET_TEXT {
        Err(
            "The review packet exceeded the supported size. Review one deliverable at a time."
                .into(),
        )
    } else {
        let named_file = if let Some((workspace, path)) = named_source {
            let name = if input.workspace.is_some() {
                "read_file"
            } else {
                "read_artifact"
            };
            let call = ToolCall {
                id: "verifier-source".into(),
                name: name.into(),
                arguments: json!({"path": path}).to_string(),
            };
            host.emit(Event::SubagentActivity {
                id: id.clone(),
                event: SubagentEvent::ToolStarted {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    input: call.arguments.clone(),
                },
            });
            let read = if input.workspace.is_some() {
                workspace::execute(workspace, &call, host, cancel).await
            } else {
                workspace::read_artifact(workspace, &call).map_err(Into::into)
            };
            let (status, text) = tool_result::report(read);
            let end = text.floor_char_boundary(text.len().min(4096));
            host.emit(Event::SubagentActivity {
                id: id.clone(),
                event: SubagentEvent::ToolFinished {
                    id: call.id,
                    result: text[..end].into(),
                    status,
                },
            });
            Some(
                json!({"path":path, "status":status, "content":&text[..end], "truncated":end < text.len()}),
            )
        } else {
            None
        };
        let text = json!({
            "original_task": task,
            "candidate_result": input.result,
            "rendered_visual": input.visual,
            "named_source": named_file,
            "git_diff": patch.map(|patch| {
                let end = patch.floor_char_boundary(patch.len().min(MAX_DIFF));
                json!({"base": diff.as_ref().and_then(|value| value.base.as_deref()), "patch": &patch[..end], "truncated": end < patch.len()})
            }),
        }).to_string();
        let user = if attachments.is_empty() {
            Message::User(text)
        } else {
            Message::UserWithFiles {
                text,
                files: attachments.to_vec(),
            }
        };
        let mut system = PROMPT.to_owned();
        if input.workspace.is_none() && input.artifacts.is_some() {
            system.push_str("\nUse read_artifact for saved text files in this chat.");
        }
        let messages = vec![Message::System(system), user];
        let response = subagent::run_context(
            provider,
            input.workspace.or(input.artifacts),
            host,
            cancel,
            messages,
            |event| {
                host.emit(Event::SubagentActivity {
                    id: id.clone(),
                    event,
                })
            },
            if input.workspace.is_some() {
                subagent::ChildAccess::ReadFiles
            } else {
                subagent::ChildAccess::ReadArtifacts
            },
        )
        .await;
        response.and_then(|reply| parse_report(&reply))
    };
    if cancel.is_cancelled() {
        return Err("Turn canceled.".into());
    }
    let report = report.unwrap_or_else(|error| Report {
        status: ReviewVerdict::Blocked,
        summary: error.chars().take(500).collect(),
    });
    host.emit(Event::IndependentReviewFinished {
        id,
        verdict: report.status,
        summary: report.summary.clone(),
    });
    let label = match (report.status, russian) {
        (ReviewVerdict::Passed, true) => "Независимая проверка пройдена",
        (ReviewVerdict::Failed, true) => "Независимая проверка выявила дефект",
        (ReviewVerdict::Blocked, true) => "Независимая проверка не завершена",
        (ReviewVerdict::Passed, false) => "Independent review passed",
        (ReviewVerdict::Failed, false) => "Independent review found a defect",
        (ReviewVerdict::Blocked, false) => "Independent review blocked",
    };
    let summary = format!("**{label}.** {}", report.summary);
    Ok(match (report.status, input.result.trim()) {
        (_, "") => summary,
        (ReviewVerdict::Passed, text) => format!("{text}\n\n{summary}"),
        (_, text) => format!("{summary}\n\n{text}"),
    })
}

fn named_file(task: &str) -> Option<&str> {
    let quoted = task.split('`').skip(1).step_by(2);
    let bare = task.split_whitespace().map(|part| {
        part.trim_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | ':' | ';' | '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>'
            )
        })
    });
    quoted.chain(bare).find(|path| {
        !path.contains("://")
            && path.len() <= 300
            && path.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext,
                    "txt"
                        | "md"
                        | "json"
                        | "csv"
                        | "html"
                        | "css"
                        | "js"
                        | "ts"
                        | "tsx"
                        | "rs"
                        | "py"
                        | "docx"
                )
            })
    })
}

fn parse_report(text: &str) -> Result<Report, String> {
    let text = text.trim();
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|text| text.strip_suffix("```"))
        .map_or(text, str::trim);
    let report: Report = serde_json::from_str(text)
        .map_err(|_| "The reviewer did not return a valid verdict.".to_owned())?;
    if report.summary.trim().is_empty() {
        return Err("The reviewer returned a verdict without evidence.".into());
    }
    Ok(report)
}
