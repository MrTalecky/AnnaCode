use crate::{ChatCard, Event, Extensions, Host, Message, ToolSpec};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub(crate) const TOOL: &str = "propose_skills";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SkillProposal {
    pub name: String,
    pub description: String,
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SkillProposals {
    pub proposals: Vec<SkillProposal>,
}

impl SkillProposal {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(source) = &self.source_id {
            if self.target.is_some() || source.rsplit(':').next() == Some(&self.name) {
                return Err("A variation is a new personal skill. Give it a distinct name and omit target.".into());
            }
        }
        if self.name.len() > 64
            || !self.name.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
        {
            return Err("Use a lowercase kebab-case skill name of at most 64 characters.".into());
        }
        if !crate::chat_cards::line(&self.description, 1024)
            || self.description.contains(['<', '>'])
            || self.instructions.trim().is_empty()
            || self.instructions.len() > 40 * 1024
            || self
                .instructions
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
        {
            return Err(
                "Supply a short trigger description and the complete Markdown instructions.".into(),
            );
        }
        Ok(())
    }

    pub fn markdown(&self) -> String {
        format!(
            "---\nname: {}\ndescription: {}\n---\n\n{}\n",
            self.name,
            json!(self.description),
            self.instructions.trim()
        )
    }
}

// A matching brief or two recent results with the same fields can justify exposing
// the schema. The model still decides whether the new request repeats the work.
pub(crate) fn recurrence_hint(history: &[Message], prompt: &str) -> Option<&'static str> {
    let mut answer = None;
    let mut recent = Vec::with_capacity(2);
    for message in history.iter().rev() {
        match message {
            Message::Assistant(reply) if reply.calls.is_empty() && !reply.text.is_empty() => {
                answer.get_or_insert(reply.text.as_str());
            }
            Message::User(text) | Message::UserWithFiles { text, .. } => {
                let Some(completed) = answer.take() else {
                    continue;
                };
                if text.trim() == prompt.trim() {
                    // Resending the same request is not a new instance.
                    return None;
                }
                let prefix = text
                    .split_whitespace()
                    .zip(prompt.split_whitespace())
                    .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
                    .take(8)
                    .count();
                if prefix == 8 {
                    return Some("a previously completed brief has new inputs");
                }
                if recent.len() < 2 {
                    recent.push((text, completed));
                }
            }
            _ => (),
        }
    }
    let [(first, a), (second, b)] = recent.as_slice() else {
        return None;
    };
    if first == second || a == b {
        return None;
    }
    let labels = field_labels(a);
    if labels.len() >= 2 && labels.intersection(&field_labels(b)).take(2).count() == 2 {
        return Some("two recent results share named fields; compare the current task");
    }
    None
}

fn field_labels(answer: &str) -> HashSet<String> {
    answer
        .lines()
        .take(32)
        .filter_map(|line| {
            let (label, value) = line.split_once(':')?;
            let label =
                label.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '-' | '#'));
            if value.trim().is_empty()
                || label.is_empty()
                || label.len() > 96
                || label.split_whitespace().count() > 6
                || !label
                    .chars()
                    .all(|c| c.is_alphabetic() || c.is_whitespace() || c == '-')
            {
                return None;
            }
            Some(label.to_lowercase())
        })
        .collect()
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Show up to three complete skill drafts for the user to review and save. No disk writes. For updates read the current personal skill and provide its target ID. For imported or built-in skills use a new name.",
        schema: json!({"type":"object","additionalProperties":false,"required":["proposals"],"properties":{
            "proposals":{"type":"array","minItems":1,"maxItems":3,"items":{"type":"object","additionalProperties":false,"required":["name","description","instructions"],
            "properties":{"name":{"type":"string","maxLength":64,"pattern":"^[a-z0-9]+(-[a-z0-9]+)*$","description":"Unique ASCII slug using lowercase a-z, digits and single hyphens; transliterate if needed."},"description":{"type":"string","maxLength":1024,"description":"When to apply this skill."},"instructions":{"type":"string","description":"Complete reusable Markdown instructions. Use placeholders for changing inputs, including in examples. Leave this task’s identifiers and data out unless the user wants them as permanent defaults. The harness supplies frontmatter."},"source_id":{"type":"string","description":"Required for a personal variation: the exact ID of the original read in a prior response. Give the new skill a different name and omit target."},"target":{"type":"string","description":"Exact registered personal skill ID for an update. Omit for a new skill."}}}}
        }}),
    }
}

