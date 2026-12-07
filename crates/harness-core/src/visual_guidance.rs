use crate::{chat_cards, diagram};

pub(crate) const CHOICE: &str = include_str!("../prompts/visual-choice.md");

pub(crate) struct Guide {
    pub name: &'static str,
    pub instructions: &'static str,
    pub supplement: Option<&'static str>,
}

pub(crate) fn guide(tool: &str, prompt: &str) -> Option<Guide> {
    let (name, instructions, supplement) = match tool {
        diagram::TOOL => {
            let base = include_str!("../prompts/diagram.md");
            if let Some(architecture) = diagram::architecture_guidance(prompt) {
                ("architecture", base, Some(architecture))
            } else if contains(
                prompt,
                &["circuit", "wiring", "провод", "подключен", "электр", "цепь"],
            ) {
                (
                    "connections",
                    base,
                    Some(include_str!("../prompts/diagram-connections.md")),
                )
            } else {
                ("flow", base, None)
            }
        }
        chat_cards::DASHBOARD => (
            "dashboard",
            "Use show_dashboard for a native dashboard in chat. Supply one common dataset. Each row has labels in dimension order and values in metric order. The app recomputes all metrics and charts from matching rows. Use sum for additive values and average for equally weighted observations. Preserve chronological order and label sample data.",
            None,
        ),
        chat_cards::CHART => {
            let profile = if contains(
                prompt,
                &["scatter", "корреляц", "разброс", "две переменн", "точечн"],
            ) {
                (
                    "relationship",
                    include_str!("../prompts/visual-relationship.md"),
                )
            } else if contains(
                prompt,
                &[
                    "bar chart",
                    "столбчат",
                    "по категор",
                    "compare",
                    "сравни",
                    "по поставщик",
                ],
            ) {
                (
                    "comparison",
                    include_str!("../prompts/visual-comparison.md"),
                )
            } else {
                ("trend", include_str!("../prompts/visual-trend.md"))
            };
            (
                profile.0,
                include_str!("../prompts/visual-chart.md"),
                Some(profile.1),
            )
        }
        chat_cards::VISUAL
            if !contains(prompt, &["slider", "ползунк"])
                && contains(
                    prompt,
                    &[
                        "сравн",
                        "вариант",
                        "тариф",
                        "compare",
                        "alternative",
                        "plans",
                    ],
                ) =>
        {
            (
                "options",
                include_str!("../prompts/visual-options.md"),
                None,
            )
        }
        chat_cards::VISUAL => (
            "scenario",
            include_str!("../prompts/visual-scenario.md"),
            None,
        ),
        chat_cards::ITINERARY => (
            "itinerary",
            include_str!("../prompts/visual-itinerary.md"),
            None,
        ),
        _ => return None,
    };
    Some(Guide {
        name,
        instructions,
        supplement,
    })
}

pub(crate) fn explicit_tool(prompt: &str) -> Option<&'static str> {
    let lower = prompt.trim_start().to_lowercase();
    if contains(&lower, &["dashboard", "дашборд"])
        && contains(&lower, &["build", "create", "show", "draw", "make", "сделай", "собери", "построй", "покажи", "нарисуй"])
        && !contains(&lower, &["html", "artifact", "артефакт", "отдельн", "react", "код компонента", "в приложении", "in the app"])
    {
        return Some(chat_cards::DASHBOARD);
    }
    if contains(&lower, &["candlestick chart", "ohlc chart", "свечной график", "свечную диаграмму"]) {
        return Some(chat_cards::CHART);
    }
    if contains(
        &lower,
        &["круговая диаграмма", "круговую диаграмму", "pie chart"],
    ) {
        return None;
    }
    if diagram::requests_inline(prompt)
        && !contains(&lower, &["столбчат", "точечн", "scatter", "bar chart"])
    {
        return Some(diagram::TOOL);
    }
    if contains(
        &lower,
        &[
            "в pdf",
            "в docx",
            "в .xlsx",
            "в csv",
            "в html",
            ".svg",
            ".png",
            "в файл",
            "скачать",
            "export",
            "excel",
            "mermaid",
        ],
    ) {
        return None;
    }
    lower
        .split(['.', '!', '?', '\n'])
        .find_map(inline_directive)
}

fn inline_directive(text: &str) -> Option<&'static str> {
    let text = text
        .trim_start()
        .trim_start_matches("итак, ")
        .trim_start_matches("пожалуйста, ")
        .trim_start_matches("please ");
    if ![
        "построй ",
        "нарисуй ",
        "сделай ",
        "создай ",
        "покажи ",
        "визуализируй ",
        "составь ",
        "draw ",
        "plot ",
        "show ",
        "create ",
        "make ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return None;
    }
    if contains(
        text,
        &[
            "ползунк",
            "slider",
            "интерактивное сравнение",
            "interactive comparison",
        ],
    ) {
        Some(chat_cards::VISUAL)
    } else if contains(
        text,
        &[
            "график",
            "столбчат",
            "точечн",
            "scatter plot",
            "chart",
            "plot ",
        ],
    ) && !contains(text, &["график работ", "work schedule", "график смен"])
    {
        Some(chat_cards::CHART)
    } else if contains(
        text,
        &["маршрут по дням", "план по дням", "itinerary", "day-by-day"],
    ) {
        Some(chat_cards::ITINERARY)
    } else {
        None
    }
}

pub(crate) fn wants_chart_takeaway(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    contains(
        &lower,
        &[
            "самый большой скачок",
            "biggest jump",
            "largest increase",
            "steepest rise",
            "наибольший рост",
        ],
    ) && !contains(
        &lower,
        &[
            "вниз",
            "паден",
            "снижен",
            "процент",
            "percentage",
            "decrease",
        ],
    ) && (lower.contains('?') || contains(&lower, &["найди", "укажи", "определи", "identify"]))
}

pub(crate) fn card_only(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    contains(
        &lower,
        &[
            "достаточно карточки",
            "только карточку",
            "только карточка",
            "card only",
            "just the card",
        ],
    )
}

fn contains(text: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|keyword| text.contains(keyword))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_a_chart_request_after_context_and_preserves_a_file_request() {
        assert_eq!(
            explicit_tool("Данные за три дня. Построй линейный график по трём точкам."),
            Some(chat_cards::CHART)
        );
        assert_eq!(
            explicit_tool("Данные за три дня. Построй линейный график. Сохрани в PDF."),
            None
        );
        assert_eq!(
            explicit_tool("Это пример запроса: «построй график». Объясни его."),
            None
        );
        assert_eq!(explicit_tool("Готовим отчёт. Покажи график работ."), None);
    }
}
