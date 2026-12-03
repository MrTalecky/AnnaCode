use crate::{Attachment, AttachmentContent, Message, ToolStatus, tool_result::ToolFailure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

const REFERENCE: &str = "attachment_id";

pub(super) fn compatible(schema: &Map<String, Value>, arg: &str) -> bool {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .is_some_and(|props| {
            !props.contains_key(REFERENCE)
                && props
                    .get(arg)
                    .is_some_and(|field| field["type"] == "string")
        })
}

pub(super) fn expose_reference(schema: &mut Value, arg: &str) {
    let props = schema["properties"]
        .as_object_mut()
        .expect("validated writer schema");
    props.remove(arg);
    props.insert(
        REFERENCE.into(),
        json!({"type":"string","description":"ID of the attached snapshot to copy verbatim."}),
    );
    let mut required = schema["required"].as_array().cloned().unwrap_or_default();
    required.retain(|field| field != arg);
    required.push(json!(REFERENCE));
    schema["required"] = Value::Array(required);
}

fn attachments(messages: &[Message]) -> impl Iterator<Item = &Attachment> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::UserWithFiles { files, .. } => Some(files.as_slice()),
            _ => None,
        })
        .flatten()
        .filter(|file| file.content.is_some())
}

pub(super) fn catalog(messages: &[Message]) -> Value {
    Value::Array(
        attachments(messages)
            .map(|file| json!({"id":file.id,"name":file.name}))
            .collect(),
    )
}

pub(super) struct Transfer<'a> {
    field: &'a str,
    destination: &'a str,
    payload: String,
    pub name: String,
    pub size: usize,
    pub hash: String,
}

impl<'a> Transfer<'a> {
    pub fn prepare(
        messages: &[Message],
        args: &Map<String, Value>,
        field: &'a str,
        destination: &'a str,
    ) -> Result<Self, ToolFailure> {
        if args.contains_key(field) {
            return Err("Pass only the attachment ID in place of binary content.".into());
        }
        let id = args
            .get(REFERENCE)
            .and_then(Value::as_str)
            .ok_or("The binary writer requires attachment_id.")?;
        let source = attachments(messages)
            .find(|file| file.id == id)
            .ok_or("The requested attachment is unavailable in this chat.")?;
        let decoded;
        let bytes = match source.content.as_ref().ok_or("Missing snapshot bytes.")? {
            AttachmentContent::Binary { base64, .. } => {
                decoded = STANDARD
                    .decode(base64.as_bytes())
                    .map_err(|_| "Invalid attachment encoding.")?;
                decoded.as_slice()
            }
            AttachmentContent::Word { bytes, .. } => bytes.as_ref(),
            AttachmentContent::Text(text) => text.as_bytes(),
        };
        Ok(Self {
            field,
            destination,
            payload: STANDARD.encode(bytes),
            name: source.name.clone(),
            size: bytes.len(),
            hash: format!("{:x}", Sha256::digest(bytes)),
        })
    }

    pub fn bind(&mut self, args: &mut Map<String, Value>) {
        args.remove(REFERENCE);
        args.insert(
            self.field.into(),
            Value::String(std::mem::take(&mut self.payload)),
        );
    }

    pub fn verify(&self, receipt: Option<&Value>) -> Result<String, ToolFailure> {
        if let Some(r) = receipt
            && r["destination"].as_str() == Some(self.destination)
            && r["bytes"].as_u64() == Some(self.size as u64)
            && r["sha256"]
                .as_str()
                .is_some_and(|digest| digest.eq_ignore_ascii_case(&self.hash))
        {
            return Ok(json!({"verified":true,"destination":self.destination,"bytes":self.size,"sha256":self.hash}).to_string());
        }
        Err(ToolFailure::new(
            ToolStatus::OutcomeUnknown,
            format!(
                "Write dispatched to {}. The connector's read-back receipt did not confirm the destination, size and SHA-256. Check the saved file before retrying.",
                self.destination
            ),
        ))
    }
}
