use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_NODES: usize = 36;
const MAX_CONNECTIONS: usize = 60;
pub(crate) const TOOL: &str = "show_diagram";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Diagram {
    Graph(Graph),
    Steps(StepDiagram),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StepDiagram {
    title: String,
    steps: Vec<Step>,
    #[serde(default)]
    cycle: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Step {
    label: String,
    detail: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    title: String,
    #[serde(default)]
    direction: Direction,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    loading_messages: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    #[default]
    Right,
    Down,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Node {
    id: String,
    label: String,
    #[serde(default)]
    kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    #[default]
    Process,
    Group,
    Decision,
    Data,
    Device,
    Terminal,
    Junction,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Edge {
    from: String,
    to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default)]
    kind: Connection,
    #[serde(skip_serializing_if = "Option::is_none")]
    primary: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Connection {
    #[default]
    Flow,
    Link,
    Signal,
    Feedback,
    Power,
    Neutral,
    Ground,
}

pub(crate) fn schema(caption: Value) -> Value {
    json!({"type":"object","properties":{
        "title":{"type":"string","maxLength":120},
        "direction":{"type":"string","enum":["right","down"],"description":"Main flow axis. Use down for tiers and nested architecture."},
        "loading_messages":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"string","minLength":1,"maxLength":64},"description":"Brief layout status in the user’s language. One phrase usually suffices. Use neutral wording for sensitive topics."},
        "nodes":{"type":"array","minItems":2,"maxItems":MAX_NODES,"items":{"type":"object","properties":{
            "id":{"type":"string","description":"Unique short ASCII ID, e.g. api or worker_1."},
            "label":{"type":"string","maxLength":72},
            "kind":{"type":"string","enum":["process","group","decision","data","device","terminal","junction"],"description":"A group contains nodes whose parent names this ID. A junction joins several lines."},
            "parent":{"type":"string","description":"ID of the enclosing group. Omit for a top-level node."},
            "subtitle":{"type":"string","maxLength":76,"description":"Short role or annotation inside the box."},
            "detail":{"type":"string","maxLength":360,"description":"Optional context shown when the node is selected."}
        },"required":["id","label"],"additionalProperties":false}},
        "edges":{"type":"array","maxItems":MAX_CONNECTIONS,"items":{"type":"object","properties":{
            "from":{"type":"string","description":"Source node ID."},
            "to":{"type":"string","description":"Target node ID."},
            "label":{"type":"string","maxLength":54,"description":"Short branch, flow or line label."},
            "primary":{"type":"boolean","description":"Mark edges on the main path of a process."},
            "kind":{"type":"string","enum":["flow","link","signal","feedback","power","neutral","ground"],"description":"Use labeled flow for decisions, or undirected link for physical connections. Shared wires can meet at a junction."}
        },"required":["from","to"],"additionalProperties":false}},
        "caption":caption,
    },"required":["title","nodes","edges","caption"],"additionalProperties":false})
}

pub(crate) fn parse(value: Value) -> Result<Diagram, String> {
    let mut diagram: Diagram = serde_json::from_value(value)
        .map_err(|_| "Supply title, nodes with unique IDs, and edges with from and to IDs.")?;
    match &mut diagram {
        Diagram::Graph(graph) => {
            for node in &mut graph.nodes {
                if node.parent.as_ref().is_some_and(|id| id.trim().is_empty()) {
                    node.parent = None;
                }
            }
            graph.validate()?;
        }
        Diagram::Steps(steps) => {
            if !line(&steps.title, 120)
                || !(2..=10).contains(&steps.steps.len())
                || steps
                    .steps
                    .iter()
                    .any(|step| !line(&step.label, 100) || !optional(&step.detail, 180))
            {
                return Err("Supply a short title and two to ten labeled steps.".into());
            }
        }
    }
    Ok(diagram)
}

impl Graph {
    fn validate(&self) -> Result<(), String> {
        if !line(&self.title, 120)
            || !(2..=MAX_NODES).contains(&self.nodes.len())
            || self.edges.len() > MAX_CONNECTIONS
        {
            return Err("Use a short title, 2–36 nodes and at most 60 edges.".into());
        }
        if self.loading_messages.as_ref().is_some_and(|messages| {
            !(1..=4).contains(&messages.len()) || messages.iter().any(|message| !line(message, 64))
        }) {
            return Err("Supply one to four short loading messages, or omit the field.".into());
        }
        let mut nodes = HashMap::new();
        for node in &self.nodes {
            if !valid_id(&node.id)
                || !line(&node.label, 72)
                || !optional(&node.subtitle, 76)
                || !optional(&node.detail, 360)
                || nodes.insert(node.id.as_str(), node).is_some()
            {
                return Err(
                    "Give every node a unique ASCII ID and short plain-text labels.".into(),
                );
            }
        }
        let mut populated_groups = HashSet::new();
        for node in &self.nodes {
            let mut parent = node.parent.as_deref();
            let mut depth = 0;
            while let Some(id) = parent {
                let Some(group) = nodes.get(id).filter(|group| group.kind == Kind::Group) else {
                    let parent = if valid_id(id) { id } else { "(invalid ID)" };
                    return Err(format!("Node '{}' names parent '{}'. Define that parent as a group, or remove parent from a top-level node.", node.id, parent));
                };
                depth += 1;
                if depth > 4 || id == node.id {
                    return Err("Use an acyclic group hierarchy up to four levels deep.".into());
                }
                populated_groups.insert(id);
                parent = group.parent.as_deref();
            }
        }
        if let Some(group) = self.nodes.iter()
            .find(|node| node.kind == Kind::Group && !populated_groups.contains(node.id.as_str()))
        {
            return Err(format!("Group '{}' has no children. Set parent to '{}' on each actual component inside it. If this is a single component, use process or decision instead.", group.id, group.id));
        }
        if self.edges.is_empty() && populated_groups.is_empty() {
            return Err("Connect nodes with edges or show how they are grouped.".into());
        }
        let mut edges = HashSet::new();
        for edge in &self.edges {
            for id in [&edge.from, &edge.to] {
                if !valid_id(id) {
                    return Err("Use existing, short ASCII node IDs in from and to.".into());
                }
                if !nodes.contains_key(id.as_str()) {
                    return Err(format!("An edge references missing node '{id}'. Include that component in nodes, or correct the endpoint ID."));
                }
            }
            if !optional(&edge.label, 54) || !edges.insert((&edge.from, &edge.to, &edge.label, edge.kind)) {
                return Err("Use distinct edges with optional short labels.".into());
            }
        }
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn line(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

fn optional(value: &Option<String>, max: usize) -> bool {
    value.as_deref().is_none_or(|value| line(value, max))
}

pub(crate) fn architecture_guidance(prompt: &str) -> Option<&'static str> {
    let prompt = prompt.to_lowercase();
    ["architectur", "nested group", "group the", "архитектур", "вложенн", "групп", "слоями"]
        .iter()
        .any(|keyword| prompt.contains(keyword))
        .then_some(include_str!("../prompts/diagram-architecture.md"))
}

pub(crate) fn requests_inline(prompt: &str) -> bool {
    let prompt = prompt.trim().to_lowercase();
    let mut prompt = prompt.as_str();
    while let Some(rest) = ["итак, ", "пожалуйста, ", "please "]
        .iter()
        .find_map(|prefix| prompt.strip_prefix(prefix))
    {
        prompt = rest;
    }
    let action = [
        "нарисуй",
        "изобрази",
        "визуализируй",
        "покажи схем",
        "сделай схем",
        "построй схем",
        "создай схем",
        "draw ",
        "diagram ",
        "show a ",
        "create a ",
    ];
    let shape = [
        "схем",
        "диаграм",
        "блок-схем",
        "architecture diagram",
        "diagram",
        "flowchart",
        "schematic",
    ];
    action.iter().any(|phrase| prompt.starts_with(phrase))
        && shape.iter().any(|phrase| prompt.contains(phrase))
        && ![
            "mermaid",
            "plantuml",
            "graphviz",
            "только текст",
            "код схемы",
            ".svg",
            ".pdf",
            ".html",
            ".png",
            "в файл",
            "сохрани",
            "as a file",
            "export",
            "source code",
        ]
        .iter()
        .any(|format| prompt.contains(format))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_nested_groups_and_cross_group_connections() {
        let graph = json!({"title":"Release gate","nodes":[
            {"id":"service","label":"Build service","kind":"group"},
            {"id":"check","label":"Passed?","kind":"decision","parent":"service"},
            {"id":"release","label":"Publish"},{"id":"fix","label":"Revise"}
        ],"edges":[{"from":"check","to":"release","label":"Yes"},{"from":"check","to":"fix","label":"No"}]});
        assert!(parse(graph.clone()).is_ok());
        let mut invalid = graph.clone();
        invalid["nodes"][0]["parent"] = json!("service");
        assert!(parse(invalid).is_err());
        let mut invalid = graph;
        invalid["edges"][1]["to"] = json!("missing");
        assert!(parse(invalid).is_err());
    }

    #[test]
    fn loading_messages_are_short_optional_status_text() {
        let mut graph = json!({"title":"Flow","nodes":[{"id":"a","label":"A"},{"id":"b","label":"B"}],
            "edges":[{"from":"a","to":"b"}],"loading_messages":["Строим схему"]});
        let card = serde_json::to_value(parse(graph.clone()).unwrap()).unwrap();
        assert_eq!(card["loading_messages"], json!(["Строим схему"]));
        for invalid in [json!([]), json!([" "]), json!(["A", "B", "C", "D", "E"]), json!(["X".repeat(65)])] {
            graph["loading_messages"] = invalid;
            assert!(parse(graph.clone()).is_err());
        }
    }

    #[test]
    fn accepts_saved_step_shape_and_recognizes_inline_requests() {
        assert!(parse(json!({"title":"Flow","steps":[{"label":"Start"},{"label":"End"}]})).is_ok());
        assert!(requests_inline("Нарисуй схему с несколькими группами."));
        assert!(!requests_inline("Нарисуй схему в Mermaid."));
        assert!(!requests_inline("Draw a diagram as a file."));
    }
}
