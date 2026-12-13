// Keep a bounded, per-input projection of successful issue reads outside model
// history. Public passage verification must never certify private tracker data.
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct Issues(Vec<Value>);

fn project(item: &Value, detail: bool) -> Option<Value> {
    let id = item["idReadable"].as_str()?;
    let (project, number) = id.rsplit_once('-')?;
    if id.len() > 64
        || project.is_empty()
        || number.is_empty()
        || !project
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        || !number.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let summary = item["summary"].as_str()?.trim();
    if summary.is_empty() {
        return None;
    }
    let mut row = json!({"idReadable":id,"summary":summary.chars().take(180).collect::<String>()});
    if detail && let Some(description) = item["description"].as_str() {
        row["description"] = description.chars().take(1200).collect::<String>().into();
    }
    Some(row)
}

impl Issues {
    pub fn capture(&mut self, result: &Value, target: &str) {
        // Keep the version from the approved tracker query, even after compaction.
        let version = target
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .map(|s| s.trim_matches('.'))
            .find(|s| s.split('.').count() >= 3 && !s.contains(".."));
        if result["isError"] == true {
            return;
        }
        if let Some(data) = result.get("structuredContent") {
            self.payload(data, version);
        }
        if let Some(blocks) = result["content"].as_array() {
            for block in blocks {
                if let Some(text) = block["text"].as_str()
                    && let Ok(data) = serde_json::from_str::<Value>(text)
                {
                    self.payload(&data, version);
                }
            }
        }
    }

    fn payload(&mut self, data: &Value, version: Option<&str>) {
        if data["success"] != true {
            return;
        }
        let payload = &data["payload"];
        let relevant = |row: &Value| {
            version.is_none_or(|v| {
                row["summary"]
                    .as_str()
                    .unwrap_or_default()
                    .split(|c: char| !c.is_ascii_digit() && c != '.')
                    .any(|token| token.trim_matches('.') == v)
            })
        };
        if let Some(row) = project(&payload["issue"], true)
            && relevant(&row)
        {
            self.0.retain(|old| old["idReadable"] != row["idReadable"]);
            let position = self
                .0
                .partition_point(|old| old.get("description").is_some());
            self.0.insert(position, row);
            self.0.truncate(24);
        }
        if let Some(items) = payload["items"].as_array() {
            for item in items {
                if self.0.len() >= 24 {
                    break;
                }
                if let Some(row) = project(item, false)
                    && relevant(&row)
                    && !self
                        .0
                        .iter()
                        .any(|old| old["idReadable"] == row["idReadable"])
                {
                    self.0.push(row);
                }
            }
        }
    }

    // A card number is the tracker key, not another identifier in its description.
    pub fn requested_key(&self, prompt: &str) -> Option<String> {
        let lower = prompt.to_lowercase();
        if self.0.len() != 1 || !["номер карточки", "номер задачи", "ключ задачи", "issue key", "issue id", "ticket number"]
            .iter().any(|phrase| lower.contains(phrase)) {
            return None;
        }
        let key = self.0[0]["idReadable"].as_str()?;
        crate::web_evidence::linked_pages(prompt).iter().any(|url| {
            url.host_str().is_some_and(|host| host.starts_with("youtrack.") || host.ends_with(".youtrack.cloud"))
                && url.path().split_once("/issue/").and_then(|(_, tail)| tail.split('/').next()) == Some(key)
        }).then(|| key.to_owned())
    }

    pub fn key_fallback(&self, key: &str) -> String {
        let title = self.0.iter().find(|row| row["idReadable"] == key)
            .and_then(|row| row["summary"].as_str()).unwrap_or_default();
        let plain = title.split_whitespace().collect::<Vec<_>>().join(" ").replace('`', "ʼ");
        format!("YouTrack · {key} — `{plain}`")
    }

    pub fn compact(&self) -> Option<String> {
        if self.0.is_empty() {
            return None;
        }
        Some(json!({"structuredContent":{"success":true,"truncated":true,"payload":{"items":self.0}}}).to_string())
    }

    pub fn combine(&self, public: &mut String, verified: bool, ru: bool) {
        if self.0.is_empty() {
            return;
        }
        let mut answer = if ru {
            "В YouTrack найдены задачи"
        } else {
            "Issues found in YouTrack"
        }
        .to_owned();
        for (index, row) in self.0.iter().take(8).enumerate() {
            // Inline code prevents tracker titles from creating links or markup.
            let title = row["summary"]
                .as_str()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace('`', "ʼ");
            answer.push_str(&format!(
                "\n- {} — `{}`",
                row["idReadable"].as_str().unwrap(),
                title
            ));
            if index < 3
                && let Some(description) = row["description"].as_str()
            {
                let plain = description
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace('`', "ʼ");
                if !plain.is_empty() {
                    let excerpt = plain.chars().take(170).collect::<String>();
                    let end = if excerpt.len() < plain.len() {
                        "…"
                    } else {
                        ""
                    };
                    answer.push_str(&format!("\n  > `{excerpt}{end}`"));
                }
            }
        }
        answer.push_str("\n\n");
        if verified {
            answer.push_str(if ru {
                "По открытым источникам\n\n"
            } else {
                "Public sources\n\n"
            });
            answer.push_str(public);
        } else {
            answer.push_str(if ru {
                "Подтвердить сведения в открытых источниках не удалось."
            } else {
                "I could not independently verify the findings in public sources."
            });
        }
        *public = answer;
    }
}

#[test]
fn youtrack_release_filters_unrelated_cards_and_failed_responses() {
    let mut issues = Issues::default();
    for (id, title, success) in [
        ("QA-1", "Release 2.0.0", true),
        ("QA-2", "Release 12.0.0", true),
        ("QA-3", "Release 2.0.0", false),
    ] {
        issues.capture(
            &json!({"structuredContent":{"success":success,"payload":{"issue":{
            "idReadable":id,"summary":title,"description":"RC1 checklist"}}}}),
            "find 2.0.0",
        );
    }
    let mut answer = String::new();
    issues.combine(&mut answer, false, false);
    assert!(answer.contains("QA-1") && answer.contains("RC1 checklist"));
    assert!(!answer.contains("QA-2") && !answer.contains("QA-3"));
}

#[test]
fn requested_key_requires_matching_successful_tracker_evidence() {
    let mut issues = Issues::default();
    let prompt = "https://youtrack.example.org/issue/QA-21 Назови номер карточки и версию";
    assert!(issues.requested_key(prompt).is_none());
    issues.capture(&json!({"structuredContent":{"success":true,"payload":{"issue":{
        "idReadable":"QA-21","summary":"Release","description":"Example 432"}}}}), "");
    assert_eq!(issues.requested_key(prompt).as_deref(), Some("QA-21"));
    assert!(issues.requested_key(&prompt.replace("QA-21", "QA-210")).is_none());
    assert!(issues.requested_key(&prompt.replace("номер карточки", "статус")).is_none());
}
