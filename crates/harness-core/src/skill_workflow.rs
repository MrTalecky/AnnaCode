use serde::Deserialize;
use serde_json::json;

use crate::{
    ToolSpec,
    docx::{Paragraph, ParagraphStyle},
    tool_result::ToolFailure,
};

pub(crate) const READ: &str = "read_skill";
pub(crate) const PREPARE: &str = "prepare_skill";
pub(crate) const OUTLINE: &str = "prepare_document_outline";

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub enum SkillWorkflow {
    #[default]
    Research,
    Assembly {
        formats: Vec<String>,
    },
    AfterOutline {
        formats: Vec<String>,
    },
}

impl SkillWorkflow {
    pub fn formats(&self) -> &[String] {
        match self {
            Self::Research => &[],
            Self::Assembly { formats } | Self::AfterOutline { formats } => formats,
        }
    }

    pub(crate) fn phase(&self) -> &'static str {
        match self {
            Self::Research => "research",
            Self::Assembly { .. } => "assembly",
            Self::AfterOutline { .. } => "after_outline",
        }
    }
}

pub(crate) fn read_spec(allow_proposals: bool) -> ToolSpec {
    let mut schema = json!({"type":"object","properties":{
        "id":{"type":"string"},
        "route_id":{"type":"string","description":"The active route from route_result for a staged skill."}
    },"required":["id"],"additionalProperties":false});
    if allow_proposals {
        schema["properties"]["for_proposal"] = json!({"type":"boolean","description":"Set true to read the original instructions as reference for a personal skill draft. Omit route_id. This does not prepare an editor."});
    }
    ToolSpec {
        name: READ,
        description: "Read an enabled skill by exact ID. When using staged skills to create a file, first complete the preparation from the result route and pass its route_id.",
        schema,
    }
}

pub(crate) fn prepare_spec() -> ToolSpec {
    ToolSpec {
        name: PREPARE,
        description: "Register the actual source facts and figures for Excel or Slides. Use data already in the request when sufficient. Then call read_skill.",
        schema: json!({"type":"object","properties":{
            "route_id":{"type":"string"},
            "material":{"type":"string","minLength":1,"maxLength":12000}
        },"required":["route_id","material"],"additionalProperties":false}),
    }
}

