//! Word (.docx) engine. SPEC.md §6.4 and §9.5.
//!
//! A .docx is a zip of XML. Text, HTML and ZIP are done here in Rust. PDF and
//! PNG go through the HTML: WebView2 prints it to PDF after the drop (never
//! during a drag), then Windows' PDF renderer makes the PNG pages. The HTML
//! will not look exactly like Word; that is the v1 limit noted in HANDOFF.md.

use super::commit::{JobCancellation, write_new_file};
use super::{EngineError, cancelled_error, display_name, log_technical_error};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

// --- tiny XML tokenizer -------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Tok<'a> {
    Start(&'a str, Vec<(&'a str, String)>),
    Empty(&'a str, Vec<(&'a str, String)>),
    End(&'a str),
    Text(String),
}

fn unescape(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else {
            break;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_attrs(s: &str) -> Vec<(&str, String)> {
    let mut attrs = Vec::new();
    let mut rest = s.trim();
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(close) = after[1..].find(quote) else {
            break;
        };
        attrs.push((key, unescape(&after[1..1 + close])));
        rest = after[close + 2..].trim_start();
    }
    attrs
}

fn tokenize(xml: &str) -> Vec<Tok<'_>> {
    let mut toks = Vec::new();
    let mut i = 0;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let end = xml[i..].find('<').map_or(xml.len(), |j| i + j);
            toks.push(Tok::Text(unescape(&xml[i..end])));
            i = end;
            continue;
        }
        if xml[i..].starts_with("<!--") {
            i = xml[i..].find("-->").map_or(xml.len(), |j| i + j + 3);
            continue;
        }
        if xml[i..].starts_with("<![CDATA[") {
            let end = xml[i..].find("]]>").map_or(xml.len(), |j| i + j);
            toks.push(Tok::Text(xml[i + 9..end.max(i + 9)].to_string()));
            i = (end + 3).min(xml.len());
            continue;
        }
        if xml[i..].starts_with("<?") || xml[i..].starts_with("<!") {
            i = xml[i..].find('>').map_or(xml.len(), |j| i + j + 1);
            continue;
        }
        // Find the closing '>' outside quotes.
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            match (quote, bytes[j]) {
                (None, b'"' | b'\'') => quote = Some(bytes[j]),
                (Some(q), c) if c == q => quote = None,
                (None, b'>') => break,
                _ => {}
            }
            j += 1;
        }
        let inner = &xml[i + 1..j.min(xml.len())];
        i = j + 1;
        if let Some(name) = inner.strip_prefix('/') {
            toks.push(Tok::End(name.trim()));
            continue;
        }
        let (body, empty) = match inner.strip_suffix('/') {
            Some(b) => (b, true),
            None => (inner, false),
        };
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = &body[..name_end];
        let attrs = parse_attrs(&body[name_end..]);
        toks.push(if empty {
            Tok::Empty(name, attrs)
        } else {
            Tok::Start(name, attrs)
        });
    }
    toks
}

fn attr<'a>(attrs: &'a [(&str, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.as_str())
}

/// `w:b`, `w:i` … are on unless `w:val` says off.
fn toggle_on(attrs: &[(&str, String)]) -> bool {
    !matches!(attr(attrs, "w:val"), Some("0" | "false" | "off" | "none"))
}

// --- document model -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
    },
    Tab,
    Break,
    Image(String),
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Para {
    style: Option<String>,
    list: bool,
    list_num_id: Option<String>,
    list_level: u8,
    inlines: Vec<Inline>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Ordered,
    Unordered,
}

#[derive(Debug, Clone, PartialEq)]
enum Block {
    Para(Para),
    Table(Vec<Vec<Vec<Block>>>),
}

#[derive(Default)]
struct RunProps {
    bold: bool,
    italic: bool,
    underline: bool,
}

