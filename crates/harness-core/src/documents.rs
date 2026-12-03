use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::Workspace;

const MAX_BYTES: usize = 512 * 1024;
static WRITES: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub revision: u64,
    pub title: String,
    pub sections: Vec<DocumentSection>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentSection {
    pub heading: String,
    pub body: String,
}

impl Document {
    pub fn outline(title: String, headings: Vec<String>) -> Result<Self, String> {
        let document = Self {
            revision: 1,
            title,
            sections: headings
                .into_iter()
                .map(|heading| DocumentSection {
                    heading,
                    body: String::new(),
                })
                .collect(),
        };
        document.validate()?;
        Ok(document)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        if path.extension().and_then(|ext| ext.to_str()) != Some("docs") {
            return Err("Choose an editable Docs document.".into());
        }
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))
            .map_err(|error| error.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("This document is too large.".into());
        }
        let document: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        document.validate()?;
        Ok(document)
    }

    pub fn markdown(&self) -> String {
        let mut result = format!("# {}\n", self.title);
        for section in &self.sections {
            result.push_str(&format!("\n## {}\n", section.heading));
            if !section.body.trim().is_empty() {
                result.push_str(&format!("\n{}\n", section.body.trim_end()));
            }
        }
        result
    }

    pub fn save_edit(mut self, path: &Path) -> Result<Self, String> {
        self.validate()?;
        let _guard = WRITES.lock().expect("document writes");
        if Document::read(path)?.revision != self.revision {
            return Err("This document changed after it was opened. Copy your edits before reopening the latest version.".into());
        }
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or("Document revision limit reached.")?;
        self.persist(path, false)
    }

    pub(crate) fn create(self, workspace: &Workspace) -> Result<(Self, String), String> {
        let stem: String = self
            .title
            .chars()
            .take(80)
            .map(|character| {
                if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_') {
                    character
                } else {
                    '-'
                }
            })
            .collect();
        let stem = stem.trim_matches(|character| matches!(character, ' ' | '-'));
        let stem = if stem.is_empty() { "Document" } else { stem };
        let parent = workspace
            .harness_directory(&["artifacts"], true)?
            .ok_or("Could not create the document directory.")?;
        let _guard = WRITES.lock().expect("document writes");
        for number in 1..=1_000 {
            let name = if number == 1 {
                format!("{stem}.docs")
            } else {
                format!("{stem} {number}.docs")
            };
            let path = parent.join(&name);
            if path
                .symlink_metadata()
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
            {
                return self.persist(&path, true).map(|document| (document, name));
            }
        }
        Err("Could not find an unused document name.".into())
    }

    fn validate(&self) -> Result<(), String> {
        let valid_heading = |text: &str| {
            !text.trim().is_empty()
                && text.chars().count() <= 160
                && !text.contains(['\n', '\r', '\0'])
        };
        if !valid_heading(&self.title)
            || self.sections.is_empty()
            || self.sections.len() > 24
            || self.sections.iter().any(|section| {
                !valid_heading(&section.heading)
                    || section.body.len() > 48 * 1024
                    || section.body.contains('\0')
            })
        {
            return Err(
                "Use a title, 1–24 short single-line headings, and at most 48 KiB per section."
                    .into(),
            );
        }
        Ok(())
    }

    fn persist(self, path: &Path, create: bool) -> Result<Self, String> {
        let bytes = serde_json::to_vec_pretty(&self).map_err(|error| error.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("This document is too large.".into());
        }
        let parent = path
            .parent()
            .ok_or("The document has no parent directory.")?;
        let mut temp =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        temp.write_all(&bytes).map_err(|error| error.to_string())?;
        if create {
            temp.persist_noclobber(path)
                .map_err(|error| error.to_string())?;
        } else {
            temp.persist(path).map_err(|error| error.to_string())?;
        }
        Ok(self)
    }
}
