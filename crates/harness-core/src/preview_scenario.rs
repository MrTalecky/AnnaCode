use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Attachment, ToolSpec, WorkspaceChange, preview_url};

pub(crate) const RUN: &str = "run_preview_scenario";
const MAX_STEPS: usize = 12;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioViewport {
    #[default]
    Desktop,
    Mobile,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewScenario {
    pub title: String,
    pub path: Option<String>,
    #[serde(default)]
    pub viewport: ScenarioViewport,
    #[serde(default)]
    pub capture_each_step: bool,
    #[serde(default = "repair_by_default")]
    pub repair_on_failure: bool,
    pub steps: Vec<ScenarioAction>,
}

fn repair_by_default() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScenarioAction {
    Describe,
    Click { selector: String },
    Fill { selector: String, value: String },
    Select { selector: String, value: String },
    AssertVisible { selector: String },
    AssertText { selector: String, text: String },
    AssertPath { path: String },
}

impl ScenarioAction {
    fn validate(&self) -> Result<(), String> {
        let selector = match self {
            Self::Describe => return Ok(()),
            Self::AssertPath { path } => return preview_url(1024, path).map(|_| ()),
            Self::Click { selector }
            | Self::Fill { selector, .. }
            | Self::Select { selector, .. }
            | Self::AssertVisible { selector }
            | Self::AssertText { selector, .. } => selector,
        };
        if selector.trim().is_empty()
            || selector.len() > 400
            || selector.chars().any(char::is_control)
        {
            return Err("Use a nonempty CSS selector of at most 400 bytes.".into());
        }
        match self {
            Self::Fill { value, .. } | Self::Select { value, .. } if value.len() > 1024 => {
                Err("Use at most 1024 bytes of fixture data per field.".into())
            }
            Self::AssertText { text, .. } if text.trim().is_empty() || text.len() > 320 => {
                Err("Use nonempty assertion text of at most 320 bytes.".into())
            }
            _ => Ok(()),
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Describe => "List visible controls".into(),
            Self::Click { selector } => format!("Click {selector}"),
            Self::Fill { selector, .. } => format!("Fill {selector}"),
            Self::Select { selector, .. } => format!("Select an option in {selector}"),
            Self::AssertVisible { selector } => format!("Check {selector} is visible"),
            Self::AssertText { selector, text } => format!("Expect {selector} to contain {text:?}"),
            Self::AssertPath { path } => format!("Check route {path}"),
        }
    }
}

impl PreviewScenario {
    pub fn parse(arguments: &str) -> Result<Self, String> {
        let mut scenario: Self =
            serde_json::from_str(arguments).map_err(|error| error.to_string())?;
        scenario.title = scenario.title.trim().to_owned();
        if scenario.title.is_empty()
            || scenario.title.len() > 120
            || scenario.title.chars().any(char::is_control)
        {
            return Err("Use a nonempty scenario title of at most 120 bytes.".into());
        }
        if !(1..=MAX_STEPS).contains(&scenario.steps.len()) {
            return Err(format!("A scenario needs between 1 and {MAX_STEPS} steps."));
        }
        if let Some(path) = &scenario.path {
            preview_url(1024, path)?;
        }
        for step in &scenario.steps {
            step.validate()?;
        }
        Ok(scenario)
    }

    pub fn labels(&self) -> Vec<String> {
        let start = self
            .path
            .as_ref()
            .map_or_else(|| "Open preview".into(), |path| format!("Open {path}"));
        std::iter::once(start)
            .chain(self.steps.iter().map(ScenarioAction::label))
            .collect()
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScenarioActivity {
    Started {
        title: String,
        viewport: ScenarioViewport,
        project: String,
        steps: Vec<String>,
        changes: Vec<WorkspaceChange>,
    },
    StepStarted {
        index: usize,
    },
    StepFinished {
        index: usize,
        step: ScenarioStepResult,
    },
    RunRecorded {
        source: String,
        saved: bool,
    },
    RecordingFailed {
        error: String,
    },
    VisualReviewed {
        summary: String,
    },
    Finished {
        passed: bool,
        error: Option<String>,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScenarioStepResult {
    pub passed: bool,
    pub detail: String,
    pub duration_ms: u64,
    pub screenshot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_error: Option<String>,
}

#[derive(Serialize)]
pub struct ScenarioReport {
    pub passed: bool,
    pub scope_blocked: bool,
    pub path: String,
    #[serde(skip)]
    pub failure_image: Option<Attachment>,
    pub steps: Vec<ScenarioStepResult>,
    pub blocked_requests: u32,
    pub browser_errors: Vec<String>,
}

pub(crate) fn spec() -> ToolSpec {
    fn step(name: &str, values: &[(&str, usize)]) -> Value {
        let mut fields = serde_json::Map::new();
        fields.insert("action".into(), json!({"type":"string","enum":[name]}));
        for (key, max) in values {
            fields.insert((*key).into(), json!({"type":"string","maxLength":max}));
        }
        json!({"type":"object","required":fields.keys().collect::<Vec<_>>(),"properties":fields,"additionalProperties":false})
    }

    ToolSpec {
        name: RUN,
        description: "Run a functional UI scenario on this session's active local development server in an isolated Chromium page. Use describe to discover visible controls, provide CSS selectors, use synthetic fixture data, and finish with assertions for the intended outcome. Stops on the first failure. Progress and screenshots appear in the activity trace. A fresh browser starts each attempt. When repair is enabled, inspect the failed result and use replace_text to fix its cause. The harness automatically replays the original scenario after approved edits.",
        schema: json!({"type":"object","properties":{
            "title":{"type":"string","maxLength":120},
            "path":{"type":"string","description":"Optional initial route on the current dev server"},
            "viewport":{"type":"string","enum":["desktop","mobile"]},
            "capture_each_step":{"type":"boolean","description":"Save a PNG after each attempted step. By default capture the failure or the last completed step."},
            "repair_on_failure":{"type":"boolean","description":"Defaults to true. Set false if the user requests a check without changes."},
            "steps":{"type":"array","minItems":1,"maxItems":MAX_STEPS,"items":{"anyOf":[
                step("describe",&[]),
                step("click",&[("selector",400)]),
                step("fill",&[("selector",400),("value",1024)]),
                step("select",&[("selector",400),("value",1024)]),
                step("assert_visible",&[("selector",400)]),
                step("assert_text",&[("selector",400),("text",320)]),
                step("assert_path",&[("path",1024)])
            ]}}
        },"required":["title","steps"],"additionalProperties":false}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_the_fixed_scenario_actions_and_local_routes() {
        for args in [
            json!({"title":"Bad", "path":"https://example.test", "steps":[{"action":"describe"}]}),
            json!({"title":"Bad", "steps":[{"action":"evaluate","script":"anything"}]}),
            json!({"title":"Bad", "steps":[{"action":"click","selector":"button","target_url":"https://example.test"}]}),
            json!({"title":"Bad", "steps":[{"action":"assert_path","path":"//example.test"}]}),
            json!({"title":"Bad", "steps":[]}),
        ] {
            assert!(PreviewScenario::parse(&args.to_string()).is_err());
        }
        let scenario = PreviewScenario::parse(
            r##"{"title":"Test","steps":[{"action":"fill","selector":"#name","value":"Fixture value"},{"action":"assert_path","path":"/receipt"}]}"##,
        ).unwrap();
        assert_eq!(
            scenario.labels(),
            ["Open preview", "Fill #name", "Check route /receipt"]
        );
    }
}
