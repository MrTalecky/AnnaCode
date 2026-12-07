use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ToolSpec, web_evidence::WebEvidence};

use super::{ChatCard, line, optional_line};

pub(crate) const PRODUCTS: &str = "show_products";
pub(crate) const SPORTS: &str = "show_sports";
pub(crate) const RECIPE: &str = "show_recipe";

#[derive(Clone, Debug, Serialize)]
pub struct Products {
    title: String,
    view: ProductView,
    criteria: Vec<String>,
    items: Vec<Product>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ProductView {
    Comparison,
    Carousel,
}

#[derive(Clone, Debug, Serialize)]
struct Product {
    name: String,
    price: Option<String>,
    values: Vec<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail: Option<String>,
    url: String,
    source: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProductsInput {
    title: String,
    view: ProductView,
    criteria: Vec<String>,
    items: Vec<ProductInput>,
    complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProductInput {
    name: String,
    price: Option<String>,
    values: Vec<Option<String>>,
    source: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sports {
    title: String,
    as_of: String,
    results: Vec<Match>,
    standings: Vec<Standing>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    statistics: Vec<MatchStatistics>,
    url: String,
    source: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SportsInput {
    title: String,
    as_of: String,
    results: Vec<Match>,
    standings: Vec<Standing>,
    #[serde(default)]
    statistics: Vec<MatchStatisticsInput>,
    source: usize,
    complete: bool,
}

#[derive(Clone, Debug, Serialize)]
struct MatchStatistics {
    title: String,
    rows: Vec<MatchMetric>,
    url: String,
    source: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatchStatisticsInput {
    title: String,
    rows: Vec<MatchMetric>,
    source: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct MatchMetric {
    label: String,
    home: String,
    away: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Match {
    home: String,
    away: String,
    score: Option<String>,
    status: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Standing {
    position: u16,
    team: String,
    played: u16,
    points: i16,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    title: String,
    servings: u8,
    ingredients: Vec<Ingredient>,
    steps: Vec<String>,
    #[serde(skip_serializing)]
    complete: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ingredient {
    name: String,
    quantity: Option<f64>,
    unit: Option<String>,
    note: Option<String>,
}

pub(super) fn specs() -> [ToolSpec; 3] {
    let source = json!({"type":"integer","minimum":1,"description":"Number of the opened web_read source (W1 means 1)."});
    [
        ToolSpec {
            name: PRODUCTS,
            description: "Present sourced products as a comparison (2–3) or carousel (1–6). Open each product page first. Only include price and features observed on its source. Use null for unknown values. Use the same criteria order for every item.",
            schema: json!({"type":"object","properties":{
                "title":{"type":"string","maxLength":120},
                "view":{"type":"string","enum":["comparison","carousel"]},
                "criteria":{"type":"array","maxItems":6,"items":{"type":"string","maxLength":50}},
                "items":{"type":"array","minItems":1,"maxItems":6,"items":{"type":"object","properties":{
                    "name":{"type":"string","maxLength":120},"price":{"type":["string","null"],"maxLength":50},
                    "values":{"type":"array","maxItems":6,"items":{"type":["string","null"],"maxLength":100}},
                    "source":source.clone()
                },"required":["name","values","source"],"additionalProperties":false}},
                "complete":{"type":"boolean"}
            },"required":["title","view","criteria","items","complete"],"additionalProperties":false}),
        },
        ToolSpec {
            name: SPORTS,
            description: "Show verified sports results, standings or statistics for one competition. For each match statistics section, open the official match page separately and use its W number. Give the home and away teams in its title in that order. For NHL games, use the exact game ID from the schedule or GameCenter, then open api-web.nhle.com/v1/gamecenter/{id}/right-rail for official team statistics. First open the official results or table page, then use its W number. Use the page's actual date or round and status. Omit scores of unplayed matches. Empty arrays are allowed for sections the user did not request.",
            schema: json!({"type":"object","properties":{
                "title":{"type":"string","maxLength":120},"as_of":{"type":"string","maxLength":80},
                "results":{"type":"array","maxItems":12,"items":{"type":"object","properties":{
                    "home":{"type":"string","maxLength":90},"away":{"type":"string","maxLength":90},
                    "score":{"type":["string","null"],"maxLength":24},"status":{"type":"string","maxLength":80}
                },"required":["home","away","status"],"additionalProperties":false}},
                "standings":{"type":"array","maxItems":32,"items":{"type":"object","properties":{
                    "position":{"type":"integer","minimum":1},"team":{"type":"string","maxLength":90},
                    "played":{"type":"integer","minimum":0},"points":{"type":"integer"}
                },"required":["position","team","played","points"],"additionalProperties":false}},
                "statistics":{"type":"array","maxItems":4,"items":{"type":"object","properties":{
                    "title":{"type":"string","maxLength":160},"source":source.clone(),
                    "rows":{"type":"array","minItems":1,"maxItems":20,"items":{"type":"object","properties":{
                        "label":{"type":"string","maxLength":70},"home":{"type":"string","maxLength":32},"away":{"type":"string","maxLength":32}
                    },"required":["label","home","away"],"additionalProperties":false}}
                },"required":["title","source","rows"],"additionalProperties":false}},
                "source":source,"complete":{"type":"boolean"}
            },"required":["title","as_of","results","standings","source","complete"],"additionalProperties":false}),
        },
        ToolSpec {
            name: RECIPE,
            description: "Show a recipe with an adjustable serving count. Enter the original quantities as numbers with units, and omit quantity for ingredients used to taste. Keep notes and steps independent of portions. Refer to ingredient names instead of repeating fixed amounts in the steps.",
            schema: json!({"type":"object","properties":{
                "title":{"type":"string","maxLength":120},"servings":{"type":"integer","minimum":1,"maximum":32},
                "ingredients":{"type":"array","minItems":1,"maxItems":30,"items":{"type":"object","properties":{
                    "name":{"type":"string","maxLength":100},"quantity":{"type":["number","null"],"exclusiveMinimum":0},
                    "unit":{"type":["string","null"],"maxLength":24},"note":{"type":["string","null"],"maxLength":120}
                },"required":["name"],"additionalProperties":false}},
                "steps":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"string","maxLength":500}},
                "complete":{"type":"boolean"}
            },"required":["title","servings","ingredients","steps","complete"],"additionalProperties":false}),
        },
    ]
}

fn verified_link(evidence: &WebEvidence, index: usize) -> Result<(String, String), String> {
    let url = evidence
        .opened_url(index)
        .ok_or("Open the source first and use its W number.")?;
    Ok((url.to_string(), url.host_str().unwrap_or_default().into()))
}

pub(super) async fn parse(
    name: &str,
    value: Value,
    evidence: &WebEvidence,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<(ChatCard, bool), String> {
    match name {
        PRODUCTS => {
            let input: ProductsInput = serde_json::from_value(value)
                .map_err(|_| "Supply title, view, criteria, verified items and complete.")?;
            let limit = match input.view {
                ProductView::Comparison => 2..=3,
                ProductView::Carousel => 1..=6,
            };
            if !line(&input.title, 120)
                || !limit.contains(&input.items.len())
                || input.criteria.len() > 6
                || input.criteria.iter().any(|label| !line(label, 50))
                || (matches!(input.view, ProductView::Comparison) && input.criteria.is_empty())
                || input.items.iter().any(|item| {
                    !line(&item.name, 120)
                        || !optional_line(&item.price, 50)
                        || item.values.len() != input.criteria.len()
                        || item.values.iter().any(|value| !optional_line(value, 100))
                })
            {
                return Err("Supply 2–3 comparison items or 1–6 carousel items. Each item must have one value or null for each criterion.".into());
            }
            let items = input
                .items
                .into_iter()
                .map(|item| async move {
                    let (url, source) = verified_link(evidence, item.source)?;
                    Ok::<Product, String>(Product {
                        name: item.name,
                        thumbnail: if matches!(input.view, ProductView::Carousel) {
                            match evidence.product_image(item.source) {
                                Some(image) => crate::public_web::product_thumbnail(image, cancel).await,
                                None => None,
                            }
                        } else { None },
                        price: item.price,
                        values: item.values,
                        url,
                        source,
                    })
                })
                .collect::<Vec<_>>();
            let items = futures_util::future::try_join_all(items).await?;
            Ok((
                ChatCard::Products(Products {
                    title: input.title,
                    view: input.view,
                    criteria: input.criteria,
                    items,
                }),
                input.complete,
            ))
        }
        SPORTS => {
            let input: SportsInput = serde_json::from_value(value)
                .map_err(|_| "Supply dated results or standings and the opened source number.")?;
            if !line(&input.title, 120)
                || !line(&input.as_of, 80)
                || (input.results.is_empty() && input.standings.is_empty() && input.statistics.is_empty())
                || input.statistics.len() > 4
                || input.results.len() > 12
                || input.standings.len() > 32
                || input.results.iter().any(|m| {
                    !line(&m.home, 90)
                        || !line(&m.away, 90)
                        || !optional_line(&m.score, 24)
                        || !line(&m.status, 80)
                })
                || input
                    .standings
                    .iter()
                    .any(|row| row.position == 0 || !line(&row.team, 90))
            {
                return Err("Use a date or round, and up to 12 results or 32 standings rows from the opened source.".into());
            }
            let (url, source) = verified_link(evidence, input.source)?;
            let statistics = input.statistics.into_iter().map(|match_stats| {
                if !line(&match_stats.title, 160)
                    || !(1..=20).contains(&match_stats.rows.len())
                    || match_stats.rows.iter().any(|row| !line(&row.label, 70)
                        || !line(&row.home, 32) || !line(&row.away, 32))
                {
                    return Err("Supply a match title and up to 20 sourced statistics rows.".to_owned());
                }
                let (url, source) = verified_link(evidence, match_stats.source)?;
                Ok(MatchStatistics { title: match_stats.title, rows: match_stats.rows, url, source })
            }).collect::<Result<Vec<_>, String>>()?;

            Ok((
                ChatCard::Sports(Sports {
                    title: input.title,
                    as_of: input.as_of,
                    results: input.results,
                    standings: input.standings,
                    statistics,
                    url,
                    source,
                }),
                input.complete,
            ))
        }
        RECIPE => {
            let recipe: Recipe = serde_json::from_value(value)
                .map_err(|_| "Supply the original serving count, ingredients and steps.")?;
            if !line(&recipe.title, 120)
                || !(1..=32).contains(&recipe.servings)
                || !(1..=30).contains(&recipe.ingredients.len())
                || !(1..=16).contains(&recipe.steps.len())
                || recipe.steps.iter().any(|step| !line(step, 500))
                || recipe.ingredients.iter().any(|item| {
                    !line(&item.name, 100)
                        || !optional_line(&item.unit, 24)
                        || !optional_line(&item.note, 120)
                        || item.quantity.is_some_and(|quantity| {
                            !(0.0..=1e9).contains(&quantity) || quantity == 0.0
                        })
                })
            {
                return Err("Use 1–32 original portions, 1–30 ingredients with positive amounts or no amount, and 1–16 steps.".into());
            }
            let complete = recipe.complete;
            Ok((ChatCard::Recipe(recipe), complete))
        }
        _ => Err("Unknown specialized card.".into()),
    }
}
