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

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Reads {
    paths: Vec<String>,
    russian: bool,
    question: Option<String>,
    newest: bool,
    // An unanswered confirmation is not a read target.
    waiting: Option<String>,
    failures: std::collections::BTreeMap<String, String>,
    completed: std::collections::BTreeMap<String, [u64; 7]>,
}

// Never derive a required file read from a negative instruction. Allow only
// the common no-edit / no-execution suffixes before checking for negation.
pub(super) fn restricts_read(prompt: &str) -> bool {
    static REFUSAL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b(?:without|never|not|no|avoid|except|skip|don['’]t|cannot|can['’]t|не|нет|нельзя|без|кроме|исключая|избегай)\b").unwrap()
    });
    let text = prompt.trim().trim_end_matches('.').to_lowercase();
    let question = [
        "do not edit or run commands", "do not execute commands or change files",
        "do not edit", "no edits", "без изменений", "не меняй файлы", "не запускай команды",
    ].iter().find_map(|phrase| text.strip_suffix(phrase)).unwrap_or(&text);
    REFUSAL.is_match(question)
}

// A current, single-file question can supply a literal path to workspace dispatch.
// Multi-step work, other sources, and follow-up actions keep normal routing.
pub(super) fn simple_file_question(prompt: &str) -> Option<&str> {
    if prompt.len() > 560 || restricts_read(prompt) {
        return None;
    }
    static QUESTION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)^(?:read|прочитай|прочти) +(\S+?)(?: in (?:this|the) project| в проекте)?[.,:] +",
            r"(?:what (?:is|does|are)|which|how many|что|какое|какой|какая|сколько) +",
            r"[^?!.\n;:/]{1,240}\?",
            r"(?: +(?:return|give|answer|верни|ответь|покажи) +(?:only|just|только|кратко)[^.!?\n;:/]{0,80}\.?)?",
            r"(?: +(?:do not edit|no edits|без изменений|не меняй файлы)\.?)?$"
        )).unwrap()
    });
    // A one-file lookup may name the file after the requested field. Keep
    // compound, operational and ambiguous requests on the ordinary Code route.
    static FIELD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)^(?:what is (?:the (?:value of|field) )?[\p{L}_][\p{L}\d_-]*",
            r"|which [\p{L}_][\p{L}\d_-]* is",
            r"|(?:какое значение|какой параметр|какое поле) [\p{L}_][\p{L}\d_-]*)",
            r" +(?:in|from|в|из) +(?:(?:the )?file |файле |файла )?(\S+?)",
            r"(?: in (?:this|the) project| в проекте)?\?",
            r"(?: +(?:(?:return|give|answer) (?:only|just) (?:the )?value|(?:верни|ответь|покажи) только значение)\.?)?",
            r"(?: +(?:do not edit|no edits|без изменений|не меняй файлы)\.?)?$"
        )).unwrap()
    });
    let text = prompt.trim();
    let c = QUESTION.captures(text).or_else(|| FIELD.captures(text))?;
    let path = literal(c.get(1)?.as_str())?;
    let lower = prompt.to_lowercase();
    (![
        " and ",
        " then ",
        " и ",
        " затем ",
        "run ",
        "edit ",
        "search ",
        "mcp",
        "context7",
        "http",
        "time",
        "now",
        "today",
        "clock",
        "сейчас",
        "час",
        "врем",
        "сегодня",
        "запусти",
        "измени ",
        "ищи ",
        "интернет",
    ]
    .iter()
    .any(|s| lower.contains(s))).then_some(path)
}

