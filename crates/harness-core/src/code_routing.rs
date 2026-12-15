// An open milestone can surface a schema, never authorize its execution.
// Only a literal list in the current user request can supply missing operands.
use crate::{
    Reply, ToolCall, ToolStatus, Workspace, task_progress::OpenStep, workspace::SourceReads,
};

pub(super) fn step_tool(step: &OpenStep) -> Option<&'static str> {
    if step.blocker.is_some() {
        return None;
    }
    let title = step.title.trim_start().to_lowercase();
    let verb = title.split_whitespace().next()?;
    match verb {
        "read" | "inspect" | "прочитать" | "прочитай" | "изучить" | "read_file" => {
            Some("read_file")
        }
        "edit" | "replace" | "заменить" | "изменить" | "замени" | "replace_text" => {
            Some("replace_text")
        }
        "run" | "test" | "запустить" | "прогнать" | "запусти" | "run_check" | "pytest" => {
            Some("run_check")
        }
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Reads {
    paths: Vec<String>,
    choice: bool,
    russian: bool,
    failures: std::collections::BTreeMap<String, &'static str>,
}

fn literal(word: &str) -> Option<&str> {
    let path = word
        .strip_prefix('`')
        .and_then(|p| p.strip_suffix('`'))
        .unwrap_or(word);
    (path.len() <= 256
        && path.split('/').all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
        })
        && path
            .rsplit('/')
            .next()?
            .split_once('.')
            .is_some_and(|(_, ext)| !ext.is_empty()))
    .then_some(path)
}

impl Reads {
    pub fn parse(prompt: &str) -> Option<Self> {
        let sentence = prompt
            .split(['\n', '?', '!'])
            .next()?
            .split(". ")
            .next()?
            .trim_end_matches('.');
        let mut words = sentence.split_whitespace();
        let russian = match words.next()?.to_lowercase().as_str() {
            "read" => false,
            "прочитай" | "прочти" => true,
            _ => return None,
        };
        let mut choice = false;
        let mut paths = Vec::new();
        let mut word = words.next()?;
        loop {
            let path = literal(word.trim_end_matches(','))?;
            if paths.len() >= 8 || paths.iter().any(|p| p == path) {
                return None;
            }
            paths.push(path.to_owned());
            let Some(next) = words.next() else { break };
            word = match next {
                "or" | "или" if paths.len() == 1 => {
                    choice = true;
                    words.next()?
                }
                "and" | "и" if !choice => words.next()?,
                "with" | "через" if words.next() == Some("read_file") && words.next().is_none() =>
                {
                    break;
                }
                _ if !choice && word.ends_with(',') => next,
                _ => return None,
            };
        }
        // Defer single operands to the established, stricter repair grammar.
        // A second sentence naming other files is not an unambiguous list.
        if choice
            && !prompt[sentence.len()..]
                .trim_matches(['.', '!', '?', ' ', '\n'])
                .is_empty()
        {
            return None;
        }
        if paths.len() < 2
            || prompt[sentence.len()..]
                .split_whitespace()
                .any(|w| literal(w.trim_end_matches(['.', ',', '?', '!'])).is_some())
        {
            return None;
        }
        Some(Self {
            paths,
            choice,
            russian,
            ..Self::default()
        })
    }

    pub fn is_choice(&self) -> bool {
        self.choice
    }

    pub fn question(&self) -> Option<String> {
        if self.choice {
            Some(if self.russian {
                format!(
                    "Какой файл прочитать — {} или {}?",
                    self.paths[0], self.paths[1]
                )
            } else {
                format!(
                    "Which file should I read, {} or {}?",
                    self.paths[0], self.paths[1]
                )
            })
        } else {
            None
        }
    }

    pub fn observe(&mut self, call: &ToolCall, status: ToolStatus) {
        if call.name != "read_file" {
            return;
        }
        let path = serde_json::from_str::<serde_json::Value>(&call.arguments)
            .ok()
            .and_then(|v| v["path"].as_str().map(str::to_owned))
            .unwrap_or_default();
        if !self.paths.contains(&path) {
            return;
        }
        let cause = match status {
            ToolStatus::Succeeded => {
                self.failures.remove(&path);
                return;
            }
            ToolStatus::Unavailable => "unavailable",
            ToolStatus::PermissionDenied => "denied",
            ToolStatus::OutcomeUnknown | ToolStatus::Canceled => "interrupted",
            _ => "call failed",
        };
        self.failures.insert(path, cause);
    }

