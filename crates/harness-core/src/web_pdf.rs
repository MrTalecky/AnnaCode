use crate::{ToolStatus, tool_result::ToolFailure};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Options {
    pub page: Option<u32>,
    pub find: Option<String>,
    pub region: Option<[f64; 4]>,
    #[serde(default)]
    pub ocr: bool,
}

impl Options {
    pub fn validate(&self) -> Result<(), ToolFailure> {
        if self.page == Some(0)
            || self.find.as_ref().is_some_and(|s| {
                s.trim().is_empty() || s.len() > 160 || s.chars().any(char::is_control)
            })
        {
            return Err("Use a positive PDF page and a short literal phrase.".into());
        }
        if let Some([x, y, w, h]) = self.region {
            if x < 0. || y < 0. || w < 0.01 || h < 0.01 || x + w > 1. || y + h > 1. {
                return Err("PDF region is [left,top,width,height] in fractions of the page, minimum size 0.01.".into());
            }
        }
        Ok(())
    }
}

pub async fn extract(
    page: &Url,
    bytes: &[u8],
    options: Option<&Options>,
) -> Result<String, ToolFailure> {
    if !bytes.starts_with(b"%PDF-") || bytes.len() > MAX_BYTES {
        return Err("Expected a PDF up to 32 MiB.".into());
    }
    let default = Options::default();
    let options = options.unwrap_or(&default);
    options.validate()?;
    let mut number = options.page.unwrap_or(1);
    let mut args = json!(options);

    let failure = || {
        ToolFailure::new(
            ToolStatus::Unavailable,
            "Could not read the PDF. Check that the file is unlocked and PDFKit and Vision are available on macOS.",
        )
    };
    if !cfg!(target_os = "macos") {
        return Err(failure());
    }
    let dir = tempfile::tempdir().map_err(|_| failure())?;
    let path = dir.path().join("source.pdf");
    tokio::fs::write(&path, bytes)
        .await
        .map_err(|_| failure())?;
    // No shell. Only the application script is evaluated, all options are JSON argv.
    // Separate processes bound peak memory when searching successive scanned pages.
    let (result, count) = loop {
        args["page"] = json!(number);
        let output = tokio::process::Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", include_str!("web_pdf.js")])
            .arg(&path)
            .arg(args.to_string())
            .kill_on_drop(true)
            .env_clear()
            .output()
            .await
            .map_err(|_| failure())?;
        if !output.status.success() {
            return Err(failure());
        }
        let result: serde_json::Value =
            serde_json::from_slice(&output.stdout).map_err(|_| failure())?;
        let count = result["count"].as_u64().ok_or_else(failure)?;
        if number as u64 > count {
            return Err(
                format!("This PDF has {count} pages. Choose page 1 through {count}.").into(),
            );
        }
        if options.page.is_some()
            || options.find.is_none()
            || options.region.is_some()
            || result["matched"] == true
            || number as u64 >= count.min(4)
        {
            break (result, count);
        }
        number += 1;
    };
    let text = normalize(result["text"].as_str().ok_or_else(failure)?);
    let text = text.trim();
    if text.is_empty() {
        return Err(format!(
            "No text recognized on page {number} of {count}. Try a larger region or another page."
        )
        .into());
    }
    let mut reference = page.clone();
    reference.set_query(None);
    let end = text.floor_char_boundary(text.len().min(16000));
    Ok(json!({"url":reference.as_str(),"content_type":"application/pdf","pdf_page":number,"pages":count,
        "ocr":result["ocr"],"region":result["region"],"matched":result["matched"],
        "content":&text[..end],"truncated":count>1||end<text.len()||result["partial"]==true}).to_string())
}

fn normalize(raw: &str) -> String {
    regex::Regex::new(r"(\p{L})-\n(\p{Ll})")
        .unwrap()
        .replace_all(raw, "$1$2")
        .replace('\n', " ")
}

#[test]
fn preserve_numeric_ranges() {
    assert_eq!(normalize("15-\n20 гра-\nдусов"), "15- 20 градусов");
}