// Never infer a different value, remove quotes inside the data or evaluate code.
pub(super) fn plain_literal(path: &str, task: &str, text: &str, answer: &str) -> Option<String> {
    static RAW: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\? +(?:(?:return|give) (?:only|just) (?:the )?value|(?:верни|покажи) только значение)\.?(?: +(?:do not edit|no edits|без изменений|не меняй файлы)\.?)?$").unwrap()
    });
    if !matches!(path.rsplit_once('.')?.1, "py" | "js" | "ts" | "toml")
        || text.contains(['\n','\r']) || !RAW.is_match(task.trim()) {return None;}
    let (lhs,rhs) = text.split_once('=')?;
    let name = lhs.trim().strip_prefix("const ").unwrap_or(lhs.trim());
    if name.is_empty() || !name.chars().all(|c|c.is_ascii_alphanumeric() || c=='_')
        || !task.split(|c:char|!c.is_alphanumeric() && c!='_').any(|w|w==name) {return None;}
    let literal = rhs.trim().trim_end_matches(';').trim_end();
    let quote = literal.chars().next()?;
    if !matches!(quote, '\''|'"') {return None;}
    let value = literal.strip_prefix(quote)?.strip_suffix(quote)?;
    if value.is_empty() || value.contains([quote,'\\','`']) || value.trim()!=value {return None;}
    let raw = answer.trim();
    let code = raw.strip_prefix('`').and_then(|s|s.strip_suffix('`'));
    (raw==literal || code==Some(literal) || code==Some(value)).then(||value.to_owned())
}

#[test]
fn explicit_plain_value_preserves_data_and_respects_output_scope() {
    assert_eq!(simple_file_question("Which marker is in lib/example.py?"),Some("lib/example.py"));
    assert_eq!(simple_file_question("Какое значение VERSION в файле build.toml?"),Some("build.toml"));
    assert_eq!(simple_file_question("What is DIFFERENT in a.txt and b.txt?"),None);
    assert_eq!(simple_file_question("What is VERSION in app.py? Then run tests."),None);
    let prompt="Read main.py. What is the value of NAME? Return just the value. Do not edit.";
    let plain = |text,answer| plain_literal("main.py",prompt,text,answer);
    assert_eq!(plain("NAME = 'Blue Sky'", "'Blue Sky'").as_deref(),Some("Blue Sky"));
    assert_eq!(plain("NAME = 'Blue'", "\x60Blue\x60").as_deref(),Some("Blue"));
    assert_eq!(plain("NAME = 'Blue'", "'Green'"),None);
    assert_eq!(plain("NAME = \"'Blue'\"", "'Blue'"),None);
    assert_eq!(plain("OTHER = 'Blue'", "'Blue'"),None);
    assert_eq!(plain("NAME = 'Blue'\nNEXT = 0", "'Blue'"),None);
    assert_eq!(plain_literal("main.py","Return the literal with quotes","NAME = 'Blue'","'Blue'"),None);
}

// Evidence requirement only. Never dispatch a call from saved prose.
// Only a standalone evidence-only correction can inherit a final report clause.
// A restriction on reading anywhere in the old task wins. This selects a
// schema for a model request, never dispatches a read from history.
pub(super) fn previous_report_source(prompt:&str)->Option<&str> {
    if prompt.len()>1600 || prompt.contains(['\n',';']) { return None }
    let (prior,last)=prompt.rsplit_once(". ")?;
    let restricted=prior.split(". ").flat_map(|sentence|sentence.split(',')).any(|part|{
        let clause=part.trim().to_lowercase();
        !matches!(clause.as_str(),"пока ничего не меняй"|"ничего не меняй"|"не меняй файлы"|"do not edit files"|"do not edit"|"no edits")
            && restricts_read(&clause)
    });
    if restricted
        || prior.split_whitespace().any(|w|literal(w.trim_matches([',','.','?'])).is_some()) {
        return None;
    }
    report_source(last)
}

pub(super) fn report_source(prompt: &str) -> Option<&str> {
    if restricts_read(prompt) {
        return None;
    }
    static REPORT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)^(?:report|summarize|extract|покажи|сообщи|укажи|выведи|составь отч[её]т) ",
            r"[^.!?;\n]{0,300}?(?:from|using|из|по) (?:the |файла |файлу )?(\S+?)",
            r"(?:[.!?]?(?:\s+(?:do not|no edits|без изменений|не запускай|не меняй)[^.!?;\n]*[.]?)?)$"
        )).unwrap()
    });
    static READ_REPORT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(?:read|прочти|прочитай) (\S+?) (?:and (?:report|summarize)|и (?:сообщи|укажи|покажи)) [^.!?;\n]+[.]?(?:\s+(?:do not|не запускай|не меняй)[^.!?;\n]*[.]?)?$").unwrap()
    });
    let task=prompt.trim();
    let source=REPORT.captures(task).or_else(|| READ_REPORT.captures(task))?;
    literal(source.get(1)?.as_str())
}

