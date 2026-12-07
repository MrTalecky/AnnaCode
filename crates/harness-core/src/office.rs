use std::{
    collections::HashSet,
    fmt::Write as _,
    io::{Cursor, Read, Write},
};

use calamine::Reader;
use serde::Deserialize;
use serde_json::json;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    Host, ToolCall, ToolSpec, Workspace, result_route::ResultRoutes, tool_result::ToolFailure,
};
use tokio_util::sync::CancellationToken;

pub(crate) const XLSX: &str = "write_xlsx";
pub(crate) const PPTX: &str = "write_pptx";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const XLS_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const PPT_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const DRAW_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Workbook {
    route_id: String,
    name: String,
    sheets: Vec<Sheet>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    name: String,
    rows: Vec<Vec<Cell>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Cell {
    Text(String),
    Number(f64),
    Boolean(bool),
    Blank,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deck {
    route_id: String,
    name: String,
    slides: Vec<Slide>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Slide {
    title: String,
    bullets: Vec<String>,
}

pub(crate) fn spec(name: &str) -> Option<ToolSpec> {
    let route = json!({"type":"string","description":"The route_id returned by route_result."});
    let filename =
        json!({"type":"string","description":"One filename, including the requested extension."});
    match name {
        XLSX => Some(ToolSpec {
            name: XLSX,
            description: "Save a native Excel workbook. Give named sheets with row arrays. Use JSON numbers and booleans for typed cells, null for blank, and strings for text. Include headers in the first row when appropriate.",
            schema: json!({"type":"object","properties":{
                "route_id":route,"name":filename,"sheets":{"type":"array","minItems":1,"maxItems":12,"items":{"type":"object","properties":{
                    "name":{"type":"string","maxLength":31},
                    "rows":{"type":"array","minItems":1,"maxItems":2000,"items":{"type":"array","maxItems":64,
                        "items":{"type":["string","number","boolean","null"]}}}
                },"required":["name","rows"],"additionalProperties":false}}
            },"required":["route_id","name","sheets"],"additionalProperties":false}),
        }),
        PPTX => Some(ToolSpec {
            name: PPTX,
            description: "Save an editable PowerPoint presentation. Give slides in order with a title and up to six short bullets. Use no markup or bullet prefixes.",
            schema: json!({"type":"object","properties":{
                "route_id":route,"name":filename,"slides":{"type":"array","minItems":1,"maxItems":30,"items":{"type":"object","properties":{
                    "title":{"type":"string","maxLength":100},
                    "bullets":{"type":"array","maxItems":6,"items":{"type":"string","maxLength":120}}
                },"required":["title","bullets"],"additionalProperties":false}}
            },"required":["route_id","name","slides"],"additionalProperties":false}),
        }),
        _ => None,
    }
}

pub(crate) async fn save(
    call: &ToolCall,
    routes: &mut ResultRoutes,
    input: &str,
    workspace: &Workspace,
    approval: bool,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let (route, name, bytes, preview) = if call.name == XLSX {
        let workbook: Workbook = serde_json::from_str(&call.arguments)
            .map_err(|_| "Supply named workbook sheets and rows.")?;
        routes.check_writer(input, Some(&workbook.route_id), &workbook.name, XLSX)?;
        let bytes = workbook_bytes(&workbook.sheets)?;
        let preview = workbook
            .sheets
            .iter()
            .map(|sheet| format!("{} · {} rows", sheet.name, sheet.rows.len()))
            .collect::<Vec<_>>()
            .join("\n");
        (workbook.route_id, workbook.name, bytes, preview)
    } else {
        let deck: Deck = serde_json::from_str(&call.arguments)
            .map_err(|_| "Supply presentation slides with titles and bullets.")?;
        routes.check_writer(input, Some(&deck.route_id), &deck.name, PPTX)?;
        let bytes = deck_bytes(&deck.slides)?;
        let preview = deck
            .slides
            .iter()
            .map(|slide| slide.title.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        (deck.route_id, deck.name, bytes, preview)
    };
    let outcome = async {
        let method = crate::artifacts::office_method(&name)?;
        let relative =
            crate::workspace::authorize_save(workspace, &name, &preview, host, cancel, approval)
                .await?;
        workspace.write_verified_artifact(&name, &bytes, method, host)?;
        Ok(crate::workspace::publish_output(&name, relative, host))
    }
    .await;
    routes.finish_write(Some(&route), &outcome);
    outcome
}

fn valid_xml(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(c, '\t' | '\r' | '\n') || (c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'))
    })
}

fn escape(text: &str) -> String {
    quick_xml::escape::escape(text).into_owned()
}

fn package(parts: Vec<(String, String)>) -> Result<Vec<u8>, String> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        archive
            .start_file(name, SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        archive
            .write_all(data.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    archive
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|e| e.to_string())
}

fn relationships(entries: impl IntoIterator<Item = (String, &'static str, String)>) -> String {
    let mut xml = format!("{XML}<Relationships xmlns=\"{PACKAGE_NS}\">");
    for (id, kind, target) in entries {
        let _ = write!(
            xml,
            "<Relationship Id=\"{id}\" Type=\"{REL_NS}/{kind}\" Target=\"{target}\"/>"
        );
    }
    xml.push_str("</Relationships>");
    xml
}

fn content_types(entries: impl IntoIterator<Item = (String, &'static str)>) -> String {
    let mut xml = format!(
        "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>"
    );
    for (name, kind) in entries {
        let _ = write!(
            xml,
            "<Override PartName=\"/{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.{kind}+xml\"/>"
        );
    }
    xml.push_str("</Types>");
    xml
}

fn column(mut value: usize) -> String {
    let mut name = Vec::new();
    while value > 0 {
        value -= 1;
        name.push((b'A' + (value % 26) as u8) as char);
        value /= 26;
    }
    name.into_iter().rev().collect()
}

fn workbook_bytes(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    let mut names = HashSet::new();
    let mut size = 0usize;
    if !(1..=12).contains(&sheets.len())
        || sheets.iter().any(|sheet| {
            sheet.name.trim().is_empty()
                || sheet.name.encode_utf16().count() > 31
                || sheet.name.contains(['[', ']', ':', '*', '?', '/', '\\'])
                || sheet.name.starts_with('\'')
                || sheet.name.ends_with('\'')
                || sheet.name.chars().any(char::is_control)
                || !valid_xml(&sheet.name)
                || !names.insert(sheet.name.to_lowercase())
                || !(1..=2000).contains(&sheet.rows.len())
                || sheet.rows.iter().any(|row| {
                    row.len() > 64
                        || row.iter().any(|cell| {
                            size += match cell {
                                Cell::Text(text) => text.len() + 16,
                                _ => 16,
                            };
                            match cell {
                                Cell::Text(text) => {
                                    text.encode_utf16().count() > 32767 || !valid_xml(text)
                                }
                                Cell::Number(value) => !value.is_finite(),
                                _ => false,
                            }
                        })
                })
        })
        || size > 1_000_000
    {
        return Err("Supply unique valid sheet names, up to 2,000 rows and 64 columns per sheet, and less than 1 MB of data.".into());
    }
    let mut workbook = format!("{XML}<workbook xmlns=\"{XLS_NS}\" xmlns:r=\"{REL_NS}\"><sheets>");
    let mut types = vec![("xl/workbook.xml".into(), "spreadsheetml.sheet.main")];
    let mut relations = Vec::new();
    let mut parts = Vec::new();
    for (offset, sheet) in sheets.iter().enumerate() {
        let index = offset + 1;
        let sheet_path = format!("worksheets/sheet{index}.xml");
        types.push((format!("xl/{sheet_path}"), "spreadsheetml.worksheet"));
        relations.push((format!("rId{index}"), "worksheet", sheet_path.clone()));
        let _ = write!(
            workbook,
            "<sheet name=\"{}\" sheetId=\"{index}\" r:id=\"rId{index}\"/>",
            escape(&sheet.name)
        );
        let mut xml = format!("{XML}<worksheet xmlns=\"{XLS_NS}\"><sheetData>");
        for (row_offset, row) in sheet.rows.iter().enumerate() {
            let number = row_offset + 1;
            let _ = write!(xml, "<row r=\"{number}\">");
            for (offset, cell) in row.iter().enumerate() {
                let address = format!("{}{number}", column(offset + 1));
                match cell {
                    Cell::Text(text) => write!(xml, "<c r=\"{address}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escape(text)),
                    Cell::Number(value) => write!(xml, "<c r=\"{address}\"><v>{value}</v></c>"),
                    Cell::Boolean(value) => write!(xml, "<c r=\"{address}\" t=\"b\"><v>{}</v></c>", u8::from(*value)),
                    Cell::Blank => Ok(()),
                }.expect("writing to a String");
            }
            xml.push_str("</row>");
        }
        xml.push_str("</sheetData></worksheet>");
        parts.push((format!("xl/{sheet_path}"), xml));
    }
    workbook.push_str("</sheets></workbook>");
    parts.extend([
        ("xl/workbook.xml".into(), workbook),
        (
            "xl/_rels/workbook.xml.rels".into(),
            relationships(relations),
        ),
        ("[Content_Types].xml".into(), content_types(types)),
        (
            "_rels/.rels".into(),
            relationships([("rId1".into(), "officeDocument", "xl/workbook.xml".into())]),
        ),
    ]);
    package(parts)
}

const GROUP: &str =
    "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";
const COLOR_MAP: &str = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";

fn presentation_part(tag: &str, attributes: &str, body: &str) -> String {
    format!(
        "{XML}<p:{tag} xmlns:p=\"{PPT_NS}\" xmlns:a=\"{DRAW_NS}\" xmlns:r=\"{REL_NS}\"{attributes}>{body}</p:{tag}>"
    )
}

fn deck_bytes(slides: &[Slide]) -> Result<Vec<u8>, String> {
    let fits = |text: &str, limit| {
        !text.trim().is_empty()
            && text.chars().count() <= limit
            && valid_xml(text)
            && !text.chars().any(char::is_control)
    };
    if !(1..=30).contains(&slides.len())
        || slides.iter().any(|slide| {
            !fits(&slide.title, 100)
                || slide.bullets.len() > 6
                || slide.bullets.iter().any(|bullet| !fits(bullet, 120))
        })
    {
        return Err(
            "Supply up to thirty slides with short titles and at most six short bullets each."
                .into(),
        );
    }
    let mut types = vec![
        (
            "ppt/presentation.xml".into(),
            "presentationml.presentation.main",
        ),
        ("ppt/presProps.xml".into(), "presentationml.presProps"),
        (
            "ppt/slideMasters/slideMaster1.xml".into(),
            "presentationml.slideMaster",
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".into(),
            "presentationml.slideLayout",
        ),
        ("ppt/theme/theme1.xml".into(), "theme"),
    ];
    let mut relations = vec![
        (
            "rId1".into(),
            "slideMaster",
            "slideMasters/slideMaster1.xml".into(),
        ),
        ("rId2".into(), "presProps", "presProps.xml".into()),
    ];
    let common = format!("<p:cSld><p:spTree>{GROUP}</p:spTree></p:cSld>");
    let mut parts = vec![
        (
            "ppt/presProps.xml".into(),
            presentation_part("presentationPr", "", ""),
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".into(),
            presentation_part(
                "sldMaster",
                "",
                &format!(
                    "{common}{COLOR_MAP}<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles/>"
                ),
            ),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
            relationships([
                (
                    "rId1".into(),
                    "slideLayout",
                    "../slideLayouts/slideLayout1.xml".into(),
                ),
                ("rId2".into(), "theme", "../theme/theme1.xml".into()),
            ]),
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".into(),
            presentation_part("sldLayout", " type=\"blank\" preserve=\"1\"", &common),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(),
            relationships([(
                "rId1".into(),
                "slideMaster",
                "../slideMasters/slideMaster1.xml".into(),
            )]),
        ),
        ("ppt/theme/theme1.xml".into(), theme()),
    ];
    let mut slide_ids = String::new();
    for (offset, slide) in slides.iter().enumerate() {
        let index = offset + 1;
        let relation = format!("rId{}", index + 2);
        let path = format!("slides/slide{index}.xml");
        types.push((format!("ppt/{path}"), "presentationml.slide"));
        relations.push((relation.clone(), "slide", path.clone()));
        let _ = write!(
            slide_ids,
            "<p:sldId id=\"{}\" r:id=\"{relation}\"/>",
            256 + offset
        );
        let title = paragraph(&slide.title, false);
        let bullets = slide
            .bullets
            .iter()
            .map(|line| paragraph(line, true))
            .collect::<String>();
        let title_box = textbox(
            2,
            "Slide title",
            600_000,
            490_000,
            10_992_000,
            1_490_000,
            &title,
        );
        let body_box = if bullets.is_empty() {
            String::new()
        } else {
            textbox(
                3,
                "Slide bullets",
                600_000,
                2_020_000,
                10_992_000,
                4_380_000,
                &bullets,
            )
        };
        let body = format!(
            "<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"F8FAFC\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}{title_box}{body_box}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>"
        );
        parts.push((format!("ppt/{path}"), presentation_part("sld", "", &body)));
        parts.push((
            format!("ppt/slides/_rels/slide{index}.xml.rels"),
            relationships([(
                "rId1".into(),
                "slideLayout",
                "../slideLayouts/slideLayout1.xml".into(),
            )]),
        ));
    }
    let main = format!(
        "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{slide_ids}</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/>"
    );
    parts.extend([
        (
            "ppt/presentation.xml".into(),
            presentation_part("presentation", "", &main),
        ),
        (
            "ppt/_rels/presentation.xml.rels".into(),
            relationships(relations),
        ),
        ("[Content_Types].xml".into(), content_types(types)),
        (
            "_rels/.rels".into(),
            relationships([(
                "rId1".into(),
                "officeDocument",
                "ppt/presentation.xml".into(),
            )]),
        ),
    ]);
    package(parts)
}

fn textbox(
    id: usize,
    name: &str,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    paragraphs: &str,
) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{width}\" cy=\"{height}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\"><a:normAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"
    )
}

fn paragraph(text: &str, bullet: bool) -> String {
    let (props, size, weight, color) = if bullet {
        (
            "<a:pPr marL=\"350000\" indent=\"-220000\"><a:spcAft><a:spcPts val=\"750\"/></a:spcAft><a:buChar char=\"•\"/></a:pPr>",
            2300,
            0,
            "334155",
        )
    } else {
        ("", 4200, 1, "162137")
    };
    format!(
        "<a:p>{props}<a:r><a:rPr sz=\"{size}\" b=\"{weight}\"><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:latin typeface=\"Aptos\"/></a:rPr><a:t>{}</a:t></a:r></a:p>",
        escape(text)
    )
}

fn theme() -> String {
    let scheme = [
        ("dk1", "162137"),
        ("lt1", "FFFFFF"),
        ("dk2", "334155"),
        ("lt2", "F1F5F9"),
        ("accent1", "3167A8"),
        ("accent2", "217F76"),
        ("accent3", "B36732"),
        ("accent4", "7158AA"),
        ("accent5", "B44960"),
        ("accent6", "567945"),
        ("hlink", "245DAB"),
        ("folHlink", "7158AA"),
    ]
    .into_iter()
    .map(|(name, color)| format!("<a:{name}><a:srgbClr val=\"{color}\"/></a:{name}>"))
    .collect::<String>();
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let font = "<a:latin typeface=\"Aptos\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>";
    let line = format!("<a:ln w=\"9525\">{fill}<a:prstDash val=\"solid\"/></a:ln>");
    format!(
        "{XML}<a:theme xmlns:a=\"{DRAW_NS}\" name=\"AnnaCode\"><a:themeElements><a:clrScheme name=\"AnnaCode\">{scheme}</a:clrScheme><a:fontScheme name=\"Aptos\"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name=\"AnnaCode\"><a:fillStyleLst>{}</a:fillStyleLst><a:lnStyleLst>{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>",
        fill.repeat(3),
        line.repeat(3),
        "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3),
        fill.repeat(3)
    )
}

pub(crate) fn reopen_workbook(bytes: &[u8]) -> Result<(), String> {
    let mut book = calamine::Xlsx::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let sheets = book.sheet_names();
    if sheets.is_empty() {
        return Err("The workbook did not reopen with any sheets.".into());
    }
    for sheet in sheets {
        book.worksheet_range(&sheet).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn presentation_text(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    use quick_xml::{Reader as Xml, events::Event, name::QName};
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut read = |name: &str| {
        let mut part = String::new();
        zip.by_name(name)
            .map_err(|e| e.to_string())?
            .take(2_000_001)
            .read_to_string(&mut part)
            .map_err(|e| e.to_string())?;
        if part.len() > 2_000_000 {
            return Err("Presentation part exceeds the size limit.".to_owned());
        }
        Ok(part)
    };
    let main = read("ppt/presentation.xml")?;
    let mut reader = Xml::from_str(&main);
    let mut count = 0;
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == "sldId" => {
                count += 1
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !(1..=30).contains(&count) {
        return Err("The presentation has no readable slide list.".into());
    }
    (1..=count)
        .map(|index| {
            let slide = read(&format!("ppt/slides/slide{index}.xml"))?;
            let mut reader = Xml::from_str(&slide);
            let mut lines = Vec::new();
            loop {
                match reader.read_event().map_err(|e| e.to_string())? {
                    Event::Start(tag) if tag.local_name().as_ref() == "t" => {
                        let qualified = tag.name().as_ref().to_owned();
                        let text = reader
                            .read_text(QName(&qualified))
                            .map_err(|e| e.to_string())?;
                        lines.push(
                            quick_xml::escape::unescape(&text)
                                .map_err(|e| e.to_string())?
                                .into_owned(),
                        );
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Ok(lines)
        })
        .collect()
}
