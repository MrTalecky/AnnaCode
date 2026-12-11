use std::{path::Path, sync::Arc};

use serde::Deserialize;
use serde_json::json;

use crate::{
    Attachment, AttachmentContent, Host, Message, ToolCall, ToolSpec, Workspace, artifacts, docx,
    result_route::ResultRoutes, tool_result::ToolFailure,
};

pub(crate) const WRITE: &str = "write_docx";
pub(crate) const FILL: &str = "fill_document_outline";
pub(crate) const EDIT: &str = "edit_docx";
pub(crate) const READ: &str = "read_docx";

pub(crate) fn write_specs() -> [ToolSpec; 2] {
    let route = json!({"type":"string","description":"The route_id returned by route_result."});
    let name = json!({"type":"string","description":"Output filename ending in .docx."});
    [
        ToolSpec {
            name: WRITE,
            description: "Create a Word DOCX file after choosing a result route. Supply document paragraphs in order.",
            schema: json!({"type":"object","properties":{
                "route_id":route,"name":name,
                "paragraphs":{"type":"array","items":{"type":"object","properties":{
                    "text":{"type":"string"},
                    "style":{"type":"string","enum":["title","heading","subheading","paragraph"]}
                },"required":["text"],"additionalProperties":false}}
            },"required":["route_id","name","paragraphs"],"additionalProperties":false}),
        },
        ToolSpec {
            name: EDIT,
            description: "Edit a saved chat DOCX in place or save an edited copy of an attachment. Use route_result with attachment_edit and docx first.",
            schema: json!({"type":"object","properties":{
                "route_id":route,"name":name,
                "attachment":{"type":"string","description":"ID or exact filename of an attached DOCX."},
                "source_artifact":{"type":"string","description":"Exact DOCX filename already saved in this chat. Name must match. Omit attachment."},
                "edits":{"type":"array","items":{"type":"object","properties":{
                    "before":{"type":"string","description":"Exact existing text within one paragraph. Include surrounding text if the phrase repeats."},
                    "after":{"type":"string","description":"Replacement text including any surrounding text that should stay."}
                },"required":["before","after"],"additionalProperties":false}}
            },"required":["route_id","name","edits"],"additionalProperties":false}),
        },
    ]
}

pub(crate) fn fill_spec() -> ToolSpec {
    ToolSpec {
        name: FILL,
        description: "Fill the prepared document outline and save a DOCX. Pass only the body text for each section in order. The writer inserts the headings.",
        schema: json!({"type":"object","properties":{
            "route_id":{"type":"string"},
            "name":{"type":"string","description":"The .docx filename."},
            "title":{"type":"string","description":"Optional document title, above the section headings."},
            "section_bodies":{"type":"array","description":"One string per prepared heading in the same order. Include the body text only.","items":{"type":"string"}}
        },"required":["route_id","name","section_bodies"],"additionalProperties":false}),
    }
}

pub(crate) fn read_spec() -> ToolSpec {
    ToolSpec {
        name: READ,
        description: "Read text from an attached or saved chat DOCX. Use the returned next_offset to continue.",
        schema: json!({"type":"object","properties":{
            "attachment":{"type":"string","description":"ID or exact filename of an attached DOCX."},
            "source_artifact":{"type":"string","description":"Exact saved chat DOCX filename. Omit attachment."},
            "offset":{"type":"integer","minimum":0,"description":"Character offset. Defaults to zero."}
        },"additionalProperties":false}),
    }
}

pub(crate) fn disclose_attachment_tools(tools: &mut Vec<ToolSpec>, can_edit: bool) {
    if !tools.iter().any(|tool| tool.name == READ) {
        tools.push(read_spec());
    }
    if can_edit && !tools.iter().any(|tool| tool.name == EDIT) {
        let [_, edit] = write_specs();
        tools.push(edit);
    }
}