pub(crate) fn outline_spec() -> ToolSpec {
    ToolSpec {
        name: OUTLINE,
        description: "Register only the document's ordered section headings before drafting its body. Then call read_skill.",
        schema: json!({"type":"object","properties":{
            "route_id":{"type":"string"},
            "headings":{"type":"array","items":{"type":"string"},"minItems":1,"maxItems":24}
        },"required":["route_id","headings"],"additionalProperties":false}),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadRequest {
    #[serde(default)]
    pub(crate) for_proposal: bool,
    pub(crate) id: String,
    pub(crate) route_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PrepareRequest {
    pub(crate) route_id: String,
    material: Option<String>,
    headings: Option<Vec<String>>,
}

enum Preparation {
    Assembly(String),
    Outline(Vec<String>),
}

pub(crate) struct Stage {
    pub(crate) skill_id: String,
    workflow: SkillWorkflow,
    prepared: Option<Preparation>,
    loaded: bool,
}

impl Stage {
    pub(crate) fn new(skill: &crate::Skill) -> Self {
        Self {
            skill_id: skill.id.clone(),
            workflow: skill.workflow.clone(),
            prepared: None,
            loaded: false,
        }
    }

    pub(crate) fn hint(&self) -> serde_json::Value {
        json!({"id":self.skill_id,"phase":self.workflow.phase()})
    }

    pub(crate) fn prepare(
        &mut self,
        tool: &str,
        request: PrepareRequest,
    ) -> Result<String, ToolFailure> {
        if self.preparation_tool() != tool {
            return Err(self.prepare_instruction().into());
        }
        let prepared = match (&self.workflow, request.material, request.headings) {
            (SkillWorkflow::Assembly { .. }, Some(material), None)
                if !material.trim().is_empty() && material.chars().count() <= 12_000 =>
            {
                Preparation::Assembly(material.trim().to_owned())
            }
            (SkillWorkflow::AfterOutline { .. }, None, Some(headings)) => {
                let headings: Vec<_> = headings
                    .iter()
                    .map(|heading| heading.trim().to_owned())
                    .collect();
                if headings.is_empty()
                    || headings.len() > 24
                    || headings.iter().any(|heading| {
                        heading.is_empty()
                            || heading.chars().count() > 160
                            || heading.contains(['\n', '\r'])
                    })
                {
                    return Err("Supply 1–24 non-empty single-line section headings.".into());
                }
                Preparation::Outline(headings)
            }
            (SkillWorkflow::Assembly { .. }, _, _) => {
                return Err(
                    "Supply the collected material as text (up to 12000 characters).".into(),
                );
            }
            _ => return Err("Supply the ordered headings for the document outline.".into()),
        };
        let mut result = json!({
            "route_id": request.route_id,
            "skill": self.hint(),
            "next_step": "Call read_skill using the skill id and this route_id."
        });
        match &prepared {
            Preparation::Assembly(material) => {
                result["material_characters"] = json!(material.chars().count())
            }
            Preparation::Outline(headings) => result["headings"] = json!(headings),
        }
        self.prepared = Some(prepared);
        self.loaded = false;
        Ok(result.to_string())
    }

    pub(crate) fn read(&mut self, skill: &crate::Skill) -> Result<String, ToolFailure> {
        if self.skill_id != skill.id {
            return Err("Use the skill ID selected for this result route.".into());
        }
        let Some(prepared) = &self.prepared else {
            return Err(
                "Complete the preparation step for this result route before reading the skill."
                    .into(),
            );
        };
        self.loaded = true;
        let material = match prepared {
            Preparation::Assembly(material) => json!({"material":material}),
            Preparation::Outline(headings) => json!({"headings":headings}),
        };
        Ok(
            json!({"skill":self.hint(),"prepared":material,"instructions":skill.instructions})
                .to_string(),
        )
    }

    pub(crate) fn preparation_tool(&self) -> &'static str {
        match self.workflow {
            SkillWorkflow::AfterOutline { .. } => OUTLINE,
            _ => PREPARE,
        }
    }

    pub(crate) fn prepare_instruction(&self) -> &'static str {
        match self.workflow {
            SkillWorkflow::Assembly { .. } => {
                "Call prepare_skill with route_id and material containing the actual source facts and figures."
            }
            SkillWorkflow::AfterOutline { .. } => {
                "Call prepare_document_outline with route_id and headings as an array of section titles only."
            }
            SkillWorkflow::Research => "Call read_skill with the skill ID.",
        }
    }

    pub(crate) fn next_step(&self) -> Option<&'static str> {
        match (&self.prepared, self.loaded) {
            (None, _) => Some(self.prepare_instruction()),
            (Some(_), false) => {
                Some("Call read_skill with the route_id and exact skill ID from route_result.")
            }
            (Some(_), true) => None,
        }
    }

    pub(crate) fn check_loaded(&self) -> Result<(), ToolFailure> {
        if self.loaded {
            Ok(())
        } else {
            Err(
                "Complete the preparation step and read_skill for this result route before writing."
                    .into(),
            )
        }
    }

    pub(crate) fn uses_outline(&self) -> bool {
        matches!(self.workflow, SkillWorkflow::AfterOutline { .. })
    }

    pub(crate) fn fill_document(
        &self,
        title: Option<String>,
        bodies: Vec<String>,
    ) -> Result<Vec<Paragraph>, ToolFailure> {
        let Some(Preparation::Outline(headings)) = &self.prepared else {
            return Err("Prepare the document outline first.".into());
        };
        if headings.len() != bodies.len() || bodies.iter().any(|body| body.trim().is_empty()) {
            return Err(format!(
                "Supply {} non-empty section bodies in outline order.",
                headings.len()
            )
            .into());
        }
        let mut paragraphs = Vec::new();
        if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
            paragraphs.push(Paragraph {
                style: ParagraphStyle::Title,
                text: title,
            });
        }
        for (heading, body) in headings.iter().zip(bodies) {
            paragraphs.push(Paragraph {
                style: ParagraphStyle::Heading,
                text: heading.clone(),
            });
            paragraphs.extend(
                body.lines()
                    .filter(|line| !line.trim().is_empty())
                    .map(|line| Paragraph {
                        style: ParagraphStyle::Paragraph,
                        text: line.into(),
                    }),
            );
        }
        Ok(paragraphs)
    }
}
