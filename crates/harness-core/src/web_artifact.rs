use crate::{Host, Message, ToolCall, ToolSpec, Workspace, tool_result::ToolFailure, workspace};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};
use tokio_util::sync::CancellationToken;

pub(crate) const TOOL: &str = "build_web_artifact";
pub(crate) const READ: &str = "read_web_artifact";
pub const MAX_WEB_ARTIFACT_BYTES: usize = 1024 * 1024;
const MAX_SOURCE_BYTES: usize = 64 * 1024;
const SOURCE_PREFIX: &str = "<!-- annacode-web-source:";

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Build and open an interactive web app beside the chat, or rebuild an existing app in place. For static HTML use write_artifact.",
        schema: json!({"type":"object","properties":{
            "name":{"type":"string","description":"A lowercase app slug such as studio-tasks, without an extension. Keep the existing slug for an edit."},
            "source":{"type":"string","description":"One complete React 18 TSX module with a default component export. Use Tailwind and optional shadcn components from @/components/ui/<component>. Use local data and state. No external dependencies, URLs, CSS imports, or network calls."},
            "revision":{"type":"string","description":"For an edit, the revision returned by read_web_artifact for this slug. Omit only when creating a new app."}
        },"required":["name","source"],"additionalProperties":false}),
    }
}

pub(crate) fn read_spec() -> ToolSpec {
    ToolSpec {
        name: READ,
        description: "Read a chat app's current TSX source and revision before editing it. Omit the name to list available app slugs.",
        schema: json!({"type":"object","properties":{"name":{"type":"string","description":"App slug without .webapp.html"}},"additionalProperties":false}),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    name: String,
    source: String,
    revision: Option<String>,
}

fn artifact_name(slug: &str) -> Result<String, String> {
    if slug.len() > 64
        || !slug
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err("Supply a lowercase app slug without an extension.".into());
    }
    Ok(format!("{slug}.webapp.html"))
}

pub(crate) fn read_bundle(output: &Workspace, name: &str) -> Result<String, String> {
    let path = output.artifact_file(Path::new(name))?;
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut bundle = String::new();
    file.take((MAX_WEB_ARTIFACT_BYTES + 1) as u64)
        .read_to_string(&mut bundle)
        .map_err(|error| error.to_string())?;
    if bundle.len() > MAX_WEB_ARTIFACT_BYTES {
        return Err("The existing application is too large to edit.".into());
    }
    Ok(bundle)
}

pub(crate) fn revision(bundle: &str) -> String {
    format!("{:x}", Sha256::digest(bundle.as_bytes()))
}

pub(crate) fn read(
    call: &ToolCall,
    output: &Workspace,
    history: &[Message],
) -> Result<String, ToolFailure> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadRequest {
        name: Option<String>,
    }

    let request: ReadRequest =
        serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
    let Some(slug) = request.name else {
        let names = output
            .artifacts()?
            .into_iter()
            .filter_map(|path| {
                path.to_str()?
                    .strip_suffix(".webapp.html")
                    .map(str::to_owned)
            })
            .filter(|slug| artifact_name(slug).is_ok())
            .take(100)
            .collect::<Vec<_>>();
        return Ok(json!({"apps":names}).to_string());
    };
    let name = artifact_name(&slug)?;
    let bundle = read_bundle(output, &name)?;
    let source = if let Some((encoded, _)) = bundle
        .strip_prefix(SOURCE_PREFIX)
        .and_then(|value| value.split_once(" -->\n"))
    {
        String::from_utf8(
            STANDARD
                .decode(encoded)
                .map_err(|_| "The saved app source is invalid.")?,
        )
        .map_err(|_| "The saved app source is invalid.")?
    } else {
        legacy_source(history, &slug, &name)
            .ok_or("The source for this older app is unavailable in this chat.")?
    };
    Ok(json!({"name":slug,"revision":revision(&bundle),"source":source}).to_string())
}

fn legacy_source(history: &[Message], slug: &str, name: &str) -> Option<String> {
    let saved = format!("Saved .agent-harness/artifacts/{name} after passing the file check.");
    let mut successful = std::collections::HashSet::new();
    for message in history.iter().rev() {
        match message {
            Message::Tool { id, result } if result.starts_with(&saved) => {
                successful.insert(id.as_str());
            }
            Message::Assistant(reply) => {
                if let Some(request) = reply
                    .calls
                    .iter()
                    .filter(|call| call.name == TOOL && successful.contains(call.id.as_str()))
                    .filter_map(|call| serde_json::from_str::<Request>(&call.arguments).ok())
                    .find(|request| request.name == slug)
                {
                    return Some(request.source);
                }
            }
            _ => {}
        }
    }
    None
}

pub(crate) async fn build(
    call: &ToolCall,
    output: &Workspace,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let request: Request =
        serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
    let name = artifact_name(&request.name)?;
    if request.source.trim().is_empty()
        || request.source.len() > MAX_SOURCE_BYTES
        || request.source.contains('\0')
    {
        return Err("Supply non-empty TSX source under 64 KiB.".into());
    }
    match &request.revision {
        Some(expected) if revision(&read_bundle(output, &name)?) != *expected => {
            return Err(
                "The app changed. Read the current source and revision before rebuilding.".into(),
            );
        }
        None if output.artifact_file(Path::new(&name)).is_ok() => {
            return Err(
                "This app exists. Read its source and pass its revision to update it in place."
                    .into(),
            );
        }
        _ => {}
    }
    let html = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
        result = host.build_web_artifact(&request.source) => result?,
    };
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled());
    }
    if html.trim().is_empty() {
        return Err("The builder produced an empty app.".into());
    }
    // Source and bundle are committed as one file, so a failed update cannot separate them.
    let bundle = format!(
        "{SOURCE_PREFIX}{} -->\n{html}",
        STANDARD.encode(&request.source)
    );
    output.write_web_artifact(&name, &bundle, request.revision.as_deref(), host)?;
    if request.revision.is_some() {
        host.emit(crate::Event::WebArtifactUpdated { path: name.clone() });
        return Ok(format!(
            "Updated {name} in place after passing the file check. The existing preview can reload."
        ));
    }
    Ok(workspace::publish_output(
        &name,
        format!(".agent-harness/artifacts/{name}"),
        host,
    ))
}
