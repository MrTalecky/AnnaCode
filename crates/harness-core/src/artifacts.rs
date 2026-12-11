use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
};

use walkdir::WalkDir;

use crate::{Event, Host, Workspace};

pub const ARTIFACT_DIRECTORY: &str = ".agent-harness/artifacts";

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactCheckMethod {
    ReadBack,
    ParseJson,
    ParseDocx,
    ParsePdf,
    ParseXlsx,
    ParsePptx,
    ReopenDocument,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactCheckStatus {
    Passed,
    Failed,
    Blocked,
}

impl Workspace {
    fn artifact_directory(&self, create: bool) -> Result<Option<PathBuf>, String> {
        self.harness_directory(&["artifacts"], create)
    }

    pub fn harness_directory(
        &self,
        components: &[&str],
        create: bool,
    ) -> Result<Option<PathBuf>, String> {
        let mut path = self.path().to_path_buf();
        for part in std::iter::once(".agent-harness").chain(components.iter().copied()) {
            let mut parts = Path::new(part).components();
            if !matches!(parts.next(), Some(Component::Normal(_))) || parts.next().is_some() {
                return Err("Invalid project data directory.".into());
            }
            path.push(part);
            if create {
                match fs::create_dir(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.to_string()),
                }
            }
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => {
                    return Err("The project data directory must be a regular directory.".into());
                }
                Err(error) if !create && error.kind() == ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(Some(path))
    }

    pub fn artifacts(&self) -> Result<Vec<PathBuf>, String> {
        let Some(directory) = self.artifact_directory(false)? else {
            return Ok(Vec::new());
        };
        let mut files = Vec::new();
        for entry in WalkDir::new(&directory)
            .follow_root_links(false)
            .min_depth(1)
            .sort_by_file_name()
        {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.file_type().is_file() {
                files.push(
                    entry
                        .path()
                        .strip_prefix(&directory)
                        .map_err(|error| error.to_string())?
                        .to_path_buf(),
                );
            }
        }
        Ok(files)
    }

    pub fn artifact_file(&self, relative: &Path) -> Result<PathBuf, String> {
        if relative.as_os_str().is_empty()
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("Use a path inside the artifact directory.".into());
        }
        let directory = self
            .artifact_directory(false)?
            .ok_or("Artifact directory does not exist.")?;
        let path = directory
            .join(relative)
            .canonicalize()
            .map_err(|error| error.to_string())?;
        if !path.starts_with(&directory) || !path.is_file() {
            return Err("The artifact must be a file inside the artifact directory.".into());
        }
        Ok(path)
    }

    pub(crate) fn write_artifact(
        &self,
        name: &str,
        content: &str,
        host: &impl Host,
    ) -> Result<(), String> {
        validate_text_artifact(name, content)?;
        let method = match Path::new(name).extension().and_then(|ext| ext.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("json") => ArtifactCheckMethod::ParseJson,
            _ => ArtifactCheckMethod::ReadBack,
        };
        self.write_verified_artifact(name, content.as_bytes(), method, host)
    }

    pub(crate) fn write_web_artifact(
        &self, name: &str, content: &str, expected: Option<&str>, host: &impl Host,
    ) -> Result<(), String> {
        if !valid_file_name(name) || !name.ends_with(".webapp.html") || content.is_empty()
            || content.len() > crate::MAX_WEB_ARTIFACT_BYTES
        {
            return Err("Invalid Web Artifacts Builder output.".into());
        }
        let lock_dir = self.harness_directory(&["web-artifact-locks"], true)?
            .ok_or("Could not lock the app.")?;
        let lock = fs::OpenOptions::new().write(true).create(true).truncate(false)
            .open(lock_dir.join(name)).map_err(|error| error.to_string())?;
        lock.try_lock().map_err(|_| "The app is already being updated. Read it again before retrying.")?;
        let Some(expected) = expected else {
            return self.write_verified_artifact(name, content.as_bytes(), ArtifactCheckMethod::ReadBack, host);
        };
        let latest = crate::web_artifact::read_bundle(self, name)?;
        if crate::web_artifact::revision(&latest) != expected {
            return Err("The app changed during the build. Read its source again before retrying.".into());
        }
        self.commit_verified_artifact(name, content.as_bytes(), ArtifactCheckMethod::ReadBack, true, host)
    }

    pub(crate) fn write_docx(
        &self,
        name: &str,
        bytes: &[u8],
        host: &impl Host,
    ) -> Result<(), String> {
        validate_docx_name(name)?;
        self.write_verified_artifact(name, bytes, ArtifactCheckMethod::ParseDocx, host)
    }

    pub fn save_visual_html(&self, name: &str, content: &str) -> Result<(), String> {
        if !name.ends_with(".html") {
            return Err("Saved visuals use HTML.".into());
        }
        validate_text_artifact(name, content)?;
        let bytes = content.as_bytes();
        let (file, destination) = self.stage_artifact(name, bytes)?;
        verify_staged_artifact(&file, bytes, ArtifactCheckMethod::ReadBack)
            .map_err(|(_, error)| error)?;
        file.persist_noclobber(destination).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn write_preview_screenshot(&self, name: &str, png: &[u8]) -> Result<(), String> {
        if !name.starts_with("preview-")
            || !name.ends_with(".png")
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-.".contains(&byte))
            || name.len() > 120
            || png.len() > 8 * 1024 * 1024
            || !png.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Err("Invalid preview screenshot.".into());
        }
        let (file, destination) = self.stage_artifact(name, png)?;
        file.persist_noclobber(destination)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub(crate) fn write_verified_artifact(
        &self,
        name: &str,
        content: &[u8],
        method: ArtifactCheckMethod,
        host: &impl Host,
    ) -> Result<(), String> {
        self.commit_verified_artifact(name, content, method, false, host)
    }

    pub(crate) fn read_binary_artifact(&self, name: &str) -> Result<Vec<u8>, String> {
        if !valid_file_name(name) {
            return Err("Use an exact artifact filename.".into());
        }
        let directory = self.artifact_directory(false)?.ok_or("Artifact directory does not exist.")?;
        let path = directory.join(name);
        let metadata = fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > 32 * 1024 * 1024 {
            return Err("Expected a regular artifact no larger than 32 MiB.".into());
        }
        fs::read(path).map_err(|error| error.to_string())
    }

    pub(crate) fn replace_binary_artifact(
        &self, name: &str, expected: &[u8], content: &[u8],
        method: ArtifactCheckMethod, host: &impl Host,
    ) -> Result<(), String> {
        if !valid_file_name(name) {
            return Err("Use an exact artifact filename.".into());
        }
        let directory = self.harness_directory(&["artifact-locks"], true)?
            .ok_or("Could not lock the artifact.")?;
        let lock = fs::OpenOptions::new().write(true).create(true).truncate(false)
            .open(directory.join(name)).map_err(|error| error.to_string())?;
        lock.try_lock().map_err(|_| "The artifact is already being updated. Read it again before retrying.")?;
        if self.read_binary_artifact(name)? != expected {
            return Err("The artifact changed during the edit. Read it again before retrying.".into());
        }
        self.commit_verified_artifact(name, content, method, true, host)
    }

    fn commit_verified_artifact(
        &self,
        name: &str,
        content: &[u8],
        method: ArtifactCheckMethod,
        replace: bool,
        host: &impl Host,
    ) -> Result<(), String> {
        let (file, destination) = self.stage_artifact(name, content)?;
        if let Err((status, error)) = verify_staged_artifact(&file, content, method) {
            host.emit(Event::ArtifactChecked {
                path: name.into(),
                method,
                status,
                error: Some(error.clone()),
            });
            return Err(format!("File check did not pass for {name}: {error}"));
        }
        if replace {
            file.persist(destination).map_err(|error| error.to_string())?;
        } else {
            file.persist_noclobber(destination).map_err(|error| error.to_string())?;
        }
        host.emit(Event::ArtifactChecked {
            path: name.into(),
            method,
            status: ArtifactCheckStatus::Passed,
            error: None,
        });
        Ok(())
    }

    fn stage_artifact(
        &self,
        name: &str,
        content: &[u8],
    ) -> Result<(tempfile::NamedTempFile, PathBuf), String> {
        let parent = self
            .artifact_directory(true)?
            .ok_or("Could not create artifact directory.")?;
        let mut file =
            tempfile::NamedTempFile::new_in(&parent).map_err(|error| error.to_string())?;
        file.write_all(content).map_err(|error| error.to_string())?;
        Ok((file, parent.join(name)))
    }
}

fn verify_staged_artifact(
    file: &tempfile::NamedTempFile,
    expected: &[u8],
    method: ArtifactCheckMethod,
) -> Result<(), (ArtifactCheckStatus, String)> {
    let mut saved = Vec::new();
    file.reopen()
        .and_then(|file| file.take(expected.len() as u64 + 1).read_to_end(&mut saved))
        .map_err(|error| {
            (ArtifactCheckStatus::Blocked, format!("Could not reopen or read the file: {error}"))
        })?;
    if saved != expected {
        return Err((
            ArtifactCheckStatus::Failed,
            "The file differs from the intended contents.".into(),
        ));
    }
    let parsed = match method {
        ArtifactCheckMethod::ReadBack | ArtifactCheckMethod::ReopenDocument => Ok(()),
        ArtifactCheckMethod::ParseJson => serde_json::from_slice::<serde::de::IgnoredAny>(&saved)
            .map(|_| ())
            .map_err(|error| error.to_string()),
        ArtifactCheckMethod::ParseXlsx => crate::office::reopen_workbook(&saved),
        ArtifactCheckMethod::ParsePptx => crate::office::presentation_text(&saved).and_then(|slides| {
            if slides.iter().any(Vec::is_empty) { Err("A slide did not reopen with readable text.".into()) }
            else { Ok(()) }
        }),
        ArtifactCheckMethod::ParsePdf => crate::pdf_tools::verify(&saved),
        ArtifactCheckMethod::ParseDocx => crate::docx::document_text(&saved).map(|_| ()),
    };
    parsed.map_err(|error| (ArtifactCheckStatus::Failed, error))
}

pub(crate) fn validate_text_artifact(name: &str, content: &str) -> Result<(), String> {
    let path = Path::new(name);
    let allowed_extension = path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(text_format);
    if !valid_file_name(name)
        || !allowed_extension
        || name.to_ascii_lowercase().ends_with(".webapp.html")
        || content.len() > 64 * 1024
        || content.contains('\0')
    {
        return Err(
            "Use a single .md, .txt, .csv, .json or .html file name with UTF-8 content under 64 KiB."
                .into(),
        );
    }
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        && !content.contains(['\n', '\r', '"'])
        && content
            .split_once("\\n")
            .is_some_and(|(first, rest)| first.contains(',') && rest.contains(','))
    {
        return Err("Separate CSV records with actual line breaks. For literal backslash-n text, quote the field.".into());
    }
    Ok(())
}

pub(crate) fn office_method(name: &str) -> Result<ArtifactCheckMethod, String> {
    if !valid_file_name(name) {
        return Err("Supply a single Office filename without a directory.".into());
    }
    match Path::new(name).extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("xlsx") => Ok(ArtifactCheckMethod::ParseXlsx),
        Some("pptx") => Ok(ArtifactCheckMethod::ParsePptx),
        _ => Err("Use an .xlsx or .pptx filename.".into()),
    }
}