/// Parse `word/document.xml` into blocks.
fn parse_document(xml: &str) -> Vec<Block> {
    // Containers: the body, then one per open table cell.
    let mut containers: Vec<Vec<Block>> = vec![Vec::new()];
    // Open tables: rows of cells (cells hold finished blocks).
    let mut tables: Vec<Vec<Vec<Vec<Block>>>> = Vec::new();
    let mut para: Option<Para> = None;
    let mut run = RunProps::default();
    let mut in_rpr = false;
    let mut in_text = false;

    for tok in tokenize(xml) {
        match tok {
            Tok::Start("w:tbl", _) => tables.push(Vec::new()),
            Tok::End("w:tbl") => {
                if let Some(rows) = tables.pop()
                    && let Some(container) = containers.last_mut()
                {
                    container.push(Block::Table(rows));
                }
            }
            Tok::Start("w:tr", _) => {
                if let Some(t) = tables.last_mut() {
                    t.push(Vec::new());
                }
            }
            Tok::Start("w:tc", _) => containers.push(Vec::new()),
            Tok::End("w:tc") => {
                if containers.len() > 1 {
                    let cell = containers.pop().unwrap_or_default();
                    if let Some(row) = tables.last_mut().and_then(|t| t.last_mut()) {
                        row.push(cell);
                    }
                }
            }
            Tok::Start("w:p", _) => para = Some(Para::default()),
            Tok::Empty("w:p", _) => {
                if let Some(container) = containers.last_mut() {
                    container.push(Block::Para(Para::default()));
                }
            }
            Tok::End("w:p") => {
                if let (Some(p), Some(container)) = (para.take(), containers.last_mut()) {
                    container.push(Block::Para(p));
                }
            }
            Tok::Empty("w:pStyle", attrs) | Tok::Start("w:pStyle", attrs) => {
                if let Some(p) = para.as_mut() {
                    p.style = attr(&attrs, "w:val").map(str::to_string);
                }
            }
            Tok::Start("w:numPr", _) | Tok::Empty("w:numPr", _) => {
                if let Some(p) = para.as_mut() {
                    p.list = true;
                }
            }
            Tok::Start("w:numId", attrs) | Tok::Empty("w:numId", attrs) => {
                if let Some(p) = para.as_mut() {
                    p.list_num_id = attr(&attrs, "w:val").map(str::to_string);
                }
            }
            Tok::Start("w:ilvl", attrs) | Tok::Empty("w:ilvl", attrs) => {
                if let Some(p) = para.as_mut() {
                    p.list_level = attr(&attrs, "w:val")
                        .and_then(|level| level.parse().ok())
                        .unwrap_or_default();
                }
            }
            Tok::Start("w:r", _) => run = RunProps::default(),
            Tok::Start("w:rPr", _) => in_rpr = true,
            Tok::End("w:rPr") => in_rpr = false,
            Tok::Empty("w:b", attrs) if in_rpr => run.bold = toggle_on(&attrs),
            Tok::Empty("w:i", attrs) if in_rpr => run.italic = toggle_on(&attrs),
            Tok::Empty("w:u", attrs) if in_rpr => run.underline = toggle_on(&attrs),
            Tok::Start("w:t", _) => in_text = true,
            Tok::End("w:t") => in_text = false,
            Tok::Text(text) if in_text => {
                if let Some(p) = para.as_mut() {
                    p.inlines.push(Inline::Text {
                        text,
                        bold: run.bold,
                        italic: run.italic,
                        underline: run.underline,
                    });
                }
            }
            Tok::Empty("w:tab", _) if !in_rpr => {
                if let Some(p) = para.as_mut() {
                    p.inlines.push(Inline::Tab);
                }
            }
            Tok::Empty("w:br" | "w:cr", _) => {
                if let Some(p) = para.as_mut() {
                    p.inlines.push(Inline::Break);
                }
            }
            Tok::Empty("a:blip", attrs) | Tok::Start("a:blip", attrs) => {
                if let (Some(p), Some(id)) = (para.as_mut(), attr(&attrs, "r:embed")) {
                    p.inlines.push(Inline::Image(id.to_string()));
                }
            }
            _ => {}
        }
    }
    containers.into_iter().next().unwrap_or_default()
}

// --- reading the package ------------------------------------------------------

fn not_word(src: &Path, technical: impl Into<String>) -> EngineError {
    let technical = technical.into();
    log_technical_error("docx::read", &technical);
    EngineError::new(
        format!("Couldn't read {}", display_name(src)),
        "It isn't a Word document that can be opened here, or it may be damaged. Nothing was made.",
        technical,
    )
}

