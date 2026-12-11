use crate::{Host, ToolCall, ToolSpec, Workspace, tool_result::ToolFailure, workspace};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

pub(crate) const TOOL: &str = "build_web_artifact";
pub const MAX_WEB_ARTIFACT_BYTES: usize = 1024 * 1024;

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Build and open an interactive web app beside the chat. Use for apps with local UI state, forms, games, or interactive prototypes. For static HTML pages use write_artifact.",
        schema: json!({"type":"object","properties":{
            "name":{"type":"string","description":"An unused lowercase slug, for example studio-tasks. Do not include an extension."},
            "source":{"type":"string","description":"One complete React 18 TSX module with a default component export. Use Tailwind utility classes and optional shadcn components imported from @/components/ui/<component>. Use local data and state. No external dependencies, URLs, CSS imports, or network calls."}
        },"required":["name","source"],"additionalProperties":false}),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    name: String,
    source: String,
}

pub(crate) async fn build(
    call: &ToolCall,
    output: &Workspace,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let request: Request =
        serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
    if request.name.is_empty()
        || request.name.len() > 64
        || !request.name.as_bytes()[0].is_ascii_alphanumeric()
        || !request
            .name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || request.source.trim().is_empty()
        || request.source.len() > 64 * 1024
        || request.source.contains('\0')
    {
        return Err("Supply a lowercase app slug and a non-empty TSX source under 64 KiB.".into());
    }
    let name = format!("{}.webapp.html", request.name);
    if output.artifact_file(std::path::Path::new(&name)).is_ok() {
        return Err("An app with this name exists. Use a new slug for the next version.".into());
    }
    let html = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
        result = host.build_web_artifact(&request.source) => result?,
    };
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled());
    }
    output.write_web_artifact(&name, &html, host)?;
    Ok(workspace::publish_output(
        &name,
        format!(".agent-harness/artifacts/{name}"),
        host,
    ))
}