pub(crate) struct WordOutput {
    pub(crate) name: String,
    pub(crate) route_id: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) excerpt: String,
    pub(crate) original: Option<Arc<[u8]>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteRequest {
    route_id: String,
    name: String,
    paragraphs: Vec<docx::Paragraph>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FillRequest {
    route_id: String,
    name: String,
    title: Option<String>,
    section_bodies: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditRequest {
    route_id: String,
    name: String,
    attachment: Option<String>,
    source_artifact: Option<String>,
    edits: Vec<docx::Replacement>,
}

pub(crate) async fn prepare(
    call: &ToolCall,
    routes: &ResultRoutes,
    input: &str,
    messages: &[Message],
    output: Option<&Workspace>,
    host: &impl Host,
) -> Result<WordOutput, ToolFailure> {
    if call.name == WRITE {
        let args: WriteRequest = parse(call)?;
        artifacts::validate_docx_name(&args.name)?;
        routes.check_writer(input, Some(&args.route_id), &args.name, WRITE)?;
        return job(move || {
            let bytes = docx::create(&args.paragraphs)?;
            word_output(args.name, args.route_id, bytes)
        })
        .await;
    }
    if call.name == FILL {
        let args: FillRequest = parse(call)?;
        artifacts::validate_docx_name(&args.name)?;
        routes.check_writer(input, Some(&args.route_id), &args.name, FILL)?;
        let paragraphs = routes.fill_document(&args.route_id, args.title, args.section_bodies)?;
        return job(move || {
            let bytes = docx::create(&paragraphs)?;
            word_output(args.name, args.route_id, bytes)
        })
        .await;
    }
    let args: EditRequest = parse(call)?;
    artifacts::validate_docx_name(&args.name)?;
    routes.check_writer(input, Some(&args.route_id), &args.name, EDIT)?;
    if args.source_artifact.as_ref().is_some_and(|source| source != &args.name) {
        return Err("Use the same name when updating a saved chat DOCX.".into());
    }
    let (source, _, in_place) = source_bytes(args.attachment, args.source_artifact, messages, output, host).await?;
    job(move || {
        let bytes = docx::edit(&source, &args.edits)?;
        let mut document = word_output(args.name, args.route_id, bytes)?;
        if in_place {
            document.original = Some(source);
        }
        Ok(document)
    })
    .await
}

pub(crate) async fn read(
    call: &ToolCall,
    messages: &[Message],
    output: Option<&Workspace>,
    host: &impl Host,
) -> Result<String, ToolFailure> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadRequest {
        attachment: Option<String>,
        source_artifact: Option<String>,
        #[serde(default)]
        offset: usize,
    }
    let args: ReadRequest = parse(call)?;
    let (bytes, name, _) = source_bytes(args.attachment, args.source_artifact, messages, output, host).await?;
    job(move || {
        let document = docx::document_text(&bytes)?;
        let mut chars = document.chars().skip(args.offset);
        const PAGE: usize = 6_000;
        let text: String = chars.by_ref().take(PAGE).collect();
        let next_offset = chars.next().map(|_| args.offset + PAGE);
        Ok(json!({"name":name,"text":text,"next_offset":next_offset}).to_string())
    })
    .await
}

pub(crate) fn is_word(file: &Attachment) -> bool {
    artifacts::is_docx(Path::new(&file.name))
}

pub(crate) fn catalog(output: &Workspace) -> Vec<String> {
    output.artifacts().unwrap_or_default().into_iter()
        .filter_map(|path| path.into_os_string().into_string().ok())
        .filter(|name| artifacts::validate_docx_name(name).is_ok())
        .take(64)
        .collect()
}

async fn source_bytes(
    attached: Option<String>,
    saved: Option<String>,
    messages: &[Message],
    output: Option<&Workspace>,
    host: &impl Host,
) -> Result<(Arc<[u8]>, String, bool), ToolFailure> {
    match (attached, saved) {
        (Some(key), None) => attachment(&key, messages, host).await.map(|(bytes, name)| (bytes, name, false)),
        (None, Some(name)) => {
            artifacts::validate_docx_name(&name)?;
            let workspace = output.ok_or("Saved chat artifacts are unavailable in this turn.")?;
            let bytes = workspace.read_binary_artifact(&name)?;
            Ok((bytes.into(), name, true))
        }
        _ => Err("Supply exactly one of attachment or source_artifact.".into()),
    }
}

async fn attachment(
    key: &str,
    messages: &[Message],
    host: &impl Host,
) -> Result<(Arc<[u8]>, String), ToolFailure> {
    let file = find_attachment(key, messages)?;
    if let Some(AttachmentContent::Word { bytes, .. }) = &file.content {
        return Ok((bytes.clone(), file.name.clone()));
    }
    let loaded = host.word_attachment(&file.id).await?;
    if let Some(AttachmentContent::Word { bytes, .. }) = loaded.content {
        return Ok((bytes, file.name.clone()));
    }
    Err("This Word attachment is unavailable.".into())
}

fn find_attachment<'a>(key: &str, messages: &'a [Message]) -> Result<&'a Attachment, ToolFailure> {
    let files = messages
        .iter()
        .rev()
        .filter_map(|message| match message {
            Message::UserWithFiles { files, .. } => Some(files.as_slice()),
            _ => None,
        })
        .flatten()
        .filter(|file| is_word(file));
    if let Some(file) = files.clone().find(|file| file.id == key) {
        return Ok(file);
    }
    let mut names = files.filter(|file| file.name == key);
    let file = names.next().ok_or("Select a DOCX attached to this chat by ID or exact filename.")?;
    if names.any(|other| other.id != file.id) {
        return Err("Several Word attachments have that name. Use the exact attachment ID.".into());
    }
    Ok(file)
}

fn word_output(name: String, route_id: String, bytes: Vec<u8>) -> Result<WordOutput, String> {
    let excerpt = docx::attachment_excerpt(&bytes)?;
    Ok(WordOutput {
        name,
        route_id,
        bytes,
        excerpt,
        original: None,
    })
}

fn parse<T: for<'de> Deserialize<'de>>(call: &ToolCall) -> Result<T, ToolFailure> {
    serde_json::from_str(&call.arguments).map_err(|error| error.to_string().into())
}

async fn job<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, ToolFailure> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
        .map_err(ToolFailure::from)
}
