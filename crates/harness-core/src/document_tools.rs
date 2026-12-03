use std::{collections::HashMap, path::Path};

use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{
    ArtifactCheckMethod, ArtifactCheckStatus, Event, Host, Permission, ToolCall, ToolSpec,
    Workspace,
    documents::Document,
    result_route::ResultRoutes,
    tool_result::{ToolFailure, request_approval},
};

pub(crate) const CREATE: &str = "create_document";
pub(crate) const WRITE: &str = "write_document_section";
pub(crate) const VERIFY: &str = "verify_document";

pub(crate) fn requests_editable_document(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    [
        "create an editable document",
        "make an editable document",
        "create an editable report",
        "создай редактируемый документ",
        "сделай редактируемый документ",
        "подготовь редактируемый документ",
    ]
    .iter()
    .any(|phrase| prompt.contains(phrase))
}

pub(crate) fn specs() -> [ToolSpec; 3] {
    [
        ToolSpec {
            name: CREATE,
            description: "Save a new editable Docs outline. Use route_result with artifact and format docs first. Provide only a title and ordered headings.",
            schema: json!({"type":"object","properties":{
                "route_id":{"type":"string"},
                "title":{"type":"string"},
                "headings":{"type":"array","description":"Section headings only. Use headings specified by the user. The document title is a separate field.","items":{"type":"string"},"minItems":1,"maxItems":24},
                "outline_only":{"type":"boolean","description":"True only when the user explicitly wants an empty outline."}
            },"required":["route_id","title","headings"],"additionalProperties":false}),
        },
        ToolSpec {
            name: WRITE,
            description: "Fill the next section of a saved Docs outline. Pass its section number and body in Markdown. The heading is already saved.",
            schema: json!({"type":"object","properties":{
                "route_id":{"type":"string"},
                "section":{"type":"integer","minimum":1,"description":"Section number (starting at 1)."},
                "body":{"type":"string","minLength":1}
            },"required":["route_id","section","body"],"additionalProperties":false}),
        },
        ToolSpec {
            name: VERIFY,
            description: "Retry reopening and checking the saved Docs file if its automatic check was unsuccessful.",
            schema: json!({"type":"object","properties":{
                "route_id":{"type":"string"}
            },"required":["route_id"],"additionalProperties":false}),
        },
    ]
}

#[derive(Default)]
pub(crate) struct DocumentTurns(HashMap<String, Draft>);

struct Draft {
    input: String,
    name: String,
    document: Document,
    outline_only: bool,
    completed: bool,
}

impl Draft {
    fn next_section(&self) -> Option<usize> {
        if self.outline_only {
            return None;
        }
        self.document
            .sections
            .iter()
            .position(|section| section.body.is_empty())
            .map(|index| index + 1)
    }

    fn next_heading(&self) -> Option<&str> {
        self.next_section()
            .map(|number| self.document.sections[number - 1].heading.as_str())
    }

    fn verify(&mut self, workspace: &Workspace, host: &impl Host) -> Result<String, ToolFailure> {
        let outcome = workspace
            .artifact_file(Path::new(&self.name))
            .and_then(|path| Document::read(&path))
            .map_err(|error| (ArtifactCheckStatus::Blocked, error))
            .and_then(|reopened| {
                if reopened != self.document {
                    return Err((
                        ArtifactCheckStatus::Failed,
                        "The reopened document has changed since the last write.".into(),
                    ));
                }
                if let Some(section) = self.next_section() {
                    return Err((
                        ArtifactCheckStatus::Failed,
                        format!("Section {section} is still empty."),
                    ));
                }
                Ok(())
            });
        let (status, error) = match &outcome {
            Ok(()) => (ArtifactCheckStatus::Passed, None),
            Err((status, error)) => (*status, Some(error.clone())),
        };
        host.emit(Event::ArtifactChecked {
            path: self.name.clone(),
            method: ArtifactCheckMethod::ReopenDocument,
            status,
            error,
        });
        outcome.map_err(|(_, error)| error)?;
        self.completed = true;
        Ok(format!(
            "Reopened and verified {} ({} sections, revision {}).",
            self.name,
            self.document.sections.len(),
            self.document.revision
        ))
    }