struct Package {
    blocks: Vec<Block>,
    /// Relationship id → (file name, bytes) for images in word/media.
    images: HashMap<String, (String, Vec<u8>)>,
    numbering: HashMap<String, HashMap<u8, ListKind>>,
}

fn read_numbering(zip: &mut zip::ZipArchive<File>) -> HashMap<String, HashMap<u8, ListKind>> {
    let mut xml = String::new();
    let Ok(mut file) = zip.by_name("word/numbering.xml") else {
        return HashMap::new();
    };
    if file.read_to_string(&mut xml).is_err() {
        return HashMap::new();
    }

    let mut abstract_id: Option<String> = None;
    let mut level = 0u8;
    let mut num_id: Option<String> = None;
    let mut abstract_for_num = HashMap::new();
    let mut formats = HashMap::new();

    for tok in tokenize(&xml) {
        match tok {
            Tok::Start("w:abstractNum", attrs) => {
                abstract_id = attr(&attrs, "w:abstractNumId").map(str::to_string);
            }
            Tok::End("w:abstractNum") => abstract_id = None,
            Tok::Start("w:lvl", attrs) => {
                level = attr(&attrs, "w:ilvl")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or_default();
            }
            Tok::End("w:lvl") => level = 0,
            Tok::Empty("w:numFmt", attrs) | Tok::Start("w:numFmt", attrs) => {
                if let (Some(abstract_id), Some(value)) =
                    (abstract_id.as_ref(), attr(&attrs, "w:val"))
                {
                    let kind = if value == "bullet" {
                        ListKind::Unordered
                    } else {
                        ListKind::Ordered
                    };
                    formats.insert((abstract_id.clone(), level), kind);
                }
            }
            Tok::Start("w:num", attrs) => {
                num_id = attr(&attrs, "w:numId").map(str::to_string);
            }
            Tok::End("w:num") => num_id = None,
            Tok::Empty("w:abstractNumId", attrs) | Tok::Start("w:abstractNumId", attrs) => {
                if let (Some(num_id), Some(abstract_id)) =
                    (num_id.as_ref(), attr(&attrs, "w:val"))
                {
                    abstract_for_num.insert(num_id.clone(), abstract_id.to_string());
                }
            }
            _ => {}
        }
    }

    let mut numbering: HashMap<String, HashMap<u8, ListKind>> = HashMap::new();
    for (num_id, abstract_id) in abstract_for_num {
        for ((format_abstract_id, level), kind) in &formats {
            if format_abstract_id == &abstract_id {
                numbering
                    .entry(num_id.clone())
                    .or_default()
                    .insert(*level, *kind);
            }
        }
    }
    numbering
}

fn read_package(src: &Path, with_images: bool) -> Result<Package, EngineError> {
    let file = File::open(src).map_err(|e| not_word(src, e.to_string()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| not_word(src, e.to_string()))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|e| not_word(src, e.to_string()))?
        .read_to_string(&mut xml)
        .map_err(|e| not_word(src, e.to_string()))?;
    let blocks = parse_document(&xml);

    let mut images = HashMap::new();
    if with_images {
        let mut rels = String::new();
        if let Ok(mut f) = zip.by_name("word/_rels/document.xml.rels") {
            let _ = f.read_to_string(&mut rels);
        }
        for tok in tokenize(&rels) {
            let (Tok::Empty("Relationship", attrs) | Tok::Start("Relationship", attrs)) = tok
            else {
                continue;
            };
            let (Some(id), Some(target)) = (attr(&attrs, "Id"), attr(&attrs, "Target")) else {
                continue;
            };
            if attr(&attrs, "TargetMode") == Some("External") {
                continue;
            }
            let target = target.trim_start_matches('/');
            let path = if target.starts_with("word/") {
                target.to_string()
            } else {
                format!("word/{target}")
            };
            if let Ok(mut f) = zip.by_name(&path) {
                let mut bytes = Vec::new();
                if f.read_to_end(&mut bytes).is_ok() {
                    images.insert(id.to_string(), (path, bytes));
                }
            }
        }
    }
    let numbering = read_numbering(&mut zip);
    Ok(Package {
        blocks,
        images,
        numbering,
    })
}

