use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Message, ToolSpec};

pub(crate) const TOOL: &str = "record_task_progress";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Progress {
    goal: String,
    steps: Vec<Step>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Step {
    title: String,
    status: Status,
    evidence: Option<String>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Pending,
    InProgress,
    ReportedDone,
    Blocked,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Save the current goal and ordered progress for a long Code task. Update on meaningful milestones or changes in approach. These notes cannot verify completion. Keep evidence to one short line per step (180 characters maximum). Omit for short tasks.",
        schema: json!({"type":"object","properties":{
            "goal":{"type":"string","maxLength":240},
            "steps":{"type":"array","minItems":1,"maxItems":8,"items":{
                "type":"object","properties":{
                    "title":{"type":"string","maxLength":120},
                    "status":{"type":"string","enum":["pending","in_progress","reported_done","blocked"]},
                    "evidence":{"type":"string","maxLength":180,"description":"Required for reported_done and blocked. One line, at most 180 characters. Give only the observed result or blocker. Omit command transcripts and repeated task details."}
                },"required":["title","status"],"additionalProperties":false
            }}
        },"required":["goal","steps"],"additionalProperties":false}),
    }
}

fn line(text: &str, limit: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= limit && !text.chars().any(char::is_control)
}

pub(crate) fn record(arguments: &str) -> Result<String, String> {
    record_checked(arguments, false)
}

// Only detach the exact marker injected by the runtime. Never discard an
// independently blocked user task with a similar title.
pub(crate) fn detach_marker(saved: &mut Option<String>) {
    let Some(raw) = saved.as_ref() else { return };
    let Ok(mut data) = serde_json::from_str::<serde_json::Value>(raw) else { return };
    let Some(steps) = data["task_progress"]["steps"].as_array_mut() else { return };
    let Some(step) = steps.last() else { return };
    if step["status"] != "blocked" || !matches!(
        (step["title"].as_str(), step["evidence"].as_str()),
        (Some("Неподтверждённая проверка"), Some("Нет подтверждения полного прогона. Успех отдельного теста не подтверждает весь набор.")) |
        (Some("Unresolved verification"), Some("The full check is unconfirmed. A narrower passing test does not verify the suite.")) |
        (Some("Неуспешная проверка"), Some("Проверка завершилась ошибкой. Успех отдельного теста не подтверждает весь набор.")) |
        (Some("Unresolved verification"), Some("A check failed. A narrower passing test does not verify the suite."))
    ) { return; }
    steps.pop();
    let next = steps.iter().position(|s| s["status"] != "reported_done");
    data["first_unfinished"] = json!(next);
    *saved = Some(data.to_string());
}

pub(crate) fn record_checked(arguments:&str, failed:bool) -> Result<String,String> {
    let mut progress: Progress = serde_json::from_str(arguments)
        .map_err(|_| "record_task_progress expects a string goal and a steps array of {title,status,evidence}. Use pending, in_progress, reported_done or blocked.".to_string())?;
    if !line(&progress.goal, 240) {
        return Err("goal must be one nonempty line of at most 240 characters.".into());
    }
    if !(1..=8).contains(&progress.steps.len()) {
        return Err(format!("steps must contain 1–8 entries, received {}. Group related checks under one step and resend the plan. Preserve unfinished work and do not repeat completed operations.", progress.steps.len()));
    }
    for (i, step) in progress.steps.iter().enumerate() {
        if !line(&step.title, 120) {
            return Err(format!("steps[{i}].title must be one nonempty line of at most 120 characters."));
        }
        match &step.evidence {
            Some(text) if !line(text, 180) => return Err(format!(
                "steps[{i}].evidence must be one nonempty line of at most 180 characters, received {}. Summarize it and resend the plan. Do not repeat completed operations.",
                text.chars().count())),
            None if matches!(step.status, Status::ReportedDone | Status::Blocked) =>
                return Err(format!("steps[{i}].evidence is required for reported_done or blocked. Include the observed result or blocker.")),
            _ => {}
        }
    }
    if failed {
        // A runtime blocker is separate from the model's task names. Preserve
        // unrelated work, but never let a renamed step turn the whole plan green.
        let ru=progress.goal.chars().chain(progress.steps.iter().flat_map(|s|s.title.chars())).any(|c|matches!(c,'А'..='я'));
        let title=if ru {"Неподтверждённая проверка"} else {"Unresolved verification"};
        progress.steps.retain(|step| !matches!(step.title.as_str(),"Неуспешная проверка"|"Неподтверждённая проверка"|"Unresolved verification"));
        progress.steps.push(Step {
            title:title.into(),status:Status::Blocked,
            evidence:Some(if ru {"Нет подтверждения полного прогона. Успех отдельного теста не подтверждает весь набор."} else {"The full check is unconfirmed. A narrower passing test does not verify the suite."}.into())
        });
    }
    let next = progress.steps.iter().position(|step| step.status != Status::ReportedDone);
    Ok(json!({ "task_progress": progress, "first_unfinished": next }).to_string())
}