pub(crate) fn validate_docx_name(name: &str) -> Result<(), String> {
    if !valid_file_name(name) || !is_docx(Path::new(name)) {
        return Err("Supply a single .docx filename without a directory.".into());
    }
    Ok(())
}

pub(crate) fn is_docx(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
}

pub(crate) fn valid_file_name(name: &str) -> bool {
    Path::new(name).file_name().and_then(|value| value.to_str()) == Some(name)
        && !name.contains(['/', '\\', ':', '\0'])
}

pub(crate) fn text_format(extension: &str) -> bool {
    ["md", "txt", "csv", "json", "html", "htm"]
        .iter()
        .any(|ext| extension.eq_ignore_ascii_case(ext))
}

pub(super) fn encode_csv(rows: Vec<Vec<serde_json::Value>>) -> Result<String, String> {
    if rows.is_empty() || rows.iter().any(Vec::is_empty) {
        return Err("Supply at least one CSV row with at least one cell.".into());
    }
    let mut csv = String::new();
    for row in rows {
        for (index, cell) in row.into_iter().enumerate() {
            if index != 0 {
                csv.push(',');
            }
            let value = match cell {
                serde_json::Value::String(value) => value,
                serde_json::Value::Null => String::new(),
                serde_json::Value::Bool(_) | serde_json::Value::Number(_) => cell.to_string(),
                _ => return Err("CSV cells must be text, numbers, booleans or null.".into()),
            };
            if value.contains([',', '"', '\r', '\n', '\\']) {
                csv.push('"');
                csv.push_str(&value.replace('"', "\"\""));
                csv.push('"');
            } else {
                csv.push_str(&value);
            }
            if csv.len() > 64 * 1024 {
                return Err("CSV content exceeds 64 KiB.".into());
            }
        }
        csv.push('\n');
    }
    Ok(csv)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestHost;

    impl Host for TestHost {
        fn emit(&self, _: Event) {}
        async fn approve(&self, _: crate::Permission) -> bool {
            false
        }
    }

    #[test]
    fn csv_encoding_preserves_rows_and_escapes_cells() {
        let rows = serde_json::from_value(serde_json::json!([
            ["item", "quantity"],
            ["bolt", 3],
            ["a,\"b\"\nc", null],
        ]))
        .unwrap();
        let text = encode_csv(rows).unwrap();
        assert_eq!(text, "item,quantity\nbolt,3\n\"a,\"\"b\"\"\nc\",\n");
        assert!(validate_text_artifact("parts.csv", &text).is_ok());
        assert!(validate_text_artifact("parts.csv", "item,quantity\\nbolt,3").is_err());
    }

    #[test]
    fn catalogs_relative_paths_without_overwriting_or_escaping() {
        let root = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(root.path()).unwrap();
        assert!(workspace.artifacts().unwrap().is_empty());
        validate_text_artifact("brief.md", "# Brief").unwrap();
        assert!(validate_text_artifact("../brief.md", "# Brief").is_err());
        assert!(validate_text_artifact("fake.exe", "data").is_err());

        workspace
            .write_artifact("brief.md", "# Brief", &TestHost)
            .unwrap();
        assert!(workspace.write_artifact("brief.md", "replacement", &TestHost).is_err());
        let brief = workspace.artifact_file(Path::new("brief.md")).unwrap();
        assert_eq!(fs::read_to_string(brief).unwrap(), "# Brief");
        assert!(workspace.artifact_file(Path::new("../brief.md")).is_err());
        assert_eq!(
            workspace.artifacts().unwrap(),
            vec![PathBuf::from("brief.md")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn catalog_and_writer_reject_a_symlinked_artifact_root() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(root.path()).unwrap();
        let directory = workspace.path().join(ARTIFACT_DIRECTORY);
        fs::create_dir(directory.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(outside.path(), directory).unwrap();
        assert!(workspace.artifacts().is_err());
        assert!(workspace.write_artifact("brief.md", "data", &TestHost).is_err());
        assert!(!outside.path().join("brief.md").exists());
    }

    #[test]
    fn verification_rejects_mismatched_bytes_and_damaged_word_packages() {
        let mut staged = tempfile::NamedTempFile::new().unwrap();
        staged.write_all(b"truncated").unwrap();
        assert!(matches!(
            verify_staged_artifact(&staged, b"complete", ArtifactCheckMethod::ReadBack),
            Err((ArtifactCheckStatus::Failed, _))
        ));
        let root = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(root.path()).unwrap();
        assert!(workspace.write_docx("damaged.docx", b"truncated", &TestHost).is_err());
        assert!(workspace.artifacts().unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn verification_is_blocked_if_the_staged_file_cannot_reopen() {
        let staged = tempfile::NamedTempFile::new().unwrap();
        fs::remove_file(staged.path()).unwrap();
        assert!(matches!(
            verify_staged_artifact(&staged, b"", ArtifactCheckMethod::ReadBack),
            Err((ArtifactCheckStatus::Blocked, _))
        ));
    }
}
