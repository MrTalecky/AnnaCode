use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{
    ArtifactCheckMethod, Host, ToolCall, ToolSpec, Workspace, artifacts::valid_file_name,
    result_route::ResultRoutes, tool_result::ToolFailure, workspace,
};

pub(crate) const WRITE: &str = "write_pdf";

pub(crate) fn available() -> bool {
    cfg!(target_os = "macos") && std::path::Path::new("/usr/sbin/cupsfilter").is_file()
}

pub(crate) fn spec(name: &str) -> Option<ToolSpec> {
    (name == WRITE && available()).then(|| ToolSpec {
        name: WRITE,
        description: "Save a paginated, searchable PDF from plain text. Use a PDF result route. For an explicitly requested revision, pass the exact existing filename and the full revised text.",
        schema: json!({"type":"object","properties":{
            "route_id":{"type":"string"},
            "name":{"type":"string","description":"Exact PDF filename."},
            "text":{"type":"string","description":"Full document text, including its title and paragraph breaks."},
            "replace_existing":{"type":"boolean","description":"True only when updating an explicitly requested existing chat PDF."}
        },"required":["route_id","name","text"],"additionalProperties":false}),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    route_id: String,
    name: String,
    text: String,
    #[serde(default)]
    replace_existing: bool,
}

pub(crate) async fn save(
    call: &ToolCall,
    routes: &mut ResultRoutes,
    input: &str,
    output: &Workspace,
    approval: bool,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let args: Request =
        serde_json::from_str(&call.arguments).map_err(|_| "Invalid PDF request.")?;
    if !valid_file_name(&args.name)
        || args.name.len() > 180
        || !args.name.to_ascii_lowercase().ends_with(".pdf")
        || args.text.trim().is_empty()
        || args.text.len() > 128 * 1024
        || args
            .text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("Supply a .pdf filename and up to 128 KiB of plain text.".into());
    }
    routes.check_writer(input, Some(&args.route_id), &args.name, WRITE)?;
    if approval && args.replace_existing {
        return Err("Same-path PDF updates are available only for saved Chat artifacts.".into());
    }
    let relative =
        workspace::authorize_save(output, &args.name, "", host, cancel, approval).await?;
    let original = args
        .replace_existing
        .then(|| output.read_binary_artifact(&args.name))
        .transpose()?;
    let bytes = render(&args.text, cancel).await?;
    if cancel.is_cancelled() {
        return Err(ToolFailure::canceled());
    }
    let method = ArtifactCheckMethod::ParsePdf;
    if let Some(original) = original {
        output.replace_binary_artifact(&args.name, &original, &bytes, method, host)?;
    } else {
        output.write_verified_artifact(&args.name, &bytes, method, host)?;
    }
    let outcome = Ok(workspace::publish_output(&args.name, relative, host));
    routes.finish_write(Some(&args.route_id), &outcome);
    outcome
}

async fn render(text: &str, cancel: &CancellationToken) -> Result<Vec<u8>, ToolFailure> {
    use std::io::Write;
    let mut source = tempfile::Builder::new()
        .suffix(".txt")
        .tempfile()
        .map_err(|error| error.to_string())?;
    source
        .write_all(text.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut command = tokio::process::Command::new("/usr/sbin/cupsfilter");
    command
        .args(["-i", "text/plain", "-m", "application/pdf"])
        .arg(source.path())
        .env("LANG", "en_US.UTF-8")
        .kill_on_drop(true);
    let result = tokio::select! {
        _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
        result = tokio::time::timeout(std::time::Duration::from_secs(30), command.output()) => result,
    }.map_err(|_| "PDF generation timed out.")?.map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err("The macOS PDF renderer failed.".into());
    }
    Ok(result.stdout)
}

#[cfg(target_os = "macos")]
pub(crate) fn verify(bytes: &[u8]) -> Result<(), String> {
    let doc = lopdf::Document::load_mem(bytes).map_err(|error| error.to_string())?;
    if doc.get_pages().is_empty() {
        return Err("The PDF reopened without pages.".into());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn verify(_: &[u8]) -> Result<(), String> {
    Err("PDF generation is unavailable on this platform.".into())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn macos_renderer_preserves_unicode_text() {
        let bytes = render("Проверка панели\nQA BRAVO", &CancellationToken::new())
            .await
            .unwrap();
        verify(&bytes).unwrap();
        let document = lopdf::Document::load_mem(&bytes).unwrap();
        let text = document.extract_text(&[1]).unwrap();
        assert!(text.contains("Проверка панели"), "{text}");
        assert!(text.contains("QA BRAVO"), "{text}");
    }
}
