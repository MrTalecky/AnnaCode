use std::{
    io::{Cursor, Read, Write},
    ops::Range,
};

use quick_xml::{
    NsReader, Writer,
    escape::unescape,
    events::{BytesStart, BytesText, Event},
    name::ResolveResult,
};
use serde::Deserialize;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const DOCUMENT: &str = "word/document.xml";
const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const STRICT_WORD_NS: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const XML_LIMIT: u64 = 2 * 1024 * 1024;
const FILE_LIMIT: usize = 8 * 1024 * 1024;
const MAX_EDITS: usize = 16;
const TEXT_LIMIT: usize = 64 * 1024;

const CONTENT_TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOCUMENT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
const STYLES: &str = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="48"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="180" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style>
</w:styles>"#;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ParagraphStyle {
    #[default]
    Paragraph,
    Title,
    Heading,
    Subheading,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Paragraph {
    #[serde(default)]
    pub(crate) style: ParagraphStyle,
    pub(crate) text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Replacement {
    pub(crate) before: String,
    pub(crate) after: String,
}

pub(crate) fn create(paragraphs: &[Paragraph]) -> Result<Vec<u8>, String> {
    if paragraphs.is_empty()
        || paragraphs.len() > 400
        || paragraphs.iter().map(|p| p.text.len()).sum::<usize>() > TEXT_LIMIT
        || paragraphs.iter().all(|p| p.text.trim().is_empty())
        || paragraphs.iter().any(|p| !xml_text(&p.text))
    {
        return Err("Supply up to 400 DOCX paragraphs with at most 64 KiB of text.".into());
    }

    let mut document = String::from(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    for (index, paragraph) in paragraphs.iter().enumerate() {
        // The outline and title can name the same opening section.
        if index == 1
            && matches!(paragraphs[0].style, ParagraphStyle::Title)
            && matches!(paragraph.style, ParagraphStyle::Heading)
            && paragraph
                .text
                .split_whitespace()
                .eq(paragraphs[0].text.split_whitespace())
        {
            continue;
        }
        let style = match paragraph.style {
            ParagraphStyle::Paragraph => "Normal",
            ParagraphStyle::Title => "Title",
            ParagraphStyle::Heading => "Heading1",
            ParagraphStyle::Subheading => "Heading2",
        };
        document.push_str(&format!(
            r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r>"#
        ));
        let text = paragraph.text.replace("\r\n", "\n").replace('\r', "\n");
        for (index, line) in text.split('\n').enumerate() {
            if index != 0 {
                document.push_str("<w:br/>");
            }
            for (index, part) in line.split('\t').enumerate() {
                if index != 0 {
                    document.push_str("<w:tab/>");
                }
                document.push_str(r#"<w:t xml:space="preserve">"#);
                document.push_str(&quick_xml::escape::escape(part));
                document.push_str("</w:t>");
            }
        }
        document.push_str("</w:r></w:p>");
    }
    document.push_str(r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#);

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, xml) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/styles.xml", STYLES),
        (DOCUMENT, &document),
    ] {
        add_xml(&mut archive, name, xml)?;
    }
    Ok(archive
        .finish()
        .map_err(|error| error.to_string())?
        .into_inner())
}

fn add_xml(archive: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, xml: &str) -> Result<(), String> {
    archive
        .start_file(name, SimpleFileOptions::default())
        .map_err(|error| error.to_string())?;
    archive
        .write_all(xml.as_bytes())
        .map_err(|error| error.to_string())
}

pub fn attachment_excerpt(bytes: &[u8]) -> Result<String, String> {
    let mut text = document_text(bytes)?;
    let limit = text.floor_char_boundary(6 * 1024);
    if limit < text.len() {
        text.truncate(limit);
        text.push_str("\n[Document text shortened]");
    }
    Ok(text)
}

pub(crate) fn document_text(bytes: &[u8]) -> Result<String, String> {
    let mut archive = open(bytes)?;
    let xml = document_xml(&mut archive)?;
    let mut excerpt = String::new();
    for group in text_runs(&xml)? {
        if !excerpt.is_empty() {
            excerpt.push('\n');
        }
        for run in group {
            excerpt.push_str(&run.text);
        }
    }
    Ok(excerpt)
}

pub(crate) fn edit(bytes: &[u8], edits: &[Replacement]) -> Result<Vec<u8>, String> {
    if edits.is_empty()
        || edits.len() > MAX_EDITS
        || edits.iter().any(|edit| {
            edit.before.trim().is_empty()
                || edit.before == edit.after
                || edit.before.len() + edit.after.len() > TEXT_LIMIT
                || edit.before.contains(['\n', '\r', '\t'])
                || edit.after.contains(['\n', '\r', '\t'])
                || !xml_text(&edit.after)
        })
    {
        return Err(
            "Supply up to 16 exact, changed text replacements within Word paragraphs.".into(),
        );
    }
    let mut source = open(bytes)?;
    let document_index = source
        .index_for_name(DOCUMENT)
        .ok_or("Missing Word document body.")?;
    let mut xml = document_xml(&mut source)?;
    for change in edits {
        xml = replaced(&xml, change)?;
        if xml.len() as u64 > XML_LIMIT {
            return Err("The edited Word document body exceeds 2 MiB.".into());
        }
    }
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        if index == document_index {
            add_xml(&mut output, DOCUMENT, &xml)?;
        } else {
            let part = source
                .by_index_raw(index)
                .map_err(|error| error.to_string())?;
            output
                .raw_copy_file(part)
                .map_err(|error| error.to_string())?;
        }
    }
    let output = output
        .finish()
        .map_err(|error| error.to_string())?
        .into_inner();
    if output.len() > FILE_LIMIT {
        return Err("The edited Word document exceeds 8 MiB.".into());
    }
    Ok(output)
}

fn open(bytes: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, String> {
    if bytes.len() > FILE_LIMIT {
        return Err("Word documents can be up to 8 MiB.".into());
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Invalid DOCX archive.")?;
    if archive.len() > 2048 {
        return Err("This Word document contains too many package parts.".into());
    }
    let types = read_xml(&mut archive, "[Content_Types].xml", 128 * 1024)?;
    if !types.contains(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    ) {
        return Err("Select a standard Word DOCX document.".into());
    }
    Ok(archive)
}

fn document_xml(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<String, String> {
    read_xml(archive, DOCUMENT, XML_LIMIT)
}

fn read_xml(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: u64,
) -> Result<String, String> {
    let part = archive
        .by_name(name)
        .map_err(|_| format!("Missing or unreadable DOCX part {name}."))?;
    if part.size() > limit {
        return Err(format!("The DOCX part {name} is too large."));
    }
    let mut xml = String::new();
    part.take(limit + 1)
        .read_to_string(&mut xml)
        .map_err(|_| format!("Cannot read UTF-8 DOCX part {name}."))?;
    if xml.len() as u64 > limit {
        return Err(format!("The DOCX part {name} is too large."));
    }
    Ok(xml)
}

struct TextRun<'a> {
    tag: BytesStart<'a>,
    xml: Range<usize>,
    text: String,
}

fn text_runs(xml: &str) -> Result<Vec<Vec<TextRun<'_>>>, String> {
    let mut reader = NsReader::from_str(xml);
    let mut groups = Vec::new();
    let mut group = Vec::new();
    let mut open_run: Option<(BytesStart<'_>, usize, usize)> = None;
    let mut body = false;
    let mut saw_body = false;
    let mut paragraph_depth = 0_usize;
    let mut skipped = 0_usize;
    loop {
        let start = reader.buffer_position() as usize;
        let (resolved, event) = reader
            .read_resolved_event()
            .map_err(|error| error.to_string())?;
        let word = matches!(resolved, ResolveResult::Bound(ns) if ns.0 == WORD_NS || ns.0 == STRICT_WORD_NS);
        let end = reader.buffer_position() as usize;
        if skipped != 0 {
            match event {
                Event::Start(_) => skipped += 1,
                Event::End(_) => skipped -= 1,
                Event::Eof => return Err("Incomplete markup in the Word document.".into()),
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(tag) if word => match tag.local_name().as_ref() {
                "body" => {
                    body = true;
                    saw_body = true;
                }
                "p" if body => {
                    finish_group(&mut group, &mut groups);
                    paragraph_depth += 1;
                }
                "t" if paragraph_depth != 0 => open_run = Some((tag, start, end)),
                "drawing" | "pict" | "del" | "ins" | "fldSimple" | "moveFrom" | "moveTo"
                    if paragraph_depth != 0 =>
                {
                    finish_group(&mut group, &mut groups);
                    skipped = 1;
                }
                _ => {}
            },
            Event::Empty(tag)
                if word
                    && matches!(
                        tag.local_name().as_ref(),
                        "tab" | "br" | "cr" | "fldChar" | "sym" | "noBreakHyphen" | "softHyphen"
                    ) =>
            {
                finish_group(&mut group, &mut groups);
            }
            Event::End(tag) if word => match tag.local_name().as_ref() {
                "t" => {
                    let Some((tag, open, content)) = open_run.take() else {
                        continue;
                    };
                    let text = unescape(&xml[content..start])
                        .map_err(|error| error.to_string())?
                        .into_owned();
                    if !text.is_empty() {
                        group.push(TextRun {
                            tag,
                            xml: open..end,
                            text,
                        });
                    }
                }
                "p" => {
                    finish_group(&mut group, &mut groups);
                    paragraph_depth = paragraph_depth.saturating_sub(1);
                }
                "body" => body = false,
                _ => {}
            },
            Event::DocType(_) => return Err("Unsupported document type in DOCX XML.".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !saw_body || body || open_run.is_some() {
        return Err("Missing or incomplete Word document body.".into());
    }
    Ok(groups)
}

fn finish_group<'a>(group: &mut Vec<TextRun<'a>>, groups: &mut Vec<Vec<TextRun<'a>>>) {
    if !group.is_empty() {
        groups.push(std::mem::take(group));
    }
}

fn replaced(xml: &str, change: &Replacement) -> Result<String, String> {
    let mut matched = None;
    for group in text_runs(xml)? {
        let paragraph: String = group.iter().map(|run| run.text.as_str()).collect();
        if let Some(start) = paragraph.find(&change.before) {
            let next = start
                + change
                    .before
                    .chars()
                    .next()
                    .expect("nonempty match")
                    .len_utf8();
            if matched.is_some() || paragraph[next..].contains(&change.before) {
                return Err("The text occurs more than once. Include surrounding text to select the intended occurrence.".into());
            }
            matched = Some((group, start..start + change.before.len()));
        }
    }
    let (runs, matched_span) =
        matched.ok_or("The exact text was not found in an editable Word paragraph.")?;
    let prefix = change
        .before
        .chars()
        .zip(change.after.chars())
        .take_while(|(left, right)| left == right)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    let suffix = change.before[prefix..]
        .chars()
        .rev()
        .zip(change.after[prefix..].chars().rev())
        .take_while(|(left, right)| left == right)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    let target = matched_span.start + prefix..matched_span.end - suffix;
    let replacement = &change.after[prefix..change.after.len() - suffix];
    let mut output = Vec::with_capacity(xml.len());
    let mut cursor = 0;
    let mut offset = 0;
    for run in runs {
        let end = offset + run.text.len();
        let insertion = target.is_empty()
            && (offset < target.start && target.start <= end || target.start == 0 && offset == 0);
        if insertion || (offset < target.end && end > target.start) {
            let start_in_run = target.start.saturating_sub(offset);
            let end_in_run = (target.end - offset).min(run.text.len());
            let mut value = run.text[..start_in_run].to_owned();
            if offset <= target.start {
                value.push_str(replacement);
            }
            value.push_str(&run.text[end_in_run..]);
            output.extend_from_slice(&xml.as_bytes()[cursor..run.xml.start]);
            write_text_run(&mut output, run.tag, &value)?;
            cursor = run.xml.end;
        }
        offset = end;
    }
    output.extend_from_slice(&xml.as_bytes()[cursor..]);
    String::from_utf8(output).map_err(|error| error.to_string())
}

fn write_text_run(
    output: &mut Vec<u8>,
    mut tag: BytesStart<'_>,
    value: &str,
) -> Result<(), String> {
    if value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace) {
        let original = tag.clone();
        let attributes = original
            .attributes()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        tag.clear_attributes();
        tag.extend_attributes(
            attributes
                .into_iter()
                .filter(|attribute| attribute.key.as_ref() != "xml:space"),
        );
        tag.push_attribute(("xml:space", "preserve"));
    }
    let end = tag.to_end().into_owned();
    let mut writer = Writer::new(output);
    writer
        .write_event(Event::Start(tag))
        .map_err(|error| error.to_string())?;
    writer
        .write_event(Event::Text(BytesText::new(value)))
        .map_err(|error| error.to_string())?;
    writer
        .write_event(Event::End(end))
        .map_err(|error| error.to_string())
}

fn xml_text(text: &str) -> bool {
    text.chars().all(|ch| matches!(ch, '\t' | '\r' | '\n' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_creation_and_edit_preserve_other_parts_and_split_run_formatting() {
        let created = create(&[
            Paragraph {
                style: ParagraphStyle::Title,
                text: "Summary & outlook".into(),
            },
            Paragraph {
                style: ParagraphStyle::Heading,
                text: "Status".into(),
            },
            Paragraph {
                style: ParagraphStyle::Paragraph,
                text: "The old date stands.".into(),
            },
        ])
        .unwrap();
        let mut archive = open(&created).unwrap();
        let xml = document_xml(&mut archive).unwrap();
        assert!(xml.contains(r#"<w:pStyle w:val="Heading1"/>"#));
        assert_eq!(
            attachment_excerpt(&created).unwrap(),
            "Summary & outlook\nStatus\nThe old date stands."
        );

        let xml = xml.replace(
            r#"<w:r><w:t xml:space="preserve">The old date stands.</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:b/></w:rPr><w:t>The old</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve"> date stands.</w:t></w:r>"#,
        );
        let mut imported = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let part = archive.by_index_raw(index).unwrap();
            if part.name().unwrap() == DOCUMENT {
                add_xml(&mut imported, DOCUMENT, &xml).unwrap();
            } else {
                imported.raw_copy_file(part).unwrap();
            }
        }
        let original = imported.finish().unwrap().into_inner();
        let revised = edit(
            &original,
            &[Replacement {
                before: "The old date stands.".into(),
                after: "The new & confirmed date stands.".into(),
            }],
        )
        .unwrap();
        assert_eq!(
            attachment_excerpt(&revised).unwrap(),
            "Summary & outlook\nStatus\nThe new & confirmed date stands."
        );
        assert_eq!(
            attachment_excerpt(&original).unwrap(),
            "Summary & outlook\nStatus\nThe old date stands."
        );
        let mut output = open(&revised).unwrap();
        let revised_xml = document_xml(&mut output).unwrap();
        assert!(revised_xml.contains(r#"<w:rPr><w:b/></w:rPr><w:t>The new &amp; confirmed</w:t>"#));
        assert!(
            revised_xml
                .contains(r#"<w:rPr><w:i/></w:rPr><w:t xml:space="preserve"> date stands.</w:t>"#)
        );
        assert_eq!(
            read_xml(&mut output, "word/styles.xml", XML_LIMIT).unwrap(),
            STYLES
        );
        assert_eq!(
            read_xml(&mut output, "_rels/.rels", XML_LIMIT).unwrap(),
            ROOT_RELS
        );
    }

    #[test]
    fn ambiguous_and_cross_paragraph_changes_leave_the_source_intact() {
        let paragraphs = ["repeat repeat", "end here", "begin there"].map(|text| Paragraph {
            style: ParagraphStyle::Paragraph,
            text: text.into(),
        });
        let original = create(&paragraphs).unwrap();
        for before in ["repeat", "herebegin", "absent"] {
            assert!(
                edit(
                    &original,
                    &[Replacement {
                        before: before.into(),
                        after: "change".into()
                    }]
                )
                .is_err()
            );
        }
        assert_eq!(
            attachment_excerpt(&original).unwrap(),
            "repeat repeat\nend here\nbegin there"
        );
    }

    #[test]
    fn keeps_title_body_and_later_headings_when_opening_heading_repeats_title() {
        let paragraphs = [
            Paragraph {
                style: ParagraphStyle::Title,
                text: "Проверка панели".into(),
            },
            Paragraph {
                style: ParagraphStyle::Heading,
                text: "Проверка  панели".into(),
            },
            Paragraph {
                style: ParagraphStyle::Paragraph,
                text: "QA ALPHA".into(),
            },
            Paragraph {
                style: ParagraphStyle::Heading,
                text: "Детали".into(),
            },
            Paragraph {
                style: ParagraphStyle::Paragraph,
                text: "QA ALPHA".into(),
            },
        ];
        let bytes = create(&paragraphs).unwrap();
        assert_eq!(
            document_text(&bytes).unwrap(),
            "Проверка панели\nQA ALPHA\nДетали\nQA ALPHA"
        );
    }
}