pub(super) fn literal(word: &str) -> Option<&str> {
    let quoted = word.strip_prefix('`').and_then(|p| p.strip_suffix('`'));
    let path = quoted.unwrap_or(word);
    (path.len() <= 256
        && path.split('/').all(|s| {
            !s.is_empty()
                && s.trim() == s
                && !s.starts_with('.')
                && s.chars().all(|c| {
                    c.is_alphanumeric() || "._-".contains(c) || quoted.is_some() && c == ' '
                })
        })
        && path
            .rsplit('/')
            .next()?
            .split_once('.')
            .is_some_and(|(_, ext)| !ext.is_empty()))
    .then_some(path)
}

// Match whole clauses. A match inside a longer instruction must never grant a read.
fn clause(text: &str) -> String {
    text.trim()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_lowercase()
}

impl Reads {
    // A single, explicitly scoped local question can reuse the read-list
    // guard. Never turn a path mentioned in an arbitrary task into a read.
    pub fn local_question(prompt: &str) -> Option<Self> {
        static QUESTION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i)^(только по локальному файлу|only (?:from|using) (?:the )?local file) (\S+?)[, ]+((?:выясни[, ]+|определи[, ]+)?что возвращает |what does |what is |how does )[^?;!\n]+[?.]?$").unwrap()
        });
        let parts = QUESTION.captures(prompt.trim())?;
        let path = literal(&parts[2])?;
        if prompt
            .split_whitespace()
            .filter(|w| literal(w.trim_end_matches([',', '?', '.'])).is_some())
            .count()
            != 1
        {
            return None;
        }
        Some(Self {
            paths: vec![path.to_string()],
            russian: parts[1].to_lowercase().starts_with("только"),
            ..Default::default()
        })
    }

    pub fn parse(prompt: &str) -> Option<Self> {
        let (verb, mut rest) = prompt.trim().split_once(char::is_whitespace)?;
        let russian = match verb.to_lowercase().as_str() {
            "read" => false,
            "прочитай" | "прочти" => true,
            _ => return None,
        };
        let mut plan = Self {
            russian,
            ..Default::default()
        };
        let mut choice = false;
        let mut invalid = false;
        loop {
            rest = rest.trim_start();
            let end = if let Some(inner) = rest.strip_prefix('`') {
                inner.find('`')? + 2
            } else {
                let n = rest
                    .find(|c: char| c.is_whitespace() || matches!(c, ',' | '!' | '?' | ';'))
                    .unwrap_or(rest.len());
                rest[..n].trim_end_matches('.').len()
            };
            let word = &rest[..end];
            if word.is_empty() || plan.paths.len() >= 8 {
                return None;
            }
            // Only handle a request for files, never a list of arbitrary nouns.
            if !word.contains('.') {
                return None;
            }
            let path = literal(word).unwrap_or_else(|| {
                invalid = true;
                word
            });
            if plan.paths.iter().any(|p| p == path) {
                return None;
            }
            plan.paths.push(path.to_owned());
            rest = &rest[end..];
            if rest.starts_with(['\n', '\r']) {
                break;
            }
            let comma = rest.starts_with(',');
            let after = rest.strip_prefix(',').unwrap_or(rest).trim_start();
            let (join, tail) = after.split_once(char::is_whitespace).unwrap_or((after, ""));
            match join.to_lowercase().as_str() {
                "or" | "или" if plan.paths.len() > 1 => return None,
                "or" | "или" => {
                    choice = true;
                    rest = tail;
                }
                "and" | "и"
                    if !choice
                        && tail
                            .split_whitespace()
                            .next()
                            .is_some_and(|s| s.starts_with('`') || s.contains('.')) =>
                {
                    rest = tail
                }
                _ if comma && !choice && (join.contains('.') || join.starts_with('`')) => {
                    rest = after
                }
                _ => break,
            }
        }
        if plan.paths.len() < 2 {
            return None;
        }
        let tail = clause(rest.trim_start_matches(['.', '!', '?', ',', ';']));
        if invalid {
            plan.paths.clear();
            plan.question = Some(
                if russian {
                    "Укажите пути к файлам внутри проекта. Какие файлы прочитать?"
                } else {
                    "Which files should I read? Please use paths inside this project."
                }
                .into(),
            );
        } else if choice {
            plan.question = Some(if russian {
                format!(
                    "Какой файл прочитать — {} или {}?",
                    plan.paths[0], plan.paths[1]
                )
            } else {
                format!(
                    "Which file should I read, {} or {}?",
                    plan.paths[0], plan.paths[1]
                )
            });
            // A modification date is not part of a read receipt. Resolve only
            // when the workspace can establish a unique newest file.
            if matches!(
                tail.as_str(),
                "use the newest" | "use the latest" | "самый новый" | "выбери самый новый"
            ) {
                plan.newest = true;
            }
        } else if !tail.is_empty() && !plan.restrict(&tail) {
            // Unrecognized qualifiers cannot grant access. Keep compound work
            // instructions on the ordinary agent path without argument repair.
            for part in tail.split(['.', '\n', '!', ';']).map(str::trim) {
                if matches!(
                    part,
                    "" | "with read_file"
                        | "через read_file"
                        | "show results"
                        | "show the results"
                        | "покажи результаты"
                        | "do not edit anything"
                        | "do not edit"
                        | "no edits"
                        | "no edits or commands"
                        | "ничего не меняй"
                        | "не редактируй"
                        | "покажи содержимое"
                        | "show contents"
                ) {
                    continue;
                }
                let verb = part.split_whitespace().next()?;
                if matches!(
                    verb,
                    "run"
                        | "edit"
                        | "write"
                        | "create"
                        | "then"
                        | "запусти"
                        | "измени"
                        | "создай"
                        | "затем"
                ) {
                    return None;
                }
                if matches!(verb, "report" | "list" | "покажи" | "назови")
                    && part.split_whitespace().all(|w| {
                        w.chars().all(char::is_alphabetic)
                            && !matches!(
                                w,
                                "not"
                                    | "only"
                                    | "except"
                                    | "skip"
                                    | "if"
                                    | "unless"
                                    | "before"
                                    | "without"
                                    | "не"
                                    | "только"
                                    | "кроме"
                                    | "если"
                                    | "без"
                            )
                    })
                {
                    continue;
                }
                plan.uncertain();
                break;
            }
        }
        Some(plan)
    }

    fn uncertain(&mut self) {
        self.waiting = None;
        self.question = Some(
            if self.russian {
                "Какие из перечисленных файлов сейчас можно прочитать?"
            } else {
                "Which of the listed files should I read now?"
            }
            .into(),
        );
    }

    fn restrict(&mut self, text: &str) -> bool {
        if self.paths.len() != 2 || self.paths[0].to_lowercase() == self.paths[1].to_lowercase() {
            return false;
        }
        let text = text
            .strip_prefix("actually ")
            .or_else(|| text.strip_prefix("на самом деле "))
            .unwrap_or(text);
        for (i, path) in self.paths.iter().enumerate() {
            let (ordinal, ru) = if i == 0 {
                ("first", "первый")
            } else {
                ("second", "второй")
            };
            let names = [
                path.to_lowercase(),
                format!("`{}`", path.to_lowercase()),
                format!("the {ordinal} one"),
                format!("the {ordinal} file"),
                format!("the {ordinal}"),
                ordinal.into(),
                ru.into(),
                format!("{ru} файл"),
            ];
            for name in names {
                if [
                    "do not open ",
                    "do not read ",
                    "don't open ",
                    "don't read ",
                    "skip ",
                    "не открывай ",
                    "не читай ",
                ]
                .iter()
                .any(|p| text.strip_prefix(p) == Some(&name))
                    || text == format!("{name} не открывай")
                    || text == format!("{name} не читай")
                {
                    self.paths.remove(i);
                } else if [
                    "read only ",
                    "only read ",
                    "only ",
                    "прочитай только ",
                    "нужен только ",
                    "только ",
                ]
                .iter()
                .any(|p| text.strip_prefix(p) == Some(&name))
                {
                    self.paths = vec![path.clone()];
                } else if [
                    "ask before opening ",
                    "ask before reading ",
                    "спроси перед чтением ",
                ]
                .iter()
                .any(|p| text.strip_prefix(p) == Some(&name))
                    || i == 1 && matches!(text, "if needed" | "если нужно" | "при необходимости")
                {
                    self.waiting = Some(self.paths.remove(i));
                } else {
                    continue;
                }
                self.question = None;
                return true;
            }
        }
        false
    }

    pub fn resolve(&mut self, w: &Workspace) {
        if self.newest {
            self.newest = false;
            if let [a, b] = self.paths.as_slice()
                && let (Some(x), Some(y)) = (w.modified(a), w.modified(b))
                && x != y
            {
                self.paths.remove(usize::from(x > y));
                self.question = None;
            }
        }
    }

    pub fn follow(mut self, prompt: &str) -> Option<Self> {
        let text = clause(prompt);
        if crate::code_journal::resume_request(prompt) {
            return Some(self);
        }
        if let Some(path) = self.waiting.as_ref().filter(|s| !s.is_empty()) {
            if matches!(
                text.as_str(),
                "yes" | "да" | "yes, read it" | "да, прочитай"
            ) || text == path.to_lowercase()
            {
                self.paths = vec![path.clone()];
                self.waiting = None;
                return Some(self);
            }
            if matches!(text.as_str(), "no" | "нет" | "skip" | "пропусти") {
                self.paths.clear();
                self.waiting = None;
                return Some(self);
            }
        }
        if self.question.is_some()
            && let Some(path) = self
                .paths
                .iter()
                .find(|p| p.as_str() == prompt.trim().trim_matches('`'))
        {
            self.paths = vec![path.clone()];
            self.question = None;
            return Some(self);
        }
        if self.question.is_some() && matches!(text.as_str(), "yes" | "да" | "ok" | "ок") {
            return Some(self);
        }
        if self.restrict(&text) {
            return Some(self);
        }
        if [
            "only ",
            "actually ",
            "не ",
            "только ",
            "do not ",
            "don't ",
            "skip ",
            "второй ",
            "первый ",
            "на самом деле ",
        ]
        .iter()
        .any(|s| text.starts_with(s))
        {
            self.uncertain();
            return Some(self);
        }
        None
    }

    pub fn question(&self) -> Option<String> {
        self.question.clone()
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
        self.failures.insert(path, cause.to_owned());
    }

    pub fn remember(&mut self, w: &Workspace, reads: &SourceReads) {
        for path in &self.paths {
            if let Some(version) = reads.completed_version(w, path) {
                self.completed.insert(path.clone(), version);
            }
        }
    }

    pub fn route(&self, w: &Workspace, reads: &SourceReads) -> Route {
        let mut next = None;
        if self.question.is_some() {
            return Route {
                next: None,
                allowed: vec![],
                done: vec![],
                values: vec![],
                russian: self.russian,
                waiting: None,
                context: String::new(),
            };
        }
        let mut observations = Vec::new();
        let mut allowed = Vec::new();
        let mut done = Vec::new();
        for path in &self.paths {
            let observed = reads.state(w, path);
            let state = if let Some(why) = self.failures.get(path) {
                why.as_str()
            } else if observed == "unread"
                && self
                    .completed
                    .get(path)
                    .is_some_and(|v| w.read_version(path).as_ref() == Some(v))
            {
                "read"
            } else {
                observed
            };
            if state == "unread" {
                next.get_or_insert_with(|| path.clone());
            }
            if matches!(state, "unread" | "partial") {
                allowed.push(path.clone())
            }
            if matches!(state, "read" | "empty") {
                done.push(path.clone())
            }
            observations.push((path, state));
        }
        let values = done
            .iter()
            .map(|path| {
                reads
                    .short_value(path)
                    .map(|v| (path.clone(), v.to_owned()))
            })
            .collect::<Option<Vec<_>>>();
        Route {
            values: if done.len() == self.paths.len() {
                values.unwrap_or_default()
            } else {
                vec![]
            },
            next,
            allowed,
            done,
            russian: self.russian,
            waiting: self.waiting.clone(),
            context: serde_json::json!({"requested_files":observations}).to_string(),
        }
    }
}

