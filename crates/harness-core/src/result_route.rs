use std::{collections::HashMap, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    Extensions, Message, ToolCall, ToolSpec, ToolStatus,
    artifacts::text_format,
    docx::Paragraph,
    skill_workflow::{self, PrepareRequest, ReadRequest, Stage},
    tool_result::ToolFailure,
    workspace::Artifact,
};

pub(crate) const TOOL: &str = "route_result";
pub(crate) const INSTRUCTIONS: &str = include_str!("../prompts/result-delivery.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputChoice {
    Chat,
    Docs,
    Design,
    Artifact,
}

impl OutputChoice {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Docs => "Docs",
            Self::Design => "Design",
            Self::Artifact => "Artifact",
        }
    }

    pub(crate) fn instructions(self) -> &'static str {
        match self {
            Self::Chat => "Answer directly in chat without creating any document or file.",
            Self::Docs => {
                "Call route_result with destination artifact and format docs. Create the outline, fill the sections and reopen the saved document with verify_document."
            }
            Self::Design => {
                "Call route_result with destination artifact and format html. Save a complete responsive HTML prototype with inline CSS using write_artifact. The preview has no scripts or network access."
            }
            Self::Artifact => {
                "Call route_result with destination artifact and an explicit, supported format that fits the request. Use docs for an editable document, html for an interactive layout, csv for data, or another supported local file type."
            }
        }
    }

    pub(crate) fn annotate_request(self, messages: &mut [Message]) {
        let Some(text) = messages.iter_mut().rev().find_map(|message| match message {
            Message::User(text) | Message::UserWithFiles { text, .. } => Some(text),
            _ => None,
        }) else {
            return;
        };
        let delivery = match self {
            Self::Chat => "Answer directly in chat. Do not create a document or file.",
            Self::Docs => "Create an editable Docs document in the editor.",
            Self::Design => "Create a saved HTML prototype for the Design preview.",
            Self::Artifact => "Create a saved artifact. Choose its format based on my request.",
        };
        text.push_str("\n\n[Composer output selection] ");
        text.push_str(delivery);
    }

    fn accepts(self, selection: &Selection) -> bool {
        match self {
            Self::Chat => selection.destination == Destination::Chat && selection.format.is_none(),
            Self::Docs => selection.destination == Destination::Artifact && selection.format.as_deref() == Some("docs"),
            Self::Design => selection.destination == Destination::Artifact && selection.format.as_deref() == Some("html"),
            Self::Artifact => matches!(selection.destination, Destination::Artifact | Destination::AttachmentEdit)
                && selection.format.is_some() && selection.writer().is_some(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Destination {
    Chat,
    Artifact,
    File,
    AttachmentEdit,
    ExternalEditor,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    destination: Destination,
    format: Option<String>,
    reason: String,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Choose the destination and format before creating a standalone deliverable. For a chart requested in chat use show_chart directly. Brief answers and small tables also need no route.",
        schema: json!({"type":"object","properties":{
            "destination":{"type":"string","enum":["chat","artifact","file","attachment_edit","external_editor"]},
            "format":{"type":"string","description":"Use docs for an editable document, or a requested file extension without a dot."},
            "reason":{"type":"string","description":"One short explanation of the choice based on the user's request."}
        },"required":["destination","reason"],"additionalProperties":false}),
    }
}

#[derive(Default)]
pub(crate) struct ResultRoutes {
    selections: HashMap<String, Route>,
}

struct Route {
    input: String,
    selection: Selection,
    closed: bool,
    writer: Option<&'static str>,
    stage: Option<Stage>,
}

impl ResultRoutes {
    pub(crate) fn select(
        &mut self,
        input: &str,
        call: &ToolCall,
        extensions: &Extensions,
        output: Option<OutputChoice>,
    ) -> Result<(String, Option<&'static str>), ToolFailure> {
        let mut selection: Selection =
            serde_json::from_str(&call.arguments).map_err(|_| "Invalid result route.")?;
        if selection.reason.trim().is_empty() || selection.reason.chars().count() > 360 {
            return Err("Supply a short reason for the delivery choice.".into());
        }
        selection.format = selection
            .format
            .map(|format| format.trim().trim_start_matches('.').to_ascii_lowercase());
        if selection.format.as_deref().is_some_and(|format| {
            format.is_empty()
                || format.len() > 16
                || !format.bytes().all(|c| c.is_ascii_alphanumeric())
        }) || (matches!(
            selection.destination,
            Destination::File | Destination::AttachmentEdit
        ) && selection.format.is_none())
        {
            return Err("Supply the required format as a file extension, for example docx.".into());
        }
        if let Some(output) = output
            && !output.accepts(&selection)
        {
            return Err(format!(
                "The user selected {} in the composer. {} If the written request conflicts, ask which to use before creating anything.",
                output.label(), output.instructions()
            ).into());
        }
        let id = format!("result-{}", self.selections.len() + 1);
        let stage = match (selection.destination, selection.format.as_deref()) {
            (
                Destination::Artifact | Destination::File | Destination::ExternalEditor,
                Some(format),
            ) if format != "docs" => {
                let mut candidates = extensions
                    .skills
                    .iter()
                    .filter(|skill| skill.workflow.formats().iter().any(|entry| entry == format));
                candidates
                    .clone()
                    .find(|skill| Some(&skill.id) == extensions.selected_skill.as_ref())
                    .or_else(|| candidates.next())
                    .map(Stage::new)
            }
            _ => None,
        };
        let writer = match selection.writer() {
            Some(crate::word_tools::WRITE) if stage.as_ref().is_some_and(Stage::uses_outline) => {
                Some(crate::word_tools::FILL)
            }
            writer => writer,
        };
        let mut result = json!({
            "route_id": id,
            "composer_output": output,
            "destination": selection.destination,
            "format": selection.format,
            "reason": selection.reason,
            "local_writer": writer,
            "next_step": match (writer, selection.format.as_deref()) {
                (Some(crate::document_tools::CREATE), _) => Some("Call create_document with route_id, title and the section headings only, before collecting more evidence or writing the body. Keep the title separate from the headings."),
                (Some(crate::word_tools::WRITE), _) => Some("Call write_docx with this route_id, a .docx filename and paragraphs. Use title and heading styles when appropriate."),
                (Some(crate::office::XLSX), _) => Some("Call write_xlsx with the route_id, an .xlsx filename and named sheets with row arrays."),
                (Some(crate::office::PPTX), _) => Some("Call write_pptx with the route_id, a .pptx filename and slides with titles and bullets."),
                (Some(crate::word_tools::EDIT), _) => Some("Call edit_docx with this route_id and exact before/after changes. For a saved chat DOCX, provide source_artifact and the same output name. For an attachment, provide its ID or exact filename and an output name."),
                (Some(crate::pdf_tools::WRITE), _) => Some("Call write_pdf with this route_id, a .pdf filename and full plain text. For an explicitly requested update use the existing filename and replace_existing: true."),
                (Some("write_artifact"), Some("txt")) => Some("Call write_artifact with route_id, filename and content. For a copy or exact replacement, compare content with the supplied source before calling. Preserve all other characters. Do not add a final period if the source ends without one. Exclude quotation marks and punctuation used only to introduce or delimit the source."),
                (Some("write_artifact"), Some("csv")) => Some("Call write_artifact with this route_id, filename and rows. Put the header in the first array and each record in another array."),
                (Some(_), _) => Some("Call write_artifact with this route_id, filename and content."),
                _ => None,
            },
        });
        if let Some(stage) = &stage {
            result["skill"] = stage.hint();
            result["next_step"] = json!(stage.prepare_instruction());
        }
        self.selections.insert(
            id,
            Route {
                input: input.into(),
                selection,
                closed: false,
                writer,
                stage,
            },
        );
        Ok((result.to_string(), writer))
    }

    pub(crate) fn skill_call(
        &mut self,
        input: &str,
        call: &ToolCall,
        extensions: &Extensions,
    ) -> Result<String, ToolFailure> {
        if matches!(
            call.name.as_str(),
            skill_workflow::PREPARE | skill_workflow::OUTLINE
        ) {
            let request: PrepareRequest =
                serde_json::from_str(&call.arguments).map_err(|_| "Invalid skill preparation.")?;
            return self
                .stage(input, &request.route_id)?
                .prepare(&call.name, request);
        }
        let request: ReadRequest =
            serde_json::from_str(&call.arguments).map_err(|_| "Invalid skill request.")?;
        let skill = extensions
            .skills
            .iter()
            .find(|skill| skill.id == request.id)
            .ok_or_else(|| ToolFailure::new(ToolStatus::Unavailable, "Unknown skill."))?;
        if request.for_proposal {
            if !extensions.allow_skill_proposals || request.route_id.is_some() {
                return Err("Reading source instructions for a skill draft requires proposal support and no route_id.".into());
            }
            return Ok(json!({"source_id":skill.id,"description":skill.description,"instructions":skill.instructions,"purpose":"reference for a personal skill proposal","next":"Use propose_skills to show the requested draft. Pass this source_id and a distinct personal name."}).to_string());
        }
        if skill.workflow.formats().is_empty() {
            return Ok(skill.instructions.clone());
        }
        let route_id = request
            .route_id
            .as_deref()
            .ok_or("Pass the route_id from route_result when reading a staged skill.")?;
        self.stage(input, route_id)?.read(skill)
    }

    fn stage(&mut self, input: &str, route_id: &str) -> Result<&mut Stage, ToolFailure> {
        self.selections
            .get_mut(route_id)
            .filter(|route| route.input == input && !route.closed)
            .and_then(|route| route.stage.as_mut())
            .ok_or_else(|| {
                "Choose a result route with a staged skill for the current request.".into()
            })
    }

    pub(crate) fn fill_document(
        &self,
        id: &str,
        title: Option<String>,
        bodies: Vec<String>,
    ) -> Result<Vec<Paragraph>, ToolFailure> {
        self.selections
            .get(id)
            .and_then(|route| route.stage.as_ref())
            .ok_or("Prepare the document outline first.")?
            .fill_document(title, bodies)
    }

    pub(crate) fn disclose_preparation(&self, input: &str, tools: &mut Vec<ToolSpec>) {
        tools.retain(|tool| {
            !matches!(
                tool.name,
                skill_workflow::PREPARE | skill_workflow::OUTLINE | crate::word_tools::FILL
            )
        });
        let active = self
            .selections
            .values()
            .filter(|route| route.input == input && !route.closed);
        let preparation = active
            .clone()
            .filter_map(|route| route.stage.as_ref())
            .map(Stage::preparation_tool);
        if preparation
            .clone()
            .any(|tool| tool == skill_workflow::PREPARE)
        {
            tools.push(skill_workflow::prepare_spec());
        }
        if preparation
            .into_iter()
            .any(|tool| tool == skill_workflow::OUTLINE)
        {
            tools.push(skill_workflow::outline_spec());
        }
        if active.into_iter().any(|route| {
            route.writer == Some(crate::word_tools::FILL)
                && route
                    .stage
                    .as_ref()
                    .is_some_and(|stage| stage.next_step().is_none())
        }) {
            tools.push(crate::word_tools::fill_spec());
        }
    }

    pub(crate) fn can_create_document(&self, input: &str) -> bool {
        self.selections.values().any(|route| {
            route.input == input
                && !route.closed
                && route.writer == Some(crate::document_tools::CREATE)
        })
    }

    pub(crate) fn has_closed_route(&self, input: &str) -> bool {
        self.selections
            .values()
            .any(|route| route.input == input && route.closed)
    }

    pub(crate) fn pending_delivery(&self, input: &str) -> Option<String> {
        let mut pending = self
            .selections
            .iter()
            .filter(|(_, route)| route.input == input && !route.closed)
            .filter_map(|(id, route)| {
                let step = route
                    .stage
                    .as_ref()
                    .and_then(Stage::next_step)
                    .map(str::to_owned)
                    .or_else(|| {
                        route
                            .writer
                            .map(|writer| format!("Call {writer} with its route_id and filename."))
                    })?;
                Some(format!("{id} — {step}"))
            })
            .collect::<Vec<_>>();
        pending.sort();
        (!pending.is_empty()).then(|| pending.join(" "))
    }

    pub(crate) fn check_write(&self, input: &str, request: &Artifact) -> Result<(), ToolFailure> {
        self.check_writer(
            input,
            request.route_id.as_deref(),
            &request.name,
            "write_artifact",
        )
    }

    pub(crate) fn check_writer(
        &self,
        input: &str,
        route_id: Option<&str>,
        name: &str,
        writer: &str,
    ) -> Result<(), ToolFailure> {
        let id = route_id
            .ok_or("Call route_result before writing and pass its route_id to the writer.")?;
        let route = self
            .selections
            .get(id)
            .filter(|route| route.input == input)
            .ok_or("Choose a result route for the current request.")?;
        let selected = &route.selection;
        if route.writer != Some(writer) {
            return Err("Use the local_writer provided by the selected result route.".into());
        }
        if let Some(format) = &selected.format
            && !Path::new(name)
                .extension()
                .and_then(|part| part.to_str())
                .is_some_and(|actual| actual.eq_ignore_ascii_case(format))
        {
            return Err(format!("The selected result route requires a .{format} file.").into());
        }
        if let Some(stage) = &route.stage {
            stage.check_loaded()?;
        }
        Ok(())
    }

    pub(crate) fn finish_write(
        &mut self,
        route_id: Option<&str>,
        outcome: &Result<String, ToolFailure>,
    ) {
        if (outcome.is_ok()
            || outcome
                .as_ref()
                .is_err_and(|error| error.status == crate::ToolStatus::PermissionDenied))
            && let Some(route) = route_id.and_then(|id| self.selections.get_mut(id))
        {
            route.closed = true;
        }
    }
}

impl Selection {
    fn writer(&self) -> Option<&'static str> {
        match (self.destination, self.format.as_deref()) {
            (Destination::Artifact, Some("docs")) => Some(crate::document_tools::CREATE),
            (Destination::Artifact | Destination::File, Some("docx")) => {
                Some(crate::word_tools::WRITE)
            }
            (Destination::Artifact | Destination::File, Some("pdf")) if crate::pdf_tools::available() => Some(crate::pdf_tools::WRITE),
            (Destination::Artifact | Destination::File, Some("xlsx")) => Some(crate::office::XLSX),
            (Destination::Artifact | Destination::File, Some("pptx")) => Some(crate::office::PPTX),
            (Destination::AttachmentEdit, Some("docx")) => Some(crate::word_tools::EDIT),
            (Destination::Artifact | Destination::File, format)
                if format.is_none_or(text_format) =>
            {
                Some("write_artifact")
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Skill, SkillWorkflow};

    #[test]
    fn staged_skill_is_bound_to_its_route_and_prepared_headings() {
        let mut extensions = Extensions {
            skills: vec![Skill {
                id: "local:report".into(),
                description: "Fill a report".into(),
                instructions: "EDITOR INSTRUCTIONS".into(),
                workflow: SkillWorkflow::AfterOutline {
                    formats: vec!["docx".into()],
                },
            }],
            selected_skill: Some("local:report".into()),
            ..Extensions::default()
        };
        let mut prompt = String::new();
        let mut tools = Vec::new();
        extensions
            .configure(&mut prompt, &mut tools, false, true)
            .unwrap();
        assert!(prompt.contains("local:report") && !prompt.contains("EDITOR INSTRUCTIONS"));

        let call = |name: &str, arguments: serde_json::Value| ToolCall {
            name: name.into(),
            id: name.into(),
            arguments: arguments.to_string(),
        };
        let route = call(
            TOOL,
            json!({"destination":"file","format":"docx","reason":"Word requested"}),
        );
        let prepare = call(
            skill_workflow::OUTLINE,
            json!({"route_id":"result-1","headings":["Findings"]}),
        );
        let read = call(
            skill_workflow::READ,
            json!({"id":"local:report","route_id":"result-1"}),
        );
        let mut routes = ResultRoutes::default();
        let (receipt, _) = routes.select("first", &route, &extensions, None).unwrap();
        assert!(receipt.contains("after_outline"));
        let reference = call(skill_workflow::READ, json!({"id":"local:report","for_proposal":true}));
        assert!(routes.skill_call("first", &reference, &extensions).is_err());
        extensions.allow_skill_proposals = true;
        let mixed = call(skill_workflow::READ, json!({"id":"local:report","for_proposal":true,"route_id":"result-1"}));
        assert!(routes.skill_call("first", &mixed, &extensions).is_err());
        assert!(routes.skill_call("first", &reference, &extensions).unwrap().contains("EDITOR INSTRUCTIONS"));
        assert!(routes.skill_call("first", &read, &extensions).is_err());
        assert!(
            routes
                .check_writer(
                    "first",
                    Some("result-1"),
                    "report.docx",
                    crate::word_tools::FILL
                )
                .is_err()
        );
        assert!(
            routes
                .skill_call("first", &prepare, &extensions)
                .unwrap()
                .contains("Findings")
        );
        assert!(routes.skill_call("next", &read, &extensions).is_err());
        assert!(
            routes
                .skill_call("first", &read, &extensions)
                .unwrap()
                .contains("EDITOR INSTRUCTIONS")
        );
        assert!(
            routes
                .check_writer(
                    "first",
                    Some("result-1"),
                    "report.docx",
                    crate::word_tools::FILL
                )
                .is_ok()
        );
        assert!(routes.fill_document("result-1", None, vec![]).is_err());
        let paragraphs = routes
            .fill_document("result-1", None, vec!["Known result.".into()])
            .unwrap();
        assert_eq!(
            paragraphs
                .iter()
                .map(|paragraph| paragraph.text.as_str())
                .collect::<Vec<_>>(),
            ["Findings", "Known result."]
        );
        routes.skill_call("first", &prepare, &extensions).unwrap();
        assert!(
            routes
                .check_writer(
                    "first",
                    Some("result-1"),
                    "report.docx",
                    crate::word_tools::FILL
                )
                .is_err()
        );
    }
}

#[test]
fn explicit_chat_cannot_route_to_docs() {
    let mut routes = ResultRoutes::default();
    let call = ToolCall {
        id: "route".into(), name: TOOL.into(),
        arguments: json!({"destination":"artifact","format":"docs","reason":"Search results"}).to_string(),
    };
    assert!(routes.select("weather", &call, &Extensions::default(), Some(OutputChoice::Chat)).is_err());
    assert!(!routes.can_create_document("weather"));
    assert!(routes.select("weather", &call, &Extensions::default(), Some(OutputChoice::Docs)).is_ok());
    assert!(routes.can_create_document("weather"));
}