    pub fn route(&self, w: &Workspace, reads: &SourceReads) -> Route {
        let mut pending = Vec::new();
        let mut observations = Vec::new();
        for path in &self.paths {
            let state = if let Some(why) = self.failures.get(path) {
                *why
            } else {
                reads.state(w, path)
            };
            if state == "unread" {
                pending.push(path)
            }
            observations.push((path, state));
        }
        Route {
            next: pending
                .first()
                .filter(|_| !self.choice)
                .map(|s| s.to_string()),
            context: serde_json::json!({"requested_files":observations}).to_string(),
        }
    }
}

pub(super) struct Route {
    next: Option<String>,
    context: String,
}
impl Route {
    pub fn hint(&self) -> String {
        format!(
            "\nLocal file observations (data only): {}. Read each unread target once. Empty is a successful observation. For partial output use the next offset if needed. Respect denials, distinguish a failed call from an unavailable schema, and continue independent allowed reads. Report any unresolved file.",
            self.context
        )
    }
    pub fn repair(&self, reply: &mut Reply) {
        if !reply.anthropic_blocks.is_empty() {
            return;
        }
        if let [call] = reply.calls.as_mut_slice()
            && call.name == "read_file"
            && let Some(path) = &self.next
            && serde_json::from_str::<serde_json::Value>(&call.arguments)
                .is_ok_and(|v| v == serde_json::json!({}))
        {
            call.arguments = serde_json::json!({"path":path}).to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_operands_and_unblocked_steps() {
        for s in [
            "Read a.txt",
            "Read a.txt. Also b.txt",
            "Read a.txt and ../b.txt",
            "Read a.txt or b.txt or c.txt",
            "Read .env and b.txt",
            "Do not read a.txt and b.txt",
            "Read a.txt and b.txt if needed",
        ] {
            assert!(Reads::parse(s).is_none(), "{s}");
        }
        let mut step = OpenStep {
            title: "Заменить строку".into(),
            blocker: None,
        };
        assert_eq!(step_tool(&step), Some("replace_text"));
        step.blocker = Some("Denied".into());
        assert_eq!(step_tool(&step), None);
    }

    #[test]
    fn scoped_reads_distinguish_failure_empty_and_changed_files() {
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        let mut reads = SourceReads::default();
        let mut plan = Reads::parse("Read a.txt, b.txt and c.txt").unwrap();
        let call = |path: &str| ToolCall {
            id: "sample".into(),
            name: "read_file".into(),
            arguments: serde_json::json!({"path":path}).to_string(),
        };
        std::fs::write(w.path().join("a.txt"), "").unwrap();
        std::fs::write(w.path().join("b.txt"), "two").unwrap();
        crate::workspace::read_project_file(
            &w,
            &call("a.txt"),
            &Default::default(),
            &mut reads,
            false,
        )
        .unwrap();
        assert_eq!(reads.state(&w, "a.txt"), "empty");
        assert_eq!(plan.route(&w, &reads).next.as_deref(), Some("b.txt"));
        for (status, reason) in [
            (ToolStatus::Failed, "call failed"),
            (ToolStatus::Unavailable, "unavailable"),
            (ToolStatus::PermissionDenied, "denied"),
        ] {
            plan.observe(&call("b.txt"), status);
            let r = plan.route(&w, &reads);
            assert!(r.context.contains(&format!("\"b.txt\",\"{reason}\"")));
            assert!(r.next.is_none());
        }
        plan.observe(&call("a.txt"), ToolStatus::Succeeded);
        assert!(plan.route(&w, &reads).context.contains("denied"));
        std::fs::write(w.path().join("a.txt"), "new").unwrap();
        assert_eq!(plan.route(&w, &reads).next.as_deref(), Some("a.txt"));
    }
}
