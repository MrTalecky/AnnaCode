mod domain_cards;
pub(crate) use domain_cards::{PRODUCTS, RECIPE, SPORTS};

mod links;
pub(crate) use links::TOOL as LINKS;

mod dashboard;
pub(crate) use dashboard::TOOL as DASHBOARD;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Event, Host, ToolCall, ToolSpec, weather};

pub(crate) const CHART: &str = "show_chart";
use crate::diagram::{self, TOOL as DIAGRAM};
pub(crate) const VISUAL: &str = "show_visual";
pub(crate) const ITINERARY: &str = "show_itinerary";
const SERIES_LIMIT: usize = 6;
const POINT_LIMIT: usize = 60;
const DAY_LIMIT: usize = 7;
const STOP_LIMIT: usize = 12;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatCard {
    Chart(Chart),
    Dashboard(dashboard::Dashboard),
    LinkCollection(links::Collection),
    Products(domain_cards::Products),
    Sports(domain_cards::Sports),
    Recipe(domain_cards::Recipe),
    Diagram(diagram::Diagram),
    Instructions(Instructions),
    SkillProposals(crate::skill_proposals::SkillProposals),
    Quiz(crate::quiz::Quiz),
    Translation(crate::translation::Translation),
    Drafts(crate::message_drafts::Drafts),
    Interactive(InteractiveVisual),
    Images(crate::image_search::ImageGallery),
    Itinerary(Itinerary),
    Weather(weather::Report),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    title: String,
    style: Style,
    #[serde(skip_serializing_if = "Option::is_none")]
    x_axis: Option<Axis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y_axis: Option<Axis>,
    x_label: Option<String>,
    y_label: Option<String>,
    labels: Option<Vec<String>>,
    #[serde(default)]
    series: Vec<Series>,
    #[serde(skip_serializing_if = "Option::is_none")]
    candles: Option<Vec<Candle>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Axis {
    #[serde(default)]
    scale: AxisScale,
    min: Option<f64>,
    max: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum AxisScale {
    #[default]
    Linear,
    Log,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VisualCaption {
    #[serde(skip_serializing_if = "Option::is_none")]
    lead_in: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    takeaway: Option<String>,
    #[serde(default, skip_serializing)]
    complete: bool,
}

impl VisualCaption {
    pub(crate) fn takeaway(text: String) -> Self {
        Self { takeaway: Some(text), ..Self::default() }
    }

    fn valid(&self) -> bool {
        optional_line(&self.lead_in, 280) && optional_line(&self.takeaway, 360)
    }

    fn has_text(&self) -> bool {
        self.lead_in.is_some() || self.takeaway.is_some()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InteractiveVisual {
    title: String,
    control: VisualControl,
    control_label: String,
    states: Vec<VisualState>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum VisualControl {
    Choices,
    Slider,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct VisualState {
    label: String,
    summary: Option<String>,
    metrics: Vec<VisualMetric>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct VisualMetric {
    label: String,
    value: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Style {
    Line,
    Bar,
    Scatter,
    Candlestick,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Candle {
    label: String,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Series {
    name: String,
    values: Vec<f64>,
    x_values: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Itinerary {
    title: String,
    days: Vec<Day>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Day {
    label: String,
    stops: Vec<Stop>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    name: String,
    time: Option<String>,
    detail: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Instructions {
    title: String,
    steps: Vec<Instruction>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Instruction {
    action: String,
    detail: String,
}

pub(crate) fn tools() -> [ToolSpec; 12] {
    let caption = json!({"type":"object","properties":{
        "lead_in":{"type":"string","maxLength":280,"description":"Optional sentence shown directly before this visual. Explain what to look for when the title and context do not suffice."},
        "takeaway":{"type":"string","maxLength":360,"description":"Optional new insight or implication shown directly after the visual. Omit if it would repeat labels, steps or data."},
        "complete":{"type":"boolean","description":"True on the final visual only if it completes the entire request, including any needed takeaway. The turn can end immediately. False if work or an answer remains."}
    },"required":["complete"],"additionalProperties":false});
    let axis = json!({"type":"object","properties":{
        "scale":{"type":"string","enum":["linear","log"]},
        "min":{"type":"number"},"max":{"type":"number"}
    },"additionalProperties":false});
    let [products, sports, recipe] = domain_cards::specs();
    [
        products, sports, recipe,
        dashboard::spec(caption.clone()),
        links::spec(),
        ToolSpec {
            name: VISUAL,
            description: "Show an interactive comparison or explore a concept by changing a setting. Use choices for side-by-side options, slider for ordered, precomputed states. Calculate values faithfully and label assumptions. Interactive controls run locally. Use show_chart for a dataset or show_diagram for a process or topology.",
            schema: json!({"type":"object","properties":{
                "title":{"type":"string","maxLength":120},
                "control":{"type":"string","enum":["choices","slider"]},
                "control_label":{"type":"string","maxLength":80},
                "states":{"type":"array","minItems":2,"maxItems":6,"items":{"type":"object","properties":{
                    "label":{"type":"string","maxLength":60},
                    "summary":{"type":"string","maxLength":180},
                    "metrics":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","properties":{
                        "label":{"type":"string","maxLength":60},
                        "value":{"type":"string","maxLength":60}
                    },"required":["label","value"],"additionalProperties":false}}
                },"required":["label","metrics"],"additionalProperties":false}},
                "caption":caption.clone()
            },"required":["title","control","control_label","states","caption"],"additionalProperties":false}),
        },
        ToolSpec {
            name: DIAGRAM,
            description: "Draw a spatial diagram in chat. Use nodes and labeled connections for a process, architecture or physical topology. Add parent IDs for groups and put explanations in node detail.",
            schema: diagram::schema(caption.clone()),
        },
        ToolSpec {
            name: CHART,
            description: "Draw a line, bar, scatter or candlestick chart in chat. For candlestick provide ordered candles with label, open, high, low and close, and omit series and labels. Put numbers in each series's values. For line and bar, provide category labels or use 1, 2, 3 automatically. Only scatter needs numeric x_values. Use sample values only when requested.",
            schema: json!({"type":"object","properties":{
                "title":{"type":"string","maxLength":120},
                "caption":caption,
                "style":{"type":"string","enum":["line","bar","scatter","candlestick"]},
                "x_label":{"type":"string","maxLength":60},"y_label":{"type":"string","maxLength":60},
                "x_axis":axis.clone(),"y_axis":axis,
                "labels":{"type":"array","minItems":2,"maxItems":POINT_LIMIT,"items":{"type":"string","maxLength":60}},
                "candles":{"type":"array","minItems":2,"maxItems":POINT_LIMIT,"items":{"type":"object","properties":{
                    "label":{"type":"string","maxLength":60},"open":{"type":"number"},"high":{"type":"number"},"low":{"type":"number"},"close":{"type":"number"}
                },"required":["label","open","high","low","close"],"additionalProperties":false}},
                "series":{"type":"array","minItems":1,"maxItems":SERIES_LIMIT,"items":{"type":"object","properties":{
                    "name":{"type":"string","maxLength":60},
                    "values":{"type":"array","minItems":2,"maxItems":POINT_LIMIT,"items":{"type":"number"}},
                    "x_values":{"type":"array","minItems":2,"maxItems":POINT_LIMIT,"items":{"type":"number"},"description":"Scatter only. One x coordinate for each value."}
                },"required":["name","values"],"additionalProperties":false}}
            },"required":["title","style","caption"],"oneOf":[{"properties":{"style":{"const":"candlestick"}},"required":["candles"]},{"properties":{"style":{"enum":["line","bar","scatter"]}},"required":["series"]}],"additionalProperties":false}),
        },
        crate::quiz::spec(),
        crate::translation::spec(),
        ToolSpec {
            name: "show_instructions",
            description: "Show 3–8 genuine ordered actions. Start each heading with a verb and explain exactly how to perform it. For one or two actions use plain text. Never pad the list or repeat the rendered steps.",
            schema: json!({"type":"object","properties":{"title":{"type":"string","maxLength":120},"steps":{"type":"array","minItems":3,"maxItems":8,"items":{"type":"object","properties":{"action":{"type":"string","maxLength":120},"detail":{"type":"string","maxLength":600}},"required":["action","detail"],"additionalProperties":false}},"complete":{"type":"boolean"}},"required":["title","steps","complete"],"additionalProperties":false}),
        },
        ToolSpec {
            name: ITINERARY,
            description: "Show an ordered itinerary or proposed schedule by day. Use short day labels and actual or proposed times where relevant. It displays the plan in chat and does not book, add calendar events or schedule tasks. Skip repeated listing after showing it.",
            schema: json!({"type":"object","properties":{
                "title":{"type":"string","maxLength":120},
                "days":{"type":"array","minItems":1,"maxItems":DAY_LIMIT,"items":{"type":"object","properties":{
                    "label":{"type":"string","maxLength":20},
                    "stops":{"type":"array","minItems":1,"maxItems":STOP_LIMIT,"items":{"type":"object","properties":{
                        "name":{"type":"string","maxLength":120},"time":{"type":"string","maxLength":40},"detail":{"type":"string","maxLength":280}
                    },"required":["name"],"additionalProperties":false}}
                },"required":["label","stops"],"additionalProperties":false}}
            },"required":["title","days"],"additionalProperties":false}),
        },
    ]
}

pub(crate) fn handles(name: &str) -> bool {
    is_visual(name) || matches!(name, ITINERARY | LINKS | PRODUCTS | SPORTS | RECIPE | "show_instructions" | crate::translation::TOOL | crate::quiz::TOOL)
}

pub(crate) fn is_visual(name: &str) -> bool {
    matches!(name, CHART | DIAGRAM | VISUAL | DASHBOARD)
}

pub(crate) struct CaptionPolicy {
    pub expect_takeaway: bool,
    pub card_only: bool,
    pub russian: bool,
}

pub(crate) async fn show(call: &ToolCall, host: &impl Host, policy: CaptionPolicy, prompt: &str, evidence: &crate::web_evidence::WebEvidence, cancel: &tokio_util::sync::CancellationToken) -> Result<(String, bool), String> {
    let (card, mut caption) = match call.name.as_str() {
        name @ (CHART | DIAGRAM | VISUAL | DASHBOARD) => {
            let mut fields: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&call.arguments)
                    .map_err(|_| "Supply a visual as a JSON object.")?;
            let mut caption: VisualCaption = fields
                .remove("caption")
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| "Supply a caption with optional lead_in and takeaway text, and a complete boolean.")?
                .unwrap_or_default();
            caption.lead_in = caption.lead_in.filter(|text| !text.trim().is_empty());
            caption.takeaway = caption.takeaway.filter(|text| !text.trim().is_empty());
            if !caption.valid() {
                return Err("Use a single short sentence for each visual caption field.".into());
            }
            let arguments = serde_json::Value::Object(fields);
            let card = match name {
                DASHBOARD => ChatCard::Dashboard(dashboard::parse(arguments)?),
                CHART => ChatCard::Chart(chart(arguments)?),
                DIAGRAM => ChatCard::Diagram(diagram::parse(arguments)?),
                _ => ChatCard::Interactive(interactive(arguments)?),
            };
            (card, caption)
        }
        PRODUCTS | SPORTS | RECIPE => {
            let value = serde_json::from_str(&call.arguments).map_err(|_| "Supply the card as a JSON object.")?;
            let (card, complete) = domain_cards::parse(&call.name, value, evidence, cancel).await?;
            (card, VisualCaption { complete, ..Default::default() })
        }
        LINKS => {
            let value = serde_json::from_str(&call.arguments).map_err(|_| "Supply a link collection as a JSON object.")?;
            let (card, complete) = links::parse(value, evidence)?;
            (ChatCard::LinkCollection(card), VisualCaption { complete, ..Default::default() })
        }
        crate::quiz::TOOL => {
            let quiz = crate::quiz::parse(&call.arguments)?;
            let complete = quiz.complete;
            host.emit(Event::ChatCard { card: ChatCard::Quiz(quiz), caption: None });
            return Ok(("Practice card delivered. Continue only for other requested work.".into(), complete));
        }
        crate::translation::TOOL => {
            let card = crate::translation::parse(&call.arguments, prompt)?;
            let complete = card.complete;
            host.emit(Event::ChatCard { card: ChatCard::Translation(card), caption: None });
            return Ok(("The original, translation and any usage note are visible. Continue only with other requested work.".into(), complete));
        }
        "show_instructions" => {
            let mut fields: serde_json::Value = serde_json::from_str(&call.arguments).map_err(|_| "Expected instruction fields.")?;
            let complete = fields.as_object_mut().and_then(|v| v.remove("complete")).and_then(|v| v.as_bool()).ok_or("Set complete.")?;
            let card: Instructions = serde_json::from_value(fields).map_err(|_| "Supply a title and ordered steps.")?;
            if !(3..=8).contains(&card.steps.len()) || !line(&card.title, 120)
                || card.steps.iter().any(|s| !line(&s.action, 120) || !line(&s.detail, 600)) {
                return Err("Supply 3–8 ordered actions with concise titles and details.".into());
            }
            (ChatCard::Instructions(card), VisualCaption { complete, ..Default::default() })
        }
        ITINERARY => (
            ChatCard::Itinerary(itinerary(&call.arguments)?),
            VisualCaption::default(),
        ),
        _ => return Err("Unknown chat card.".into()),
    };
    if policy.card_only {
        caption.lead_in = None;
        if !policy.expect_takeaway {
            caption.takeaway = None;
        }
    }
    if policy.expect_takeaway
        && let ChatCard::Chart(chart) = &card
        && let Some(takeaway) = largest_rise(chart, policy.russian)
    {
        caption.takeaway = Some(takeaway);
    }
    let answer_remaining = policy.expect_takeaway && caption.takeaway.is_none();
    let complete = (caption.complete || policy.card_only) && !answer_remaining;
    host.emit(Event::ChatCard {
        card,
        caption: caption.has_text().then_some(caption),
    });
    let result = if answer_remaining {
        "The chart is visible. Answer the user's question about the change using the actual values. Give the relevant interval and magnitude in a short sentence."
    } else {
        "The card and its caption are visible. Continue only with unfinished work or new information that answers the request."
    };
    Ok((result.into(), complete))
}

fn interactive(arguments: serde_json::Value) -> Result<InteractiveVisual, String> {
    let visual: InteractiveVisual = serde_json::from_value(arguments)
        .map_err(|_| "Supply title, control, control_label and two to six states with metrics.")?;
    if !line(&visual.title, 120)
        || !line(&visual.control_label, 80)
        || !(2..=6).contains(&visual.states.len())
        || visual.states.iter().any(|state| {
            !line(&state.label, 60)
                || !optional_line(&state.summary, 180)
                || !(1..=4).contains(&state.metrics.len())
                || state
                    .metrics
                    .iter()
                    .any(|metric| !line(&metric.label, 60) || !line(&metric.value, 60))
        })
    {
        return Err("Use two to six short labeled states with one to four metrics each.".into());
    }
    Ok(visual)
}

fn chart(arguments: serde_json::Value) -> Result<Chart, String> {
    let mut chart: Chart = serde_json::from_value(arguments)
        .map_err(|_| "Supply title, style, and one or more named data series.")?;
    let valid_axis = |axis: &Axis, mut points: &mut dyn Iterator<Item = f64>| {
        let log = matches!(axis.scale, AxisScale::Log);
        let bounds = |value: f64| number(value) && (!log || value > 0.0);
        axis.min.is_none_or(bounds) && axis.max.is_none_or(bounds)
            && !matches!((axis.min, axis.max), (Some(min), Some(max)) if min >= max)
            && (!log || Iterator::all(&mut points, |value| value > 0.0))
    };
    if chart.x_axis.as_ref().is_some_and(|axis| !matches!(chart.style, Style::Scatter)
        || !valid_axis(axis, &mut chart.series.iter().flat_map(|series| series.x_values.iter().flatten().copied())))
        || chart.y_axis.as_ref().is_some_and(|axis| {
            (matches!(chart.style, Style::Bar) && matches!(axis.scale, AxisScale::Log))
                || !valid_axis(axis, &mut chart.series.iter().flat_map(|series| series.values.iter().copied())
                    .chain(chart.candles.iter().flatten().flat_map(|candle| [candle.low, candle.high])))
        })
    {
        return Err("Manual X axes require scatter data. Axis minimum must be below maximum. Log axes require positive values and are unavailable on bar charts.".into());
    }
    if matches!(chart.style, Style::Candlestick) {
        let valid = chart.series.is_empty() && chart.labels.is_none()
            && chart.candles.as_ref().is_some_and(|candles| {
                (2..=POINT_LIMIT).contains(&candles.len()) && candles.iter().all(|candle| {
                    line(&candle.label, 60)
                        && [candle.open, candle.high, candle.low, candle.close].into_iter().all(number)
                        && candle.low <= candle.open.min(candle.close)
                        && candle.high >= candle.open.max(candle.close)
                })
            });
        if valid && line(&chart.title, 120) && optional_line(&chart.x_label, 60) && optional_line(&chart.y_label, 60) {
            return Ok(chart);
        }
        return Err("Supply ordered OHLC candles with low ≤ open and close ≤ high. Omit series and category labels.".into());
    }
    if !line(&chart.title, 120)
        || !optional_line(&chart.x_label, 60)
        || !optional_line(&chart.y_label, 60)
        || chart.candles.is_some()
        || !(1..=SERIES_LIMIT).contains(&chart.series.len())
        || chart.series.iter().any(|series| {
            !line(&series.name, 60)
                || !(2..=POINT_LIMIT).contains(&series.values.len())
                || !series.values.iter().copied().all(number)
        })
    {
        return Err("Supply a short title and one to six series, each with a name and two to sixty numeric values.".into());
    }
    let valid = match chart.style {
        Style::Line | Style::Bar => {
            let count = chart.series[0].values.len();
            let labels = chart
                .labels
                .get_or_insert_with(|| (1..=count).map(|index| index.to_string()).collect());
            labels.len() == count
                && labels.iter().all(|label| line(label, 60))
                && chart
                    .series
                    .iter()
                    .all(|series| series.x_values.is_none() && series.values.len() == count)
        }
        Style::Candlestick => unreachable!("validated separately"),
        Style::Scatter => {
            chart.labels.is_none()
                && chart.series.iter().all(|series| {
                    series.x_values.as_ref().is_some_and(|xs| {
                        xs.len() == series.values.len() && xs.iter().copied().all(number)
                    })
                })
        }
    };
    if !valid {
        return Err("Line and bar need one value per label for every series. Scatter needs one x_values entry for each value and no category labels.".into());
    }
    Ok(chart)
}

fn largest_rise(chart: &Chart, russian: bool) -> Option<String> {
    let labels = chart.labels.as_ref()?;
    let [series] = chart.series.as_slice() else { return None };
    if !matches!(chart.style, Style::Line)
        || series.values.iter().any(|value| value.fract() != 0.0 || value.abs() > 1e12)
    {
        return None;
    }
    let changes = series.values.windows(2).map(|pair| pair[1] - pair[0]);
    let (index, rise) = changes.clone().enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
    if rise <= 0.0 || changes.filter(|change| *change == rise).count() > 1 {
        return None;
    }
    let (left, right) = (&labels[index], &labels[index + 1]);
    Some(if russian {
        format!("Самый большой рост между отметками «{left}» и «{right}» (+{rise}).")
    } else {
        format!("The largest increase is between {left} and {right} (+{rise}).")
    })
}

fn itinerary(arguments: &str) -> Result<Itinerary, String> {
    let itinerary: Itinerary = serde_json::from_str(arguments)
        .map_err(|_| "Supply a title and one or more days with named stops.")?;
    if !line(&itinerary.title, 120)
        || !(1..=DAY_LIMIT).contains(&itinerary.days.len())
        || itinerary.days.iter().any(|day| {
            !line(&day.label, 20)
                || !(1..=STOP_LIMIT).contains(&day.stops.len())
                || day.stops.iter().any(|stop| {
                    !line(&stop.name, 120)
                        || !optional_line(&stop.time, 40)
                        || !optional_line(&stop.detail, 280)
                })
        })
    {
        return Err(
            "Use one to seven days, each with a short label and one to twelve named stops.".into(),
        );
    }
    Ok(itinerary)
}

pub(crate) fn line(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

fn optional_line(text: &Option<String>, max: usize) -> bool {
    text.as_deref().is_none_or(|value| line(value, max))
}

fn number(value: f64) -> bool {
    value.is_finite() && value.abs() <= 1e100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candles_preserve_ohlc_and_reject_invalid_ranges() {
        let mut input = json!({"title":"OHLC","style":"candlestick","candles":[
            {"label":"Mon","open":100,"high":110,"low":95,"close":107},
            {"label":"Tue","open":107,"high":112,"low":98,"close":102}
        ]});
        let parsed = chart(input.clone()).unwrap();
        assert_eq!(parsed.candles.unwrap()[1].close, 102.0);
        input["candles"][1]["low"] = json!(104);
        assert!(chart(input).is_err());
    }

    #[test]
    fn trend_takeaway_uses_consecutive_values_from_the_visible_chart() {
        let chart = chart(json!({"title":"Requests","style":"line","labels":["1","2","3","4","5"],
            "series":[{"name":"Requests","values":[2,5,6,12,12]}]})).unwrap();
        assert_eq!(largest_rise(&chart, true).as_deref(),
            Some("Самый большой рост между отметками «3» и «4» (+6)."));
    }

    #[test]
    fn interactive_visual_accepts_bounded_labeled_states() {
        let mut visual = json!({"title":"Contribution","control":"slider","control_label":"Amount",
            "states":[{"label":"100 ₽","metrics":[{"label":"Year","value":"1,200 ₽"}]},
                      {"label":"200 ₽","summary":"Double the amount.","metrics":[{"label":"Year","value":"2,400 ₽"}]}]
        });
        assert!(interactive(visual.clone()).is_ok());
        visual["states"][1]["metrics"] = json!([]);
        assert!(interactive(visual).is_err());
    }

    #[test]
    fn chart_validates_alignment_and_distinguishes_numeric_points() {
        let line = json!({"title":"Price","style":"line","labels":["Day 1","Day 2","Day 3"],
            "series":[{"name":"Rubles","values":[2,6,10]}]});
        assert!(chart(line.clone()).is_ok());
        let mut mismatched = line;
        mismatched["labels"] = json!(["Day 1", "Day 2"]);
        assert!(chart(mismatched.clone()).is_err());
        let mut scatter = json!({"title":"Pairs","style":"scatter","series":[{"name":"Sample",
            "x_values":[5,12],"values":[1,-2]}]});
        assert!(chart(scatter.clone()).is_ok());
        scatter["series"][0]["x_values"] = json!([5]);
        assert!(chart(scatter.clone()).is_err());
        mismatched.as_object_mut().unwrap().remove("labels");
        assert_eq!(
            chart(mismatched.clone()).unwrap().labels.unwrap(),
            ["1", "2", "3"]
        );
    }
}
