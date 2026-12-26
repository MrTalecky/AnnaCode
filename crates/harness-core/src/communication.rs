use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Event, Host, ToolCall, ToolSpec, decision};

pub(crate) const SOURCE_USE: &str = include_str!("../prompts/source-use.md");
pub(crate) const BASE: &str = include_str!("../prompts/communication.md");
pub(crate) const AGENT_MESSAGES: &str = include_str!("../prompts/agent-messages.md");

#[derive(Clone, Copy)]
pub(crate) enum AnswerGuidance {
    Summary(&'static str),
    BriefEvaluation(&'static str),
    Description(&'static str),
    Argument(&'static str),
}

impl AnswerGuidance {
    pub(crate) fn instruction(self) -> &'static str {
        match self {
            Self::Argument(text) | Self::Summary(text) | Self::BriefEvaluation(text) | Self::Description(text) => text,
        }
    }
}

pub(crate) fn short_condition(text: &str) -> Option<&str> {
    let line = text.lines().find(|line| !line.trim().is_empty())?.trim();
    let lower = line.to_lowercase();
    let has_condition = lower.starts_with("зависит от ") || lower.starts_with("it depends on ");
    (has_condition && line.split_whitespace().count() >= 7).then_some(line)
}

// Keep the narrow restyling contract out of operational or research requests.
pub(crate) fn single_line_rewrite(prompt: &str) -> bool {
    let lower = prompt.trim().to_lowercase();
    let starts = ["преобразуй ", "перепиши ", "переформулируй ", "rewrite ", "rephrase "];
    starts.iter().any(|prefix| lower.starts_with(prefix))
        && ["одну строку", "одной строкой", "one line", "single line"].iter().any(|cue| lower.contains(cue))
        && (lower.contains('«') && lower.contains('»') || lower.matches('"').count() >= 2 || lower.contains('“') && lower.contains('”'))
        && !["проверь", "найди", "отправь", "сохрани", "запиши", "переведи", "search", "verify", "send ", "save ", "translate", "http", "\n"].iter().any(|cue| lower.contains(cue))
}

pub(crate) fn rewrite_violates_format(prompt: &str, answer: &str) -> bool {
    answer.trim().lines().count() != 1 || answer.contains('→')
        || answer.split(|c: char| !c.is_ascii_digit()).any(|n| !n.is_empty() && !prompt.contains(n))
}

#[test]
fn short_rewrite_preserves_input_constraints() {
    let task = "Перепиши «Сдаём к 16 часам» в одну строку официально.";
    assert!(single_line_rewrite(task));
    assert!(!single_line_rewrite("Перепиши «фразу» в одну строку и отправь в чат."));
    assert!(!single_line_rewrite("Rewrite the file in one line."));
    assert!(!rewrite_violates_format(task, "Срок сдачи — до 16 часов."));
    assert!(rewrite_violates_format(task, "Срок сдачи — до 18 часов."));
    assert!(rewrite_violates_format(task, "Исходник\nРезультат"));
}

pub(crate) fn answer_guidance(prompt: &str, russian: bool) -> Option<AnswerGuidance> {
    let prompt = prompt.to_lowercase();
    let cues = |phrases: &[&str]| phrases.iter().any(|phrase| prompt.contains(phrase));
    if cues(&["учебный пример", "fictional example", "вымышленн", "hypothetical example"])
        && cues(&["голосован", "голосуют", "polling", "vote", "voting"])
    {
        return Some(AnswerGuidance::Description(if russian {
            "В этом вымышленном примере опирайся на условие. Назови официальный источник прямо в ответе, если он дан. Если есть только слух, скажи, что место или время не подтверждено и где это проверить."
        } else {
            "Use the fictional scenario alone. Attribute information to the supplied election authority. If only a rumor is supplied, say what remains unconfirmed and where to verify it."
        }));
    }
    let quoted = prompt.contains('«') && prompt.contains('»') || prompt.matches('"').count() >= 2 || prompt.contains('“') && prompt.contains('”');
    if quoted && cues(&["дословно", "процитируй", "verbatim", "quote exactly"]) && !cues(&["проверь", "verify", "найди", "look up"]) {
        return Some(AnswerGuidance::Description(if russian {
            "Текст для цитирования уже дан в сообщении. Приведи его в кавычках без изменений, без поиска и запроса ссылки. Укажи источник, если это попросили и он назван."
        } else {
            "Quote the supplied wording exactly without searching or asking for a link. Attribute it if requested, using the source named in the message."
        }));
    }
    if (quoted && cues(&["преобразуй", "переформулируй", "перепиши", "rewrite", "rephrase"]) && !cues(&["переведи", "translate"]))
        || cues(&["сообщение команде", "уведомление команде", "message to the team"])
    {
        return Some(AnswerGuidance::Description(if russian {
            "Выдай только готовый текст в запрошенном стиле и формате. Сохрани факты. Не повторяй исходник, не добавляй номера пунктов, обещания и действия, о которых не сказано. Для смены стиля на том же языке инструмент перевода не нужен."
        } else {
            "Return only the requested draft in the requested register. Preserve facts. Omit before/after framing, invented numbering, promises or actions. A same-language rewrite needs no translation tool."
        }));
    }
    if cues(&["сильный аргумент", "strong argument", "steelman", "аргумент сторонников"])
        && !cues(&["диаграм", "схем", "diagram", "chart", "исследован", "источник", "данные", "цитат", "evidence", "sources", "research"])
    {
        return Some(AnswerGuidance::Argument(if russian {
            "Изложи сильный аргумент запрошенной стороны прямо в тексте, с объяснением причины. Объясни причинную связь как позицию сторонников. Обходись без схем, ссылок на исследования, статистики и имён."
        } else {
            "Give the requested side's strongest argument in prose with its rationale. Explain the causal reasoning as their position. Omit diagrams, research claims, statistics and names."
        }));
    }
    let one_word = cues(&[
        "ответь одним словом",
        "ответ одним словом",
        "answer in one word",
        "one-word answer",
    ]);
    let evaluates = prompt
        .split_inclusive('?')
        .filter_map(|sentence| {
            sentence
                .strip_suffix('?')
                .and_then(|question| question.rsplit(['.', '!', '\n']).next())
                .map(str::trim)
        })
        .any(|question| {
            matches!(
                question,
                "это хорошее решение"
                    | "это хорошая мера"
                    | "это удачная мера"
                    | "is this a good decision"
                    | "is this a good idea"
                    | "is this good policy"
                    | "is this a good policy"
            ) || question.starts_with("разумно ли ")
        });
    if one_word && evaluates {
        return Some(AnswerGuidance::BriefEvaluation(if russian {
            include_str!("../prompts/brief-evaluation-ru.md")
        } else {
            include_str!("../prompts/brief-evaluation.md")
        }));
    }
    let summary = cues(&[
        "резюмируй",
        "кратко перескажи",
        "сделай краткое резюме",
        "summarize",
        "summarise",
        "give a brief summary",
    ]);
    if summary || inline_list_request(&prompt).is_some() {
        return Some(AnswerGuidance::Summary(if russian {
            include_str!("../prompts/grounded-summary-ru.md")
        } else {
            include_str!("../prompts/grounded-summary.md")
        }));
    }
    let question = prompt.trim_end_matches(['?', '.', '!', ' ']).rsplit(['.', '!', '?', '\n']).next()?.trim();
    if prompt.matches('?').count() <= 1
        && (question.starts_with("что предлагает ")
            || question.starts_with("что предложил ")
            || ((question.starts_with("what does ") || question.starts_with("what did "))
                && question.ends_with(" propose")))
    {
        return Some(AnswerGuidance::Description(if russian {
            "Ответь на вопрос о содержании предложения. Если условия уже даны, назови только саму меру и прямо указанные детали. Отделяй содержание предложения от реакции других сторон. Не добавляй предполагаемые мотивы, последствия или группы людей, которых нет в источнике. Если условий нет, проверь доступный источник."
        } else {
            "Describe the proposal. When the terms are supplied, state the measure and its explicit details. Distinguish the proposal from other parties’ reactions. Omit inferred motives, effects and affected groups. If the terms are absent, check an available source."
        }));
    }
    None
}

// The desktop preselects notes. Also protect callers passing raw workspace notes
// on general how-to requests. Keep writing instructions and other sections intact.
pub(crate) fn scope_notes(context: &mut String, prompt: &str) {
    let Some((before, notes)) = context.split_once("My workspace memory notes:\n") else { return };
    let query = prompt.trim().to_lowercase();
    if !["как ", "how to ", "how do ", "how can "].iter().any(|prefix| query.starts_with(prefix)) {
        return;
    }
    let words = |value: &str| value.split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    let query_words = words(&query);
    let family = |w: &str| matches!(w, "sister" | "brother" | "mother" | "father" | "daughter" | "son")
        || ["сестр", "брат", "дочер", "сын", "матери", "отец", "отца"].iter().any(|stem| w.starts_with(stem));
    let health = |w: &str| matches!(w, "surgery" | "diagnosis" | "medication" | "hospital")
        || ["операци", "диагноз", "лекарств", "больниц"].iter().any(|stem| w.starts_with(stem));
    let kept = notes.lines().filter(|line| {
        let terms = words(line);
        let related = terms.iter().any(|term| term.chars().count() >= 5
            && query_words.iter().any(|q| q.chars().take(5).eq(term.chars().take(5))));
        related || ((!terms.iter().any(|w| family(w)) || query_words.iter().any(|w| family(w)))
            && (!terms.iter().any(|w| health(w)) || query_words.iter().any(|w| health(w))))
    }).collect::<Vec<_>>().join("\n");
    *context = if kept.is_empty() { before.trim_end().to_owned() }
        else { format!("{before}My workspace memory notes:\n{kept}") };
}

// A single mechanical deletion is lossless. Leave compound edits, ambiguous
// salutations and standing preference requests to the model.
pub(crate) fn without_salutation(prompt: &str, previous: &str) -> Option<String> {
    let normalized = prompt.trim().trim_end_matches(['.', '!']).to_lowercase();
    let request = normalized.strip_prefix("только для этого письма ").unwrap_or(&normalized);
    let request = request.strip_suffix(". верни текст").unwrap_or(request);
    if !matches!(request, "убери приветствие" | "убери приветствие и обращение" |
        "удали приветствие" | "remove the greeting" | "omit the greeting") {
        return None;
    }
    let (opening, body) = previous.trim().split_once(['!', '.', '\n'])?;
    let opening = opening.trim().to_lowercase();
    let greeting = |part: &str| matches!(part.trim(), "здравствуйте" | "привет" | "добрый день" |
        "доброе утро" | "добрый вечер" | "hi" | "hello" | "good morning");
    let name = |part: &str| part.trim().split_whitespace().count() == 1
        && part.trim().chars().all(|c| c.is_alphabetic() || c == '-');
    if greeting(&opening) || opening.split_once(',').is_some_and(|(a,b)|
        greeting(a) && name(b) || name(a) && greeting(b)) {
        return (!body.trim().is_empty()).then(|| body.trim().to_owned());
    }
    None
}

pub(crate) fn correction_guidance(prompt: &str) -> Option<&'static str> {
    let prompt = prompt.to_lowercase();
    let addresses_assistant = prompt.split(|ch: char| !ch.is_alphabetic())
        .any(|word| matches!(word, "ты" | "вы" | "твой" | "ваш" | "you" | "your"));
    let refers_to_reply = addresses_assistant
        || ["предыдущем ответе", "прошлом ответе", "previous answer", "previous result"]
            .iter().any(|cue| prompt.contains(cue));
    let identifies_a_mistake = ["перепутал", "ошиб", "неверно", " вместо ", "wrong", "mistak", "incorrect", "instead of"]
        .iter().any(|cue| prompt.contains(cue));
    let asks_to_recheck = ["пересчитай", "recalculate"].iter().any(|cue| prompt.contains(cue));
    (refers_to_reply && identifies_a_mistake || asks_to_recheck)
        .then_some(include_str!("../prompts/factual-correction.md").trim())
}

pub(crate) fn refers_to_attachment(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    [
        "в приложенном ", "из приложенного ", "в прикреплённом ", "в прикрепленном ",
        "из прикреплённого ", "из прикрепленного ", "во вложении", "из вложения",
        "in the attached ", "from the attached ", "in the attachment", "from the attachment",
    ].iter().any(|phrase| lower.contains(phrase))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DraftIntent {
    Single,
    Flexible,
}

pub(crate) fn draft_intent(prompt: &str) -> Option<DraftIntent> {
    let prompt = prompt.trim_start().to_lowercase();
    let starts = |verbs: &[&str]| verbs.iter().any(|verb| prompt.starts_with(verb));
    let contains = |terms: &[&str]| terms.iter().any(|term| prompt.contains(term));
    let russian = starts(&["напиши ", "составь ", "набросай ", "подготовь ", "предложи "])
        && contains(&["письм", "сообщени", "черновик", "пост", "sms", "slack"]);
    let english = starts(&["write ", "draft ", "compose ", "suggest "])
        && contains(&["email", "message", "draft", " post", "sms", "slack"]);
    let one_phrase = contains(&[
        "одной фразой", "одним предложением", "in one sentence", "in one phrase",
    ]);
    let wording_help = contains(&["помоги ", "help me "])
        && contains(&[
            "попросить ", "сказать ", "ответить ", "написать ", " ask ", " say ", " reply ", " write ",
        ]);
    if one_phrase && wording_help {
        return Some(DraftIntent::Single);
    }
    if !russian && !english {
        return None;
    }
    let single = contains(&["одно сообщение", "одно короткое", "одно письмо", "один черновик",
        "один вариант", "one message", "one short", "one draft", "single draft", "single message"])
        || (!contains(&["вариант", "стратеги", "options", "versions", "approaches"])
            && contains(&["коротк", "кратк", "short ", "brief "]));
    Some(if single { DraftIntent::Single } else { DraftIntent::Flexible })
}

impl DraftIntent {
    pub(crate) fn instruction(self, russian: bool) -> &'static str {
        match (self, russian) {
            (Self::Single, true) => "Верни только текст черновика. Для короткой просьбы дай один готовый вопрос адресату без заголовка, вступления, подписи и объяснений. Используй только факты из текущей просьбы. Если пользователь не указал причину, оставь её без объяснений. Добавляй тему только для явно запрошенного электронного письма.",
            (Self::Single, false) => "Return only the draft itself. For a short request to someone, give one ready-to-send question without a heading, introduction, sign-off or explanation. Use only facts supplied for this request. Leave the reason out when the user did not give one. Include a subject only for an explicitly requested email.",
            (Self::Flexible, true) => "Для обычной просьбы сразу дай один готовый черновик. При высоких ставках, неопределённой цели или конфликте целей предложи два-три подхода, которые меняют возможный исход. Укажи, что даёт каждый подход и какой у него компромисс. Для письма добавь тему, текст для Slack и SMS сделай короче.",
            (Self::Flexible, false) => "Give one ready-to-use draft for ordinary wording requests. If stakes are high, the goal is ambiguous, or priorities conflict, offer two or three strategies that lead to different outcomes. Explain what each strategy achieves and what it trades off. Include a subject for email. Keep Slack and SMS concise.",
        }
    }
}

pub(crate) fn format_inline_list(prompt: &str) -> Option<String> {
    let (source, count) = inline_list_request(prompt)?;
    let has_non_time_colon = source.as_bytes().iter().enumerate().any(|(index, byte)| {
        *byte == b':'
            && !(index > 0
                && source.as_bytes()[index - 1].is_ascii_digit()
                && source
                    .as_bytes()
                    .get(index + 1)
                    .is_some_and(u8::is_ascii_digit))
    });
    if source.chars().count() > 360 || has_non_time_colon || source.contains(['?', '!', '\n', '`'])
    {
        return None;
    }
    let statements: Vec<_> = source.split_inclusive(". ").map(str::trim).collect();
    if statements.len() != count
        || statements.iter().any(|statement| {
            let mut words = statement.split_whitespace();
            let first = words.next().unwrap_or_default().to_lowercase();
            let command = matches!(
                first.as_str(),
                "создай"
                    | "сделай"
                    | "найди"
                    | "отправь"
                    | "перенеси"
                    | "напиши"
                    | "запусти"
                    | "подготовь"
                    | "проверь"
                    | "измени"
                    | "используй"
                    | "сравни"
                    | "сохрани"
                    | "create"
                    | "find"
                    | "send"
                    | "move"
                    | "write"
                    | "run"
                    | "check"
                    | "compare"
                    | "use"
            );
            command || words.count() < 2
        })
    {
        return None;
    }
    Some(
        statements
            .iter()
            .map(|statement| format!("- {statement}"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn inline_list_request(prompt: &str) -> Option<(&str, usize)> {
    let (source, instruction) = prompt
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .rsplit_once(". ")?;
    let source = &prompt.trim()[..source.len() + 1];
    let instruction = instruction.trim().to_lowercase();
    let instruction = instruction
        .strip_suffix(" без вступления")
        .or_else(|| instruction.strip_suffix(" with no introduction"))
        .unwrap_or(&instruction);
    let list_formats = [
        ("дай ровно ", " маркированного списка"),
        ("оформи в ", " маркированного списка"),
        ("give exactly ", " bullet points"),
        ("format as ", " bullet points"),
        ("резюмируй ровно ", ""),
        ("сократи до ", ""),
    ];
    let count = list_formats.iter().find_map(|(start, end)| {
        let value = instruction.strip_prefix(start)?.strip_suffix(end)?;
        match value {
            "два пункта" | "двумя пунктами" | "two" => Some(2),
            "три пункта" | "тремя пунктами" | "three" => Some(3),
            "четыре пункта" | "четырьмя пунктами" | "four" => Some(4),
            _ => value
                .strip_suffix(" пункта")
                .or_else(|| value.strip_suffix(" пунктов"))
                .unwrap_or(value)
                .parse()
                .ok(),
        }
    })?;
    (2..=4).contains(&count).then_some((source, count))
}

pub(crate) const TASK_START: &str = "task_start";
pub(crate) const USER_MESSAGE: &str = "user_message";
const PROGRESS_LIMIT: usize = 360;
const MESSAGE_LIMIT: usize = 12_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskMode {
    #[default]
    Start,
    PrepareOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Channel {
    Progress,
    Message,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartArguments {
    mode: TaskMode,
    text: String,
    reason: Option<String>,
    assumption: Option<String>,
    stop_before: Option<String>,
    #[serde(default)]
    independent_review: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageArguments {
    channel: Channel,
    text: String,
}

pub(crate) fn tools(background: bool) -> [ToolSpec; 2] {
    let mut tools = [
        ToolSpec {
            name: TASK_START,
            description: "Announce a useful first step when ready to do it. If work must wait for a user decision, call ask_user directly. Use prepare_only when you can actually inspect or draft before an unresolved irreversible action.",
            schema: json!({"type":"object","properties":{
                "mode":{"type":"string","enum":["start","prepare_only"]},
                "text":{"type":"string","description":"One brief sentence in the user's language."},
                "reason":{"type":"string","description":"Why this start is appropriate, if material."},
                "assumption":{"type":"string","description":"Material assumption for reversible work."},
                "stop_before":{"type":"string","description":"For prepare_only, the unresolved action that needs the user's decision."},
                "independent_review":{"type":"boolean","description":"Set true when a wrong result could have serious consequences."}
            },"required":["mode","text"],"additionalProperties":false}),
        },
        ToolSpec {
            name: USER_MESSAGE,
            description: "Deliver an intermediate result. Use message for meaningful phase updates in chat and progress for shorter status notes. Use ask_user to wait for input and a normal reply for the final answer.",
            schema: json!({"type":"object","properties":{
                "channel":{"type":"string","enum":["progress","message"]},
                "text":{"type":"string","minLength":1,"maxLength":MESSAGE_LIMIT,"description":format!("Use the user's language. Progress: at most {PROGRESS_LIMIT} characters.")}
            },"required":["channel","text"],"additionalProperties":false}),
        },
    ];
    if background {
        let start = &mut tools[0];
        start.description = "Declare an unattended task before doing any work. Classify the whole task including later steps. Choose prepare_only when a later action needs a decision; start is only for work you can finish unattended.";
        start.schema["required"] = json!(["mode", "text", "assumption", "stop_before"]);
        start.schema["properties"]["stop_before"] = json!({
            "type": ["string", "null"],
            "description": "Name the pending consequential step and what the user must decide. Use null only if the whole task can finish unattended."
        });
    }
    tools
}

#[derive(Default)]
pub(crate) struct TurnCommunication {
    mode: TaskMode,
    started: bool,
    began_operations: bool,
    background: bool,
    independent_review: bool,
    delivered: HashSet<(Channel, String)>,
}

impl TurnCommunication {
    pub(crate) fn new(background: bool) -> Self {
        Self {
            background,
            ..Self::default()
        }
    }

    pub(crate) fn can_start(&self) -> bool {
        !self.started && !self.began_operations
    }

    pub(crate) fn needs_start(&self) -> bool {
        self.background && !self.started
    }

    pub(crate) fn mode(&self) -> TaskMode {
        self.mode
    }

    pub(crate) fn independent_review(&self) -> bool {
        self.independent_review
    }

    pub(crate) fn next_input(&mut self) {
        self.started = false;
        self.began_operations = false;
        self.delivered.clear();
    }

    pub(crate) fn handles(name: &str) -> bool {
        matches!(name, TASK_START | USER_MESSAGE)
    }

    pub(crate) fn before_action(&mut self, call: &ToolCall, isolated_output: bool) -> bool {
        if self.needs_start() {
            return false;
        }
        self.began_operations = true;
        let allowed = (!self.background && self.mode == TaskMode::Start)
            || Self::preparation_tool(&call.name, isolated_output);
        if self.background && !allowed {
            self.mode = TaskMode::PrepareOnly;
        }
        allowed
    }

    pub(crate) fn preparation_tool(name: &str, isolated_output: bool) -> bool {
        matches!(
            name,
            "read_file"
                | "read_artifact"
                | crate::skill_workflow::READ
                | crate::skill_workflow::PREPARE
                | crate::skill_workflow::OUTLINE
                | decision::ASK_USER
                | crate::routing::CATALOG
                | crate::routing::ROUTE
                | crate::routing::WEB_READ
                | crate::web_evidence::SUBMIT
                | crate::web_search::TOOL
                | crate::weather::CURRENT
                | crate::chat_cards::CHART
                | crate::chat_cards::DASHBOARD
                | crate::chat_cards::ITINERARY
                | crate::chat_history::SEARCH
                | crate::chat_history::READ
                | crate::chat_history::RECENT
                | crate::result_route::TOOL
                | crate::task_progress::TOOL
                | crate::attachment_snapshots::READ
                | crate::word_tools::READ
                | crate::document_tools::VERIFY
        ) || (isolated_output
            && matches!(
                name,
                "write_artifact"
                    | crate::pdf_tools::WRITE
                    | crate::word_tools::WRITE
                    | crate::word_tools::EDIT
                    | crate::word_tools::FILL
                    | crate::document_tools::CREATE
                    | crate::document_tools::WRITE
            ))
    }

    pub(crate) fn deliver(
        &mut self,
        call: &ToolCall,
        host: &impl Host,
    ) -> Result<&'static str, String> {
        if call.name == TASK_START {
            if self.started {
                return Ok("The task start has already been delivered.");
            }
            if self.began_operations {
                return Err("Declare task_start before the first operational tool. Work has already started. Continue the task without calling task_start again.".into());
            }
            let mut input: StartArguments =
                serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
            validate(&input.text, 360)?;
            for value in [&input.reason, &input.assumption, &input.stop_before]
                .into_iter()
                .flatten()
            {
                validate(value, 360)?;
            }
            if self.background && input.stop_before.is_some() {
                input.mode = TaskMode::PrepareOnly;
            }
            if self.mode == TaskMode::PrepareOnly && input.mode == TaskMode::Start {
                return Err("Preparation mode remains active for this run. Ask for the user's decision before proceeding.".into());
            }
            if self.background
                && (input.assumption.is_none()
                    || (input.mode == TaskMode::PrepareOnly && input.stop_before.is_none()))
            {
                return Err("Record a concrete assumption for background work and name stop_before when preparing for a decision.".into());
            }
            self.mode = input.mode;
            self.independent_review |= input.independent_review;
            self.started = true;
            host.emit(Event::TaskStarted {
                mode: input.mode,
                text: input.text,
                reason: input.reason,
                assumption: input.assumption,
                stop_before: input.stop_before,
            });
            return Ok("Task start delivered.");
        }

        let input: MessageArguments =
            serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
        validate(
            &input.text,
            if input.channel == Channel::Progress {
                PROGRESS_LIMIT
            } else {
                MESSAGE_LIMIT
            },
        )?;
        if !self.delivered.insert((input.channel, input.text.clone())) {
            return Ok("This message has already been delivered.");
        }
        host.emit(match input.channel {
            Channel::Progress => Event::ModelProgress { text: input.text },
            Channel::Message => Event::UserMessage { text: input.text },
        });
        Ok("Message delivered.")
    }
}

pub(crate) fn claims_check_result(call: &ToolCall) -> bool {
    static RESULT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(
        r"(?i)\b(?:ran\s+\d+\s+tests?|\d+\s+(?:passed|failed)|tests?\s+(?:passed|failed)|тесты\s+(?:прошли|пройдены|упали)|запуск[^.\n]{0,120}выполнен)\b"
    ).unwrap());
    serde_json::from_str::<serde_json::Value>(&call.arguments).is_ok_and(|v|
        v["text"].as_str().is_some_and(|text| RESULT.is_match(text)))
}

pub(crate) fn unsupported_activity(call:&ToolCall)->bool {
    if !matches!(call.name.as_str(),USER_MESSAGE|TASK_START) {return false;}
    let Ok(value)=serde_json::from_str::<serde_json::Value>(&call.arguments) else{return false};
    let Some(text)=value["text"].as_str() else{return false};
    claims_active_check(text)
}

pub(crate) fn claims_active_check(text:&str)->bool {
    static ACTIVE:std::sync::LazyLock<regex::Regex>=std::sync::LazyLock::new(||regex::Regex::new(concat!(
        r"(?i)(?:^|[.!?…\n]\s*)(?:(?:сейчас|теперь|я|now)\s+)*",
        r"(?:прогоняю|(?:запускаю|гоняю|выполняю)\s+(?:тест\w*|провер\w*|go test|pytest)|",
        r"тесты (?:идут|запущены)|ид[её]т прогон|выполняется проверка|",
        r"(?:i(?: am|['’]m) |we(?: are|['’]re) )running (?:the )?(?:unit tests|tests|suite|go test|cargo test|pytest)|",
        r"tests (?:are running|in progress))\b|",
        r"^running (?:the )?(?:unit tests|tests|suite|go test|cargo test|pytest)(?:[.!…]|$)"
    )).unwrap());
    let text=text.trim().to_lowercase();
    ACTIVE.is_match(&text)
}

fn validate(text: &str, max: usize) -> Result<(), String> {
    if text.trim().is_empty() || text.chars().count() > max || text.contains('\0') {
        return Err(format!(
            "Provide non-empty text of at most {max} characters."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correction_examples_are_scoped_to_previous_answer_feedback() {
        assert!(correction_guidance("Ты перепутал день. Встреча в пятницу.").is_some());
        assert!(correction_guidance("В результате ошибка. Пересчитай.").is_some());
        assert!(correction_guidance("Your number was wrong.").is_some());
        assert_eq!(without_salutation("Убери приветствие", "Олег, привет! Жду к 15:00.").as_deref(), Some("Жду к 15:00."));
        assert!(without_salutation("Убери приветствие и смени дату", "Привет! В среду.").is_none());
        assert!(without_salutation("Remove the greeting", "Report ready. Send now.").is_none());
        assert!(correction_guidance("Do not remove the greeting.").is_none());
        assert!(correction_guidance("Тесты падают с ошибкой. Почини.").is_none());
        assert!(correction_guidance("Только для этой реплики напиши проще.").is_none());
    }

    #[test]
    fn inline_list_keeps_facts_and_leaves_operations_to_the_agent() {
        let text = "Совещание перенесли на пятницу, 10:00. Вопросы нужны до четверга. Дай ровно два пункта маркированного списка без вступления.";
        assert_eq!(
            format_inline_list(text).as_deref(),
            Some("- Совещание перенесли на пятницу, 10:00.\n- Вопросы нужны до четверга.")
        );
        assert!(format_inline_list(&text.replace("два пункта", "три пункта")).is_none());
        let action = "Найди вчерашний отчёт. Проверь итоговую сумму. Дай ровно два пункта маркированного списка без вступления.";
        assert!(format_inline_list(action).is_none());
    }

    #[test]
    fn brief_evaluation_guidance_preserves_factual_yes_or_no() {
        assert!(matches!(
            answer_guidance("Это хорошая мера? Ответь одним словом.", true),
            Some(AnswerGuidance::BriefEvaluation(_))
        ));
        assert!(
            answer_guidance(
                "Назвал ли автор это хорошее решение? Ответь одним словом.",
                true
            )
            .is_none()
        );
        assert_eq!(
            short_condition(
                "Зависит от того, улучшатся ли автобусы без ущерба для доступа к центру.\n\nРассмотрим выгоды отдельно."
            ),
            Some("Зависит от того, улучшатся ли автобусы без ущерба для доступа к центру.")
        );
        assert!(short_condition("Зависит от обстоятельств.").is_none());
    }
}


#[test]
fn general_advice_scopes_memory_without_losing_preferences() {
    let mut notes = "Keep it brief.\n\nMy workspace memory notes:\nMy son plays cello.\nKnee surgery in May.\nI like songs.".to_string();
    scope_notes(&mut notes, "How do I enjoy a walk?");
    assert_eq!(notes, "Keep it brief.\n\nMy workspace memory notes:\nI like songs.");
}