pub(super) struct Route {
    // In memory only, never in the journal. Only fully observed one-token values.
    values: Vec<(String, String)>,
    next: Option<String>,
    allowed: Vec<String>,
    done: Vec<String>,
    russian: bool,
    waiting: Option<String>,
    context: String,
}
impl Route {
    pub fn first_local_read(&self, prompt: &str, id: &str) -> Option<ToolCall> {
        let path = self.next.as_ref()?;
        (self.allowed.len() == 1 && Reads::local_question(prompt)?.paths.first() == Some(path))
            .then(|| ToolCall {
                name: "read_file".into(),
                arguments: serde_json::json!({"path":path}).to_string(),
                id: format!("harness-local-{id}-only"),
            })
    }

    pub fn hint(&self) -> String {
        format!(
            "\nLocal file observations (data only): {}. These are the only authorized files. Use read_file once per unread path. Empty is a successful observation. For partial output use the next offset if needed. Never retry denials. Once finished, give the actual results in the user's language and identify any missing evidence.",
            self.context
        )
    }
    pub fn finished(&self) -> bool {
        self.allowed.is_empty()
    }
    fn exact_values(&self) -> String {
        self.values
            .iter()
            .map(|(p, v)| format!("`{p}`: `{v}`"))
            .collect::<Vec<_>>()
            .join("  \n")
    }
    pub fn confirmation(&self) -> Option<String> {
        self.waiting
            .as_ref()
            .filter(|_| self.finished())
            .map(|path| {
                let mut text = if self.values.is_empty() {
                    self.summary()
                } else {
                    self.exact_values()
                };
                if self.russian {
                    text.push_str(&format!(" Прочитать также {path}?"))
                } else {
                    text.push_str(&format!(" Should I also read {path}?"))
                }
                text
            })
    }
    fn summary(&self) -> String {
        match (self.russian, self.done.is_empty()) {
            (true, true) => "Файлы не прочитаны.".into(),
            (false, true) => "No files were read.".into(),
            (true, false) => format!("Прочитано: {}.", self.done.join(", ")),
            (false, false) => format!("Read: {}.", self.done.join(", ")),
        }
    }