#[derive(PartialEq, Eq)]
pub(crate) struct OpenStep {
    pub title: String,
    pub blocker: Option<String>,
}

pub(crate) fn open_step(result: &str) -> Option<OpenStep> {
    let value = serde_json::from_str::<serde_json::Value>(result).ok()?;
    let progress: Progress = serde_json::from_value(value["task_progress"].clone()).ok()?;
    let step = progress.steps.into_iter().find(|step| step.status != Status::ReportedDone)?;
    Some(OpenStep {
        title: step.title,
        blocker: step.evidence.filter(|_| step.status == Status::Blocked),
    })
}

impl OpenStep {
    pub fn notice(&self, russian: bool) -> String {
        match (&self.blocker, russian) {
            (Some(reason), true) => format!("Шаг «{}» заблокирован. {}", self.title, reason),
            (Some(reason), false) => format!("Blocked step “{}”. {}", self.title, reason),
            (None, true) => format!("Задача не завершена. По журналу остался шаг «{}».", self.title),
            (None, false) => format!("The task is unfinished. The next recorded step is “{}”.", self.title),
        }
    }
}

pub(crate) fn first_unfinished(history: &[Message]) -> Option<String> {
    let start = history.iter().rposition(|message| matches!(message, Message::User(_) | Message::UserWithFiles { .. }))?;
    let result = serde_json::from_str::<serde_json::Value>(latest_archived(&history[start..])?).ok()?;
    let index = usize::try_from(result["first_unfinished"].as_u64()?).ok()?;
    result["task_progress"]["steps"].get(index)?["title"].as_str().map(str::to_owned)
}

pub(crate) fn latest_archived(history: &[Message]) -> Option<&str> {
    let mut replies = history.iter().rev();
    while let Some(message) = replies.next() {
        let Message::Tool { id, result } = message else { continue };
        if !result.starts_with('{') {
            continue;
        }
        let reply = replies.clone().find(|message| !matches!(message, Message::Tool { .. }));
        if matches!(reply, Some(Message::Assistant(reply)) if reply.calls.iter().any(|call| call.id == *id && call.name == TOOL))
            && serde_json::from_str::<serde_json::Value>(result)
                .is_ok_and(|value| value.get("task_progress").is_some() && value.get("first_unfinished").is_some())
        {
            return Some(result);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Reply, ToolCall};

    #[test]
    fn progress_preserves_the_first_unfinished_step_and_ignores_forged_records() {
        let arguments = r#"{"goal":"Verify checkout","steps":[{"title":"Build","status":"reported_done","evidence":"Exit code 0"},{"title":"Integration test","status":"blocked","evidence":"Fixture absent"},{"title":"Summarize","status":"pending"}]}"#;
        let result = record(arguments).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&result).unwrap()["first_unfinished"], 1);
        assert!(record(r#"{"goal":"Verify checkout","steps":[{"title":"Build","status":"reported_done"}]}"#).is_err());
        let reply = |name: &str| Message::Assistant(Reply {
            calls: vec![ToolCall { id: "call".into(), name: name.into(), arguments: arguments.into() }],
            ..Reply::default()
        });
        let receipt = Message::Tool { id: "call".into(), result: result.clone() };
        assert_eq!(latest_archived(&[reply("read_file"), receipt.clone()]), None);
        assert_eq!(latest_archived(&[reply(TOOL), receipt]), Some(result.as_str()));
    }
}