// --- text ---------------------------------------------------------------------

fn para_text(p: &Para) -> String {
    let mut s = String::new();
    for inline in &p.inlines {
        match inline {
            Inline::Text { text, .. } => s.push_str(text),
            Inline::Tab => s.push('\t'),
            Inline::Break => s.push_str("\r\n"),
            Inline::Image(_) => {}
        }
    }
    s
}

fn blocks_text(blocks: &[Block], out: &mut Vec<String>) {
    for block in blocks {
        match block {
            Block::Para(p) => out.push(para_text(p)),
            Block::Table(rows) => {
                for row in rows {
                    let cells: Vec<String> = row
                        .iter()
                        .map(|cell| {
                            let mut lines = Vec::new();
                            blocks_text(cell, &mut lines);
                            lines.join(" ").trim().to_string()
                        })
                        .collect();
                    out.push(cells.join("\t"));
                }
            }
        }
    }
}

/// Plain text, one line per paragraph, CRLF line endings.
pub fn docx_text(src: &Path) -> Result<String, EngineError> {
    let pkg = read_package(src, false)?;
    let mut lines = Vec::new();
    blocks_text(&pkg.blocks, &mut lines);
    let text = lines.join("\r\n");
    if text.trim().is_empty() {
        return Err(EngineError::new(
            format!("Couldn't find text in {}.", display_name(src)),
            "Nothing was made.",
            "document.xml has no text runs",
        ));
    }
    Ok(text + "\r\n")
}