    fn verify_if_complete(
        &mut self,
        workspace: &Workspace,
        host: &impl Host,
    ) -> Result<Option<String>, ToolFailure> {
        if self.next_section().is_none() {
            return self.verify(workspace, host).map(Some);
        }
        Ok(None)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    route_id: String,
    title: String,
    headings: Vec<String>,
    #[serde(default)]
    outline_only: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    route_id: String,
    section: usize,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verify {
    route_id: String,
}

impl DocumentTurns {
    pub(crate) fn handles(name: &str) -> bool {
        matches!(name, CREATE | WRITE | VERIFY)
    }

    pub(crate) fn disclose(&self, input: &str, can_create: bool, tools: &mut Vec<ToolSpec>) {
        tools.retain(|tool| !Self::handles(tool.name));
        let active = self
            .0
            .values()
            .filter(|draft| draft.input == input && !draft.completed);
        let [create, write, verify] = specs();
        if can_create {
            tools.push(create);
        }
        if active.clone().any(|draft| draft.next_section().is_some()) {
            tools.push(write);
        }
        if active.count() > 0 {
            tools.push(verify);
        }
    }

    pub(crate) fn pending(&self, input: &str) -> Option<String> {
        let mut steps = self
            .0
            .iter()
            .filter(|(_, draft)| draft.input == input && !draft.completed)
            .map(|(id, draft)| match draft.next_section() {
                Some(section) => {
                    format!("{id} — Call write_document_section for section {section} ({}), using the body text only.", draft.document.sections[section - 1].heading)
                }
                None => format!("{id} — Call verify_document to reopen the saved document."),
            })
            .collect::<Vec<_>>();
        steps.sort();
        (!steps.is_empty()).then(|| steps.join(" "))
    }

    pub(crate) async fn execute(
        &mut self,
        call: &ToolCall,
        input: &str,
        routes: &mut ResultRoutes,
        workspace: &Workspace,
        needs_approval: bool,
        host: &impl Host,
        cancel: &CancellationToken,
    ) -> Result<String, ToolFailure> {
        if cancel.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        match call.name.as_str() {
            CREATE => {
                let args: Create = parse(call)?;
                routes.check_writer(input, Some(&args.route_id), "document.docs", CREATE)?;
                if self.0.contains_key(&args.route_id) {
                    return Err("This route already has a saved outline.".into());
                }
                let document = Document::outline(args.title, args.headings)?;
                if needs_approval {
                    if let Err(error) = request_approval(
                        host,
                        cancel,
                        Permission {
                            title: if args.outline_only {
                                "Create a document outline"
                            } else {
                                "Create and fill a document"
                            }
                            .into(),
                            details: format!(
                                "{}\n\n{}",
                                workspace.path().join(crate::ARTIFACT_DIRECTORY).display(),
                                document.markdown()
                            ),
                        },
                    )
                    .await
                    {
                        let result = Err(error);
                        routes.finish_write(Some(&args.route_id), &result);
                        return result;
                    }
                }
                if cancel.is_cancelled() {
                    return Err(ToolFailure::canceled());
                }
                let (document, name) = document.create(workspace)?;
                let mut draft = Draft {
                    input: input.into(),
                    name,
                    document,
                    outline_only: args.outline_only,
                    completed: false,
                };
                routes.finish_write(Some(&args.route_id), &Ok(String::new()));
                host.emit(Event::ArtifactAvailable {
                    path: draft.name.clone(),
                });
                let result = draft.verify_if_complete(workspace, host).map(|verification| json!({
                    "route_id":args.route_id,
                    "file":draft.name,
                    "sections":draft.document.sections.iter().map(|section| &section.heading).collect::<Vec<_>>(),
                    "next_section":draft.next_section(),
                    "next_heading":draft.next_heading(),
                    "verification":verification
                }).to_string());
                self.0.insert(args.route_id, draft);
                result
            }
            WRITE => {
                let args: Write = parse(call)?;
                let draft = self.active(&args.route_id, input)?;
                let next = draft
                    .next_section()
                    .ok_or("The outline needs only verification.")?;
                if args.section != next || args.body.trim().is_empty() {
                    return Err(format!("Supply the body for section {next}.").into());
                }
                let path = workspace.artifact_file(Path::new(&draft.name))?;
                let mut document = draft.document.clone();
                document.sections[next - 1].body = args.body;
                draft.document = document.save_edit(&path)?;
                host.emit(Event::DocumentUpdated {
                    path: draft.name.clone(),
                });
                let verification = draft.verify_if_complete(workspace, host)?;
                Ok(json!({
                    "route_id":args.route_id,"saved_section":next,
                    "next_section":draft.next_section(),"next_heading":draft.next_heading(),"verification":verification
                }).to_string())
            }
            VERIFY => {
                let args: Verify = parse(call)?;
                self.active(&args.route_id, input)?.verify(workspace, host)
            }
            _ => Err("Unknown document tool.".into()),
        }
    }

    fn active(&mut self, id: &str, input: &str) -> Result<&mut Draft, ToolFailure> {
        self.0
            .get_mut(id)
            .filter(|draft| draft.input == input && !draft.completed)
            .ok_or_else(|| "Create a document outline for the current request first.".into())
    }
}

fn parse<T: for<'de> Deserialize<'de>>(call: &ToolCall) -> Result<T, ToolFailure> {
    serde_json::from_str(&call.arguments)
        .map_err(|error| format!("Invalid document arguments: {error}").into())
}
