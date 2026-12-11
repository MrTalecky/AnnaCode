use crate::{Message, visual_guidance};

const FRONTEND: &str = include_str!("../prompts/frontend-design/SKILL.md");
const FRONTEND_CONTRACT: &str = "\n\n<annacode_design_delivery>\n\
    Use the frontend design skill for this task. Choose the concept before coding: purpose, audience, intended impression, and one distinctive idea. Prepare compact color, type, and composition choices, check them against the brief, then implement. Reuse an existing project design system and approved dependencies. The brief, project constraints, and output selection take precedence over the skill's examples. Keep narrowly requested edits narrow. Respect the current tool and preview capabilities; if scripts or networking are unavailable, do not claim that they work. Verify the actual rendered result and requested interactions when tools allow it.\n\
    </annacode_design_delivery>";

const NATIVE_VISUAL: &str = "\n\n<annacode_visual_design>\n\
    Design the requested visual around its purpose and audience. Choose a clear hierarchy, legible labels, and one meaningful emphasis. Preserve the subject's structure and the source data, units, ordering, and uncertainty. Use accessible distinctions and purposeful motion only when supported by the format. Follow an existing palette and layout when specified. Use the existing tool for the requested visual and follow its schema and output format.\n\
    </annacode_visual_design>";

#[derive(Clone, Copy)]
pub(crate) enum Scope {
    Frontend,
    Visual,
}

impl Scope {
    pub(crate) fn append(self, system: &mut String, available_tokens: usize) {
        match self {
            Self::Frontend => {
                system.push_str(FRONTEND_CONTRACT);
                let full_cost = (FRONTEND.len() + FRONTEND_CONTRACT.len()).div_ceil(3) + 32;
                if available_tokens >= full_cost {
                    system.push_str("\n\n<frontend_design_skill>\n");
                    system.push_str(FRONTEND);
                    system.push_str("\n</frontend_design_skill>");
                } else {
                    system.push_str("\nChoose distinctive typography and a coherent semantic palette. Use layout, backgrounds, and motion to serve the subject rather than relying on decorative defaults. Use clear end-user copy, responsive layout, visible keyboard focus, readable contrast, and a usable reduced-motion experience.");
                }
            }
            Self::Visual => system.push_str(NATIVE_VISUAL),
        }
    }
}

pub(crate) fn scope(prompt: &str, history: &[Message], explicit_design: bool) -> Option<Scope> {
    let current = prompt.trim().to_lowercase();
    if preserves_design(&current) {
        return None;
    }
    if explicit_design {
        return Some(Scope::Frontend);
    }
    if !continuation(&current) {
        return classify(&current, prompt);
    }
    history
        .iter()
        .rev()
        .filter_map(|message| match message {
            Message::User(text) | Message::UserWithFiles { text, .. } => Some(text),
            _ => None,
        })
        .skip(1)
        .take(5)
        .map(|text| text.trim().to_lowercase())
        .find(|text| !continuation(text))
        .and_then(|text| classify(&text, &text))
}

fn classify(lower: &str, original: &str) -> Option<Scope> {
    if preserves_design(lower)
        || [
            "найди статьи",
            "найди источники",
            "поищи статьи",
            "найди документацию",
            "что написано на сайте",
            "find articles",
            "find sources",
            "find documentation",
            "search the web for",
            "what does the website say",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return None;
    }
    let action = mentions(
        lower,
        &[
            "build ",
            "create ",
            "make ",
            "generate ",
            "design ",
            "redesign ",
            "style ",
            "restyle ",
            "polish ",
            "refine ",
            "mock up ",
            "draft ",
            "implement ",
            "improve ",
            "audit ",
            "review ",
            "draw ",
            "plot ",
            "visualiz",
            "сдела",
            "созда",
            "собер",
            "нарису",
            "спроектиру",
            "разработа",
            "сверста",
            "новый ",
            "новая ",
            "оформи",
            "визуализ",
            "обнови",
            "улучши",
            "переработа",
            "оцени",
            "редизайн",
            "передел",
            "построй",
            "проверь дизайн",
            "поправь",
            "исправь вёрстку",
            "исправь верстку",
        ],
    );
    let web = mentions(
        lower,
        &[
            "website",
            "landing page",
            "landing for",
            "web page",
            "web app",
            "web frontend",
            "frontend",
            "front-end",
            "user interface",
            "ui design",
            "ui component",
            "design system",
            "сайт",
            "лендинг",
            "веб-страниц",
            "веб-приложен",
            "интерфейс",
            "фронтенд",
            "вёрстк",
            "верстк",
            "дизайн-систем",
            "ресайз",
            "типографик",
        ],
    );
    let ui_artifact = mentions(lower, &["react", "html", "css", "ui", "веб"])
        && mentions(
            lower,
            &[
                "макет",
                "прототип",
                "prototype",
                "dashboard",
                "дашборд",
                "component",
                "компонент",
            ],
        );
    let design_brief = [
        "website for ",
        "landing page for ",
        "design for a website",
        "site for ",
        "сайт для ",
        "лендинг для ",
        "дизайн сайта",
        "макет сайта",
        "прототип сайта",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix));
    let visual_review = mentions(
        lower,
        &[
            "design",
            "layout",
            "appearance",
            "accessibility",
            "дизайн",
            "оформлен",
            "макет",
            "вёрстк",
            "верстк",
            "адаптив",
        ],
    );
    let maintenance_or_review = mentions(
        lower,
        &[
            "backend",
            "api endpoint",
            "api для",
            "source code for performance",
            "npm install",
            "build error",
            "bug",
            "бэкенд",
            "баг",
            "ошибк",
            "проанализируй код",
            "review the code",
            "audit the code",
        ],
    );
    if design_brief || (web || ui_artifact) && action && (!maintenance_or_review || visual_review) {
        return Some(Scope::Frontend);
    }

    let visual = mentions(
        lower,
        &[
            "diagram",
            "chart",
            "dashboard",
            "infographic",
            "illustration",
            "visualization",
            "visualisation",
            "mockup",
            "prototype",
            "svg",
            "image",
            "animation",
            "screenshot",
            "схем",
            "диаграм",
            "график",
            "свечн",
            "дашборд",
            "инфограф",
            "иллюстрац",
            "визуал",
            "макет",
            "прототип",
            "изображени",
            "анимац",
            "скриншот",
        ],
    );
    (visual_guidance::explicit_tool(original).is_some() || visual && action)
        .then_some(Scope::Visual)
}

fn continuation(text: &str) -> bool {
    matches!(
        text.trim_end_matches(['.', '!', '?', ' ']),
        "да" | "давай"
            | "да, давай"
            | "давай дальше"
            | "продолжай"
            | "дальше"
            | "делай"
            | "решай сам"
            | "на твой вкус"
            | "yes"
            | "go ahead"
            | "continue"
            | "you decide"
            | "use your judgment"
    ) || [
        "сделай крупнее",
        "сделай светлее",
        "сделай темнее",
        "make it lighter",
        "make it darker",
        "make it larger",
        "поменяй цвет",
        "поменяй шрифт",
        "change the font",
        "change the colors",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
}

fn preserves_design(text: &str) -> bool {
    mentions(
        text,
        &[
            "без изменений дизайна",
            "без изменения дизайна",
            "не меняй дизайн",
            "не трогай дизайн",
            "оставь дизайн как есть",
            "сохрани оформление как есть",
            "без изменения оформления",
            "keep the design unchanged",
            "without changing the design",
            "do not change the design",
            "do not change the appearance",
            "no visual changes",
        ],
    )
}

fn mentions(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| text.contains(phrase))
}