// --- HTML ---------------------------------------------------------------------

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn image_mime(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn heading_level(style: Option<&str>) -> Option<u8> {
    let style = style?.to_ascii_lowercase().replace(' ', "");
    if style == "title" {
        return Some(1);
    }
    let n = style.strip_prefix("heading")?.parse::<u8>().ok()?;
    (1..=6).contains(&n).then_some(n)
}

fn list_kind(p: &Para, pkg: &Package) -> ListKind {
    p.list_num_id
        .as_ref()
        .and_then(|num_id| pkg.numbering.get(num_id))
        .and_then(|levels| levels.get(&p.list_level).or_else(|| levels.get(&0)))
        .copied()
        .unwrap_or(ListKind::Unordered)
}

fn para_html(p: &Para, pkg: &Package) -> String {
    let mut s = String::new();
    for inline in &p.inlines {
        match inline {
            Inline::Text {
                text,
                bold,
                italic,
                underline,
            } => {
                let mut t = esc(text);
                if *underline {
                    t = format!("<u>{t}</u>");
                }
                if *italic {
                    t = format!("<em>{t}</em>");
                }
                if *bold {
                    t = format!("<strong>{t}</strong>");
                }
                s.push_str(&t);
            }
            Inline::Tab => s.push_str("&emsp;"),
            Inline::Break => s.push_str("<br>"),
            Inline::Image(id) => {
                if let Some((name, bytes)) = pkg.images.get(id)
                    && let Some(mime) = image_mime(name)
                {
                    s.push_str(&format!(
                        "<img alt=\"\" src=\"data:{mime};base64,{}\">",
                        base64(bytes)
                    ));
                }
            }
        }
    }
    s
}

fn blocks_html(blocks: &[Block], pkg: &Package, out: &mut String) {
    let mut in_list: Option<ListKind> = None;
    for block in blocks {
        let next_list = match block {
            Block::Para(p) if p.list => Some(list_kind(p, pkg)),
            _ => None,
        };
        if in_list != next_list {
            if let Some(kind) = in_list {
                out.push_str(match kind {
                    ListKind::Ordered => "</ol>\n",
                    ListKind::Unordered => "</ul>\n",
                });
            }
            in_list = None;
        }
        match block {
            Block::Para(p) if p.list => {
                let kind = list_kind(p, pkg);
                if in_list.is_none() {
                    out.push_str(match kind {
                        ListKind::Ordered => "<ol>\n",
                        ListKind::Unordered => "<ul>\n",
                    });
                    in_list = Some(kind);
                }
                out.push_str(&format!("<li>{}</li>\n", para_html(p, pkg)));
            }
            Block::Para(p) => {
                let inner = para_html(p, pkg);
                match heading_level(p.style.as_deref()) {
                    Some(n) => out.push_str(&format!("<h{n}>{inner}</h{n}>\n")),
                    None if inner.is_empty() => out.push_str("<p>&nbsp;</p>\n"),
                    None => out.push_str(&format!("<p>{inner}</p>\n")),
                }
            }
            Block::Table(rows) => {
                out.push_str("<table>\n");
                for row in rows {
                    out.push_str("<tr>");
                    for cell in row {
                        out.push_str("<td>");
                        blocks_html(cell, pkg, out);
                        out.push_str("</td>");
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
        }
    }
    if let Some(kind) = in_list {
        out.push_str(match kind {
            ListKind::Ordered => "</ol>\n",
            ListKind::Unordered => "</ul>\n",
        });
    }
}

/// A simple standalone HTML page with images embedded as data URIs.
pub fn docx_html(src: &Path) -> Result<String, EngineError> {
    let pkg = read_package(src, true)?;
    let title = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut body = String::new();
    blocks_html(&pkg.blocks, &pkg, &mut body);
    Ok(format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>\n\
         @media print {{ body {{ margin: 0; max-width: none; }} }}\n\
         body {{ box-sizing: border-box; max-width: 800px; margin: 2em auto; padding: 0 1em; font-family: Aptos, Calibri, Arial, sans-serif; font-size: 11pt; line-height: 1.35; color: #202124; overflow-wrap: anywhere; }}\n\
         h1, h2, h3, h4, h5, h6 {{ font-family: Aptos Display, Calibri, Arial, sans-serif; line-height: 1.2; break-after: avoid-page; }}\n\
         h1 {{ font-size: 2em; margin: 0.75em 0 0.4em; }} h2 {{ font-size: 1.5em; margin: 1em 0 0.4em; }} h3 {{ font-size: 1.2em; margin: 1em 0 0.35em; }}\n\
         p {{ margin: 0 0 0.65em; orphans: 2; widows: 2; }}\n\
         ul, ol {{ margin: 0.35em 0 0.8em; padding-left: 2.2em; }} li {{ padding-left: 0.15em; margin: 0.12em 0; }}\n\
         table {{ width: 100%; border-collapse: collapse; margin: 1em 0; break-inside: avoid; }}\n\
         tr {{ break-inside: avoid; }} td {{ border: 1px solid #9aa0a6; padding: 5px 8px; vertical-align: top; }}\n\
         td p {{ margin: 0 0 0.35em; }}\n\
         img {{ max-width: 100%; max-height: 9in; height: auto; object-fit: contain; }}\n\
         @page {{ margin: 0.75in; }}\n\
         </style>\n</head>\n<body>\n{}</body>\n</html>\n",
        esc(&title),
        body
    ))
}

// --- writers ------------------------------------------------------------------

fn check(src: &Path, ctl: &JobCancellation) -> Result<(), EngineError> {
    if ctl.is_cancelled() {
        Err(cancelled_error(src))
    } else {
        Ok(())
    }
}

pub fn write_docx_text(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    check(src, ctl)?;
    let text = docx_text(src)?;
    write_new_file(src, dst, text.as_bytes(), ctl)
}

pub fn write_docx_html(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    check(src, ctl)?;
    let html = docx_html(src)?;
    write_new_file(src, dst, html.as_bytes(), ctl)
}

/// A zip holding the original as one entry named exactly like it.
pub fn write_docx_zip(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    check(src, ctl)?;
    let original = std::fs::read(src).map_err(|e| not_word(src, e.to_string()))?;
    let entry = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document.docx".into());
    let zip_failed = |e: String| {
        log_technical_error("docx::zip", &e);
        EngineError::new(
            format!("Couldn't make a ZIP of {}", display_name(src)),
            "Something went wrong while packing the file. Nothing was made.",
            e,
        )
    };
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    writer
        .start_file(entry, options)
        .map_err(|e| zip_failed(e.to_string()))?;
    writer
        .write_all(&original)
        .map_err(|e| zip_failed(e.to_string()))?;
    let bytes = writer
        .finish()
        .map_err(|e| zip_failed(e.to_string()))?
        .into_inner();
    write_new_file(src, dst, &bytes, ctl)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-docx-{}-{tag}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // 1×1 red PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    pub(crate) const SAMPLE_BODY: &str = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Notes &amp; plans</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve"> and &lt;plain&gt;</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>First item</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:drawing><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="rId5"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></w:drawing></w:r></w:p>"#;

    pub(crate) fn write_docx(path: &Path, body: &str) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("[Content_Types].xml", o).unwrap();
        w.write_all(br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
        w.start_file("word/document.xml", o).unwrap();
        w.write_all(
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><w:body>{body}</w:body></w:document>"#
            )
            .as_bytes(),
        )
        .unwrap();
        w.start_file("word/_rels/document.xml.rels", o).unwrap();
        w.write_all(br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#).unwrap();
        w.start_file("word/media/image1.png", o).unwrap();
        w.write_all(PNG).unwrap();
        w.finish().unwrap();
    }

    #[test]
    fn text_has_paragraphs_tabs_and_table_cells() {
        let dir = temp_dir("text");
        let src = dir.join("notes.docx");
        write_docx(&src, SAMPLE_BODY);
        let before = std::fs::read(&src).unwrap();
        let dst = dir.join("notes.txt");
        write_docx_text(&src, &dst, &JobCancellation::new()).unwrap();
        let text = std::fs::read_to_string(&dst).unwrap();
        assert!(text.starts_with("Notes & plans\r\n"), "{text:?}");
        assert!(text.contains("Bold\t and <plain>\r\n"), "{text:?}");
        assert!(text.contains("First item\r\n"), "{text:?}");
        assert!(text.contains("A1\tB1\r\n"), "{text:?}");
        assert_eq!(std::fs::read(&src).unwrap(), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn html_has_headings_formatting_lists_tables_and_images() {
        let dir = temp_dir("html");
        let src = dir.join("notes.docx");
        write_docx(&src, SAMPLE_BODY);
        let html = docx_html(&src).unwrap();
        assert!(html.contains("<title>notes</title>"));
        assert!(html.contains("<h1>Notes &amp; plans</h1>"), "{html}");
        assert!(html.contains("<strong>Bold</strong>"), "{html}");
        assert!(html.contains("&lt;plain&gt;"), "{html}");
        assert!(html.contains("<ul>\n<li>First item</li>\n</ul>"), "{html}");
        assert!(html.contains("<td><p>A1</p>\n</td>"), "{html}");
        assert!(
            html.contains("src=\"data:image/png;base64,iVBORw0KGgo"),
            "{html}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn zip_holds_the_original_untouched() {
        let dir = temp_dir("zip");
        let src = dir.join("notes.docx");
        write_docx(&src, SAMPLE_BODY);
        let before = std::fs::read(&src).unwrap();
        let dst = dir.join("notes.zip");
        write_docx_zip(&src, &dst, &JobCancellation::new()).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&dst).unwrap()).unwrap();
        assert_eq!(zip.len(), 1);
        let mut inner = Vec::new();
        zip.by_name("notes.docx")
            .unwrap()
            .read_to_end(&mut inner)
            .unwrap();
        assert_eq!(inner, before);
        assert_eq!(std::fs::read(&src).unwrap(), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn never_overwrites_and_damaged_files_are_plain_english() {
        let dir = temp_dir("guard");
        let src = dir.join("notes.docx");
        write_docx(&src, SAMPLE_BODY);
        let dst = dir.join("notes.txt");
        std::fs::write(&dst, b"mine").unwrap();
        assert!(write_docx_text(&src, &dst, &JobCancellation::new()).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"mine");

        let bad = dir.join("broken.docx");
        std::fs::write(&bad, b"PK\x03\x04 not really").unwrap();
        let err =
            write_docx_html(&bad, &dir.join("broken.html"), &JobCancellation::new()).unwrap_err();
        assert_eq!(err.title, "Couldn't read broken.docx");
        assert!(!dir.join("broken.html").exists());
        assert!(!dir.join("broken.html.part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