pub(crate) fn show(
    arguments: &str,
    extensions: &Extensions,
    read: &HashSet<String>,
    sources: &HashSet<String>,
    history: &[Message],
    host: &impl Host,
) -> Result<String, String> {
    let mut batch: SkillProposals = serde_json::from_str(arguments).map_err(|_| "Supply a proposals array with a name, description and complete instructions for each draft.")?;
    if !(1..=3).contains(&batch.proposals.len()) {
        return Err("Include one to three proposals.".into());
    }
    if let [draft] = batch.proposals.as_mut_slice()
        && draft.source_id.is_none() && draft.target.is_none() && sources.len() == 1
    {
        draft.source_id = sources.iter().next().cloned();
    }
    if !sources.is_empty()
        && !batch.proposals.iter().any(|draft| draft.source_id.as_ref().is_some_and(|id| sources.contains(id)))
    {
        return Err("For a variation, specify which inspected source_id this draft adapts.".into());
    }
    let mut names = HashSet::new();
    for draft in &mut batch.proposals {
        draft.validate()?;
        if let Some(source) = &draft.source_id {
            if !read.contains(source) || !extensions.skills.iter().any(|skill| &skill.id == source) {
                return Err("Read the registered source_id with read_skill before drafting its variation.".into());
            }
        }
        if draft.base_revision.is_some() || !names.insert(draft.name.clone()) {
            return Err("Use distinct names and leave revision tracking to the harness.".into());
        }
        if let Some(target) = &draft.target {
            let rev = extensions.personal_skill_revisions.get(target).ok_or("Only a personal skill can be replaced. Choose a different name and omit target for a personal variation.")?;
            if target.rsplit(':').next() != Some(draft.name.as_str()) || !read.contains(target) {
                return Err("Keep the current skill name and call read_skill with its exact ID before proposing a full replacement.".into());
            }
            draft.base_revision = Some(rev.clone());
        } else if extensions.skills.iter().any(|s| {
            s.id.rsplit(':')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(&draft.name))
        }) {
            return Err("That name is already registered. Choose a distinct name or revise an existing personal skill.".into());
        }
    }
    let fingerprints: Vec<_> = batch
        .proposals
        .iter()
        .map(|p| {
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(p).expect("serializable proposal"))
            )
        })
        .collect();
    for message in history {
        if let Message::Tool { result, .. } = message
            && result.starts_with("{\"reviewed_skill_proposals\":")
            && let Ok(previous) = serde_json::from_str::<serde_json::Value>(result)
            && previous["reviewed_skill_proposals"]
                .as_array()
                .is_some_and(|items| {
                    items
                        .iter()
                        .any(|v| fingerprints.iter().any(|id| v.as_str() == Some(id)))
                })
        {
            return Err("A draft in this batch is already in the conversation. Show only new or revised proposals.".into());
        }
    }
    let receipt = json!({"reviewed_skill_proposals":fingerprints,"status":"Drafts displayed. Save awaits the user's action."}).to_string();
    host.emit(Event::ChatCard {
        card: ChatCard::SkillProposals(batch),
        caption: None,
    });
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Permission;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Cards(Mutex<Vec<Event>>);
    impl Host for Cards {
        fn emit(&self, event: Event) {
            self.0.lock().unwrap().push(event);
        }
        async fn approve(&self, _: Permission) -> bool {
            panic!("Displaying drafts requires no permission");
        }
    }

    #[test]
    fn prefetches_only_for_a_completed_brief_with_changed_input() {
        let previous = "Prepare a release summary with the change and its verification. R-1";
        let next = "Prepare a release summary with the change and its verification. R-2";
        let mut history = vec![Message::User(previous.into())];
        assert!(recurrence_hint(&history, next).is_none());
        history.push(Message::Assistant(crate::Reply {
            text: "R-1 summary".into(),
            ..Default::default()
        }));
        assert!(recurrence_hint(&history, next).is_some());
        assert!(recurrence_hint(&history, previous).is_none());
        assert!(recurrence_hint(&history, "What is a release candidate?").is_none());
    }

    #[test]
    fn different_briefs_can_produce_the_same_structured_result() {
        let answer = |text: &str| {
            Message::Assistant(crate::Reply {
                text: text.into(),
                ..Default::default()
            })
        };
        let mut history = vec![
            Message::User("First order".into()),
            answer("Owner: Ada\nDate: Monday"),
            Message::User("Handle another shipment".into()),
            answer("**Date:** Friday\n**Owner:** Bo"),
        ];
        assert!(recurrence_hint(&history, "Process today's parcel").is_some());
        history.push(Message::User("How many arrived?".into()));
        history.push(answer("Two."));
        assert!(recurrence_hint(&history, "One more parcel").is_none());
    }

    #[test]
    fn a_personal_variation_requires_an_identifiable_registered_source() {
        let host = Cards::default();
        let id = "builtin:report";
        let extensions = Extensions {
            skills: vec![crate::Skill {
                id: id.into(),
                description: "Review a report".into(),
                instructions: "Check totals".into(),
                workflow: Default::default(),
            }],
            ..Default::default()
        };
        let read = HashSet::from([id.to_owned()]);
        let args = json!({"proposals":[{"name":"my-report","description":"Review my report","instructions":"Check totals and dates."}]}).to_string();
        let ambiguous = HashSet::from([id.to_owned(), "plugin:other".into()]);
        assert!(show(&args, &extensions, &read, &ambiguous, &[], &host).is_err());
        assert!(show(&args, &extensions, &HashSet::new(), &read, &[], &host).is_err());
        show(&args, &extensions, &read, &read, &[], &host).unwrap();
        assert!(matches!(&host.0.lock().unwrap()[..], [Event::ChatCard {card: ChatCard::SkillProposals(batch), ..}] if batch.proposals[0].source_id.as_deref() == Some(id) && batch.proposals[0].target.is_none()));
    }

    #[test]
    fn validates_whole_batch_and_only_emits_new_reviewable_cards() {
        let host = Cards::default();
        let mut extensions = Extensions::default();
        let mut read = HashSet::new();
        let draft = json!({"name":"release-brief","description":"When preparing a release","instructions":"List the shipped changes."});
        let args = |items: Vec<serde_json::Value>| json!({"proposals":items}).to_string();
        for invalid in [vec![], vec![draft.clone(); 4], vec![draft.clone(); 2]] {
            assert!(show(&args(invalid), &extensions, &read, &HashSet::new(), &[], &host).is_err());
        }
        let mut update = draft.clone();
        update["target"] = json!("personal:release-brief");
        extensions
            .personal_skill_revisions
            .insert("personal:release-brief".into(), "revision".into());
        assert!(show(&args(vec![update.clone()]), &extensions, &read, &HashSet::new(), &[], &host).is_err());
        assert!(host.0.lock().unwrap().is_empty());
        read.insert("personal:release-brief".into());
        let args = args(vec![update]);
        let receipt = show(&args, &extensions, &read, &HashSet::new(), &[], &host).unwrap();
        let history = [Message::Tool {
            id: "proposal-1".into(),
            result: receipt,
        }];
        assert!(show(&args, &extensions, &read, &HashSet::new(), &history, &host).is_err());
        let cards = host.0.lock().unwrap();
        assert!(
            matches!(&cards[..], [Event::ChatCard {card:ChatCard::SkillProposals(batch), ..}] if batch.proposals[0].base_revision.as_deref() == Some("revision"))
        );
    }
}
