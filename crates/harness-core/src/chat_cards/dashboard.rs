use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::line;
use crate::ToolSpec;

pub(crate) const TOOL: &str = "show_dashboard";
const ROW_LIMIT: usize = 120;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Dashboard {
    title: String,
    dimensions: Vec<String>,
    metrics: Vec<Metric>,
    rows: Vec<Row>,
    charts: Vec<Chart>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    labels: Vec<String>,
    values: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Metric {
    label: String,
    unit: Option<String>,
    aggregate: Aggregate,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Aggregate {
    Sum,
    Average,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Chart {
    title: String,
    dimension: usize,
    metric: usize,
    style: Style,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Style {
    Line,
    Bar,
}

pub(super) fn spec(caption: Value) -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Show one native dashboard with key metrics, charts and shared filters. Supply a common dataset. All values are recomputed from matching rows when filters change.",
        schema: json!({"type":"object","properties":{
            "title":{"type":"string","maxLength":120},
            "dimensions":{"type":"array","minItems":1,"maxItems":3,"items":{"type":"string","maxLength":60},"description":"Dimension names, e.g. Week and Region. Each becomes a common filter."},
            "metrics":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","properties":{
                "label":{"type":"string","maxLength":60},
                "unit":{"type":"string","maxLength":24},
                "aggregate":{"type":"string","enum":["sum","average"],"description":"Sum for additive values, arithmetic mean over input rows for equally weighted measurements."}
            },"required":["label","aggregate"],"additionalProperties":false}},
            "rows":{"type":"array","minItems":1,"maxItems":ROW_LIMIT,"items":{"type":"object","properties":{
                "labels":{"type":"array","minItems":1,"maxItems":3,"items":{"type":"string","maxLength":60},"description":"One category per dimension in declared order. First occurrence sets the order of chart categories."},
                "values":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"number"},"description":"One numeric value per metric in declared order."}
            },"required":["labels","values"],"additionalProperties":false}},
            "charts":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","properties":{
                "title":{"type":"string","maxLength":120},
                "dimension":{"type":"integer","minimum":0,"maximum":2,"description":"Zero-based grouping dimension index."},
                "metric":{"type":"integer","minimum":0,"maximum":3,"description":"Zero-based metric index."},
                "style":{"type":"string","enum":["line","bar"]}
            },"required":["title","dimension","metric","style"],"additionalProperties":false}},
            "caption":caption
        },"required":["title","dimensions","metrics","rows","charts","caption"],"additionalProperties":false}),
    }
}

pub(super) fn parse(value: Value) -> Result<Dashboard, String> {
    let card: Dashboard = serde_json::from_value(value)
        .map_err(|_| "Supply title, dimensions, metrics, rows and charts in the dashboard format.")?;
    if !line(&card.title, 120)
        || !(1..=3).contains(&card.dimensions.len())
        || card.dimensions.iter().any(|name| !line(name, 60))
        || card.dimensions.iter().collect::<HashSet<_>>().len() != card.dimensions.len()
        || !(1..=4).contains(&card.metrics.len())
        || card.metrics.iter().any(|metric| {
            !line(&metric.label, 60) || metric.unit.as_ref().is_some_and(|unit| !line(unit, 24))
        })
        || !(1..=ROW_LIMIT).contains(&card.rows.len())
        || card.rows.iter().any(|row| {
            row.labels.len() != card.dimensions.len()
                || row.values.len() != card.metrics.len()
                || row.labels.iter().any(|label| !line(label, 60))
                || row.values.iter().any(|value| !value.is_finite() || value.abs() > 1e100)
        })
        || !(1..=4).contains(&card.charts.len())
        || card.charts.iter().any(|chart| {
            !line(&chart.title, 120)
                || chart.dimension >= card.dimensions.len()
                || chart.metric >= card.metrics.len()
        })
    {
        return Err("Use 1–3 distinct dimensions, 1–4 metrics and charts, and 1–120 rows. Each row must match the declared columns, and chart indices must refer to existing columns.".into());
    }
    Ok(card)
}