    // Enforce the same scope for explicit paths, inferred paths and batches.
    // Never replace an explicit operand with a different file.
    pub fn constrain(&self, reply: &mut Reply) -> bool {
        let mut seen = std::collections::HashSet::new();
        let original = reply.calls.len();
        let native = !reply.anthropic_blocks.is_empty();
        reply.calls.retain_mut(|call| {
            if call.name != "read_file" {
                return false;
            }
            let Ok(mut args) = serde_json::from_str::<serde_json::Value>(&call.arguments) else {
                return false;
            };
            if !native
                && original == 1
                && args == serde_json::json!({})
                && let Some(path) = &self.next
            {
                args["path"] = path.clone().into();
                call.arguments = args.to_string();
            }
            let Some(path) = args["path"].as_str() else {
                return false;
            };
            self.allowed.iter().any(|p| p == path) && seen.insert(path.to_owned())
        });
        if original != reply.calls.len() {
            // Never replay provider-signed blocks with a modified list of IDs.
            if native {
                reply.calls.clear()
            }
            reply.anthropic_blocks.clear();
            reply.text.clear();
        }
        if reply.calls.is_empty() {
            if self.next.is_some() {
                return false;
            }
            if original > 0 {
                reply.text = self.summary()
            }
            // Avoid silently changing identifiers when quoting short file contents.
            if self.waiting.is_none()
                && self.values.iter().any(|(_, v)| {
                    !reply
                        .text
                        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                        .any(|s| s == v)
                })
            {
                reply.text = self.exact_values();
                reply.anthropic_blocks.clear();
            }
        }
        true
    }
    pub fn incomplete(&self) -> String {
        let remaining = self.allowed.join(", ");
        if self.russian {
            format!("{} Не удалось прочитать: {remaining}.", self.summary())
        } else {
            format!("{} Could not read: {remaining}.", self.summary())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_local_question_is_anchored() {
        for p in [
            "Только по локальному файлу src/example.rs выясни, что возвращает функция test().",
            "Only from local file a.js, what does parse() return?",
        ] {
            assert!(Reads::local_question(p).is_some());
        }
        for p in [
            "Only from local file ../a.js, what is x?",
            "Read a.js then write b.js",
            "Only from local file a.js, what is in b.js?",
            "Только по локальному файлу a.rs или b.rs выясни, что возвращает x().",
        ] {
            assert!(Reads::local_question(p).is_none());
        }
    }

    #[test]
    fn only_explicit_operands_and_unblocked_steps() {
        for s in [
            "Read a.txt",
            "Read a.txt. Also b.txt",
            "Read a.txt or b.txt or c.txt",
            "Do not read a.txt and b.txt",
        ] {
            assert!(Reads::parse(s).is_none(), "{s}");
        }
        // Rejected operands get a local question, with no executable targets.
        for prompt in ["Read .env and b.txt", "Read a.txt and ../b.txt"] {
            let plan = Reads::parse(prompt).unwrap();
            assert!(plan.paths.is_empty());
            assert!(plan.question().is_some());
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
    fn preserve_short_values_on_misquote() {
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        let plan = Reads::parse("Read data.txt and other.txt. Only the first.").unwrap();
        let mut reads = SourceReads::default();
        std::fs::write(w.path().join("data.txt"), "Azalea-408").unwrap();
        let call = ToolCall {
            id: "x".into(),
            name: "read_file".into(),
            arguments: r#"{"path":"data.txt"}"#.into(),
        };
        crate::workspace::read_project_file(&w, &call, &Default::default(), &mut reads, false)
            .unwrap();
        let mut reply = Reply {
            text: "It says Azalea-4087".into(),
            ..Default::default()
        };
        assert!(plan.route(&w, &reads).constrain(&mut reply));
        assert_eq!(reply.text, "`data.txt`: `Azalea-408`");
        std::fs::write(w.path().join("data.txt"), "different").unwrap();
        assert!(!plan.route(&w, &reads).constrain(&mut reply));
    }

    #[test]
    fn qualifiers_are_never_unconditional_read_targets() {
        for text in [
            "Read a.txt and ../b.txt",
            "Read a.txt and b.txt. Ask me first.",
            "Прочитай a.txt и b.txt. Второй — только с разрешения.",
        ] {
            assert!(Reads::parse(text).unwrap().question().is_some(), "{text}");
        }
        let plan = Reads::parse("Read a.txt and b.txt if needed").unwrap();
        assert_eq!(plan.paths, ["a.txt"]);
        assert_eq!(plan.waiting.as_deref(), Some("b.txt"));
        assert!(plan.clone().follow("no").unwrap().paths.is_empty());
        assert_eq!(plan.follow("yes").unwrap().paths, ["b.txt"]);
        assert!(
            Reads::parse("Read a.txt or b.txt.")
                .unwrap()
                .follow("yes")
                .unwrap()
                .question()
                .is_some()
        );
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

#[test]
fn only_single_file_questions_can_narrow_schemas() {
    assert_eq!(simple_file_question("Прочитай src/main.rs. Что возвращает main?"),Some("src/main.rs"));
    assert_eq!(simple_file_question("Read index.py. Which constant holds the version?"),Some("index.py"));
    for task in [
        "Read ../main.rs. What is the value?",
        "Read a.py and b.py. Which is newer?",
        "Read a.py. What is the value? Then edit it.",
        "Read a.py. What does Context7 say?",
        "Read a.py. What is the time now?",
        "Read a.py. What is the value in b.py?",
        "Прочитай a.py. Что возвращает main? Запусти тест.",
    ] {
        assert!(simple_file_question(task).is_none(), "{task}");
    }
}
