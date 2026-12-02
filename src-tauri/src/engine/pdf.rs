//! PDF engine. SPEC.md §6.3 and §9.4.
//!
//! One library for structure work: `lopdf` (text, merge, split, compress,
//! password). Page images come from Windows' own PDF renderer
//! (`Windows.Data.Pdf`, Windows 10+), so nothing extra is bundled.

use super::commit::{JobCancellation, write_new_file};
use super::ocr::OcrLine;
use super::{EngineError, cancelled_error, display_name, log_technical_error};
use crate::job::names::{output_path, unique};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// One new file: path and size in bytes.
pub type Made = (PathBuf, u64);

fn unreadable(src: &Path, technical: impl Into<String>) -> EngineError {
    let technical = technical.into();
    log_technical_error("pdf::load", &technical);
    EngineError::new(
        format!("Couldn't read {}", display_name(src)),
        "The PDF stops partway through, so it may be damaged or incomplete. Nothing was made.",
        technical,
    )
}

fn locked(src: &Path) -> EngineError {
    EngineError::new(
        format!("Couldn't open {}", display_name(src)),
        "It is protected with a password. Nothing was made.",
        "encrypted pdf without an empty user password",
    )
}

/// Load a PDF for structure work. Encrypted files that open with an empty
/// user password are decrypted in memory; others give a plain error.
pub fn load(src: &Path) -> Result<Document, EngineError> {
    let bytes = std::fs::read(src).map_err(|e| unreadable(src, e.to_string()))?;
    match Document::load_mem(&bytes) {
        Ok(mut doc) => {
            if doc.is_encrypted() && doc.decrypt("").is_err() {
                return Err(locked(src));
            }
            if doc.get_pages().is_empty() {
                return Err(unreadable(src, "no pages"));
            }
            Ok(doc)
        }
        Err(lopdf::Error::Decryption(_)) => Err(locked(src)),
        Err(e) => {
            if let Ok(doc) =
                Document::load_mem_with_options(&bytes, lopdf::LoadOptions::with_password(""))
                && !doc.get_pages().is_empty()
            {
                return Ok(doc);
            }
            Err(unreadable(src, e.to_string()))
        }
    }
}

fn save_bytes(src: &Path, doc: &mut Document, compact: bool) -> Result<Vec<u8>, EngineError> {
    let mut out = Vec::new();
    let result = if compact {
        let options = lopdf::SaveOptions::builder()
            .use_object_streams(true)
            .use_xref_streams(true)
            .compression_level(9)
            .build();
        doc.save_with_options(&mut out, options)
    } else {
        doc.save_to(&mut out)
    };
    result.map_err(|e| {
        log_technical_error("pdf::save", &e.to_string());
        EngineError::new(
            format!("Couldn't make a PDF from {}", display_name(src)),
            "Something went wrong while building the PDF. Nothing was made.",
            e.to_string(),
        )
    })?;
    Ok(out)
}

fn check(src: &Path, ctl: &JobCancellation) -> Result<(), EngineError> {
    if ctl.is_cancelled() {
        Err(cancelled_error(src))
    } else {
        Ok(())
    }
}

/// Plain text of every page, pages separated by a blank line, CRLF endings.
pub fn extract_text(src: &Path, ctl: &JobCancellation) -> Result<String, EngineError> {
    let doc = load(src)?;
    check(src, ctl)?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let mut text = String::new();
    for n in pages {
        check(src, ctl)?;
        if let Ok(page_text) = doc.extract_text(&[n]) {
            let page_text = page_text.trim_end();
            if !page_text.is_empty() {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(page_text);
            }
        }
    }
    if text.trim().is_empty() {
        return Err(EngineError::new(
            format!("Couldn't find text in {}.", display_name(src)),
            "It may be a scan or pictures of text. Nothing was made.",
            "extract_text returned nothing",
        ));
    }
    Ok(text.replace("\r\n", "\n").replace('\n', "\r\n") + "\r\n")
}

pub fn write_text(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    let text = extract_text(src, ctl)?;
    write_new_file(src, dst, text.as_bytes(), ctl)
}

/// OCR an image and write a searchable PDF with the original pixels visible.
/// The OCR text is invisible, Unicode-mapped, and positioned over its line.
pub fn write_searchable(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    let recognized = super::ocr::recognize(src, ctl)?;
    if ctl.is_cancelled() {
        return Err(cancelled_error(src));
    }
    if recognized.lines.is_empty() {
        return Err(searchable_pdf_failed(
            src,
            "OCR returned no positioned text",
        ));
    }
    let bytes = searchable_pdf_bytes(src, &recognized.lines)?;
    write_new_file(src, dst, &bytes, ctl)
}

fn searchable_pdf_bytes(src: &Path, lines: &[OcrLine]) -> Result<Vec<u8>, EngineError> {
    let image = image::open(src).map_err(|error| {
        log_technical_error("pdf::searchable_image", &error.to_string());
        EngineError::new(
            format!("Couldn't make a PDF from {}.", display_name(src)),
            "Windows couldn't read the image. Nothing was made.",
            error.to_string(),
        )
    })?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err(searchable_pdf_failed(src, "image has no pixels"));
    }

    let mut rgb = Vec::with_capacity(rgba.as_raw().len() / 4 * 3);
    let mut alpha = Vec::with_capacity(rgba.as_raw().len() / 4);
    let mut has_alpha = false;
    for pixel in rgba.pixels() {
        rgb.extend_from_slice(&pixel.0[..3]);
        alpha.push(pixel.0[3]);
        has_alpha |= pixel.0[3] != 255;
    }
    let image_data = deflate(&rgb).map_err(|error| searchable_pdf_failed(src, error))?;
    let image_dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => width as i64,
        "Height" => height as i64,
        "ColorSpace" => "DeviceRGB",
        "BitsPerComponent" => 8,
        "Filter" => "FlateDecode",
    };
    let alpha_data = if has_alpha {
        deflate(&alpha).map_err(|error| searchable_pdf_failed(src, error))?
    } else {
        Vec::new()
    };
    searchable_pdf_with_image(
        src,
        lines,
        SearchableImage {
            width,
            height,
            image_dict,
            image_data,
            alpha_data,
        },
    )
}

struct SearchableImage {
    width: u32,
    height: u32,
    image_dict: Dictionary,
    image_data: Vec<u8>,
    alpha_data: Vec<u8>,
}

fn searchable_pdf_with_image(
    src: &Path,
    lines: &[OcrLine],
    image: SearchableImage,
) -> Result<Vec<u8>, EngineError> {
    let SearchableImage {
        width,
        height,
        mut image_dict,
        image_data,
        alpha_data,
    } = image;
    let mut document = Document::with_version("1.7");
    let scale = 72.0 / 96.0;
    let page_width = width as f32 * scale;
    let page_height = height as f32 * scale;
    let (font_chars, line_content) = searchable_text(lines, page_width, page_height, scale)
        .map_err(|error| searchable_pdf_failed(src, error))?;

    if !alpha_data.is_empty() {
        let alpha_id = document.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => width as i64,
                "Height" => height as i64,
                "ColorSpace" => "DeviceGray",
                "BitsPerComponent" => 8,
                "Filter" => "FlateDecode",
            },
            alpha_data,
        ));
        image_dict.set("SMask", Object::Reference(alpha_id));
    }
    let image_id = document.add_object(Stream::new(image_dict, image_data));
    let mut font_resources = Dictionary::new();
    for (index, chars) in font_chars.iter().enumerate() {
        let cmap_id = document.add_object(Stream::new(dictionary! {}, unicode_cmap(chars)));
        let font_id = document.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
            "Encoding" => "WinAnsiEncoding",
            "FirstChar" => 1,
            "LastChar" => 255,
            "Widths" => vec![Object::Integer(500); 255],
            "ToUnicode" => cmap_id,
        });
        font_resources.set(format!("F{index}"), Object::Reference(font_id));
    }
    let resources_id = document.add_object(dictionary! {
        "XObject" => dictionary! { "Im0" => image_id },
        "Font" => font_resources,
    });

    let mut content =
        format!("q\n{page_width:.4} 0 0 {page_height:.4} 0 0 cm\n/Im0 Do\nQ\n").into_bytes();
    content.extend_from_slice(&line_content);
    let content_id = document.add_object(Stream::new(dictionary! {}, content));
    let pages_id = document.new_object_id();
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), page_width.into(), page_height.into()],
        "Contents" => content_id,
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    document.compress();
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).map_err(|error| {
        log_technical_error("pdf::searchable_save", &error.to_string());
        searchable_pdf_failed(src, error.to_string())
    })?;
    Ok(bytes)
}

fn searchable_text(
    lines: &[OcrLine],
    page_width: f32,
    page_height: f32,
    scale: f32,
) -> Result<(Vec<Vec<char>>, Vec<u8>), String> {
    let mut mappings = BTreeMap::<char, (usize, u8)>::new();
    let mut subsets = Vec::<Vec<char>>::new();
    for character in lines.iter().flat_map(|line| line.text.chars()) {
        if mappings.contains_key(&character) {
            continue;
        }
        let subset = if subsets.last().is_some_and(|chars| chars.len() < 255) {
            subsets.len() - 1
        } else {
            subsets.push(Vec::with_capacity(255));
            subsets.len() - 1
        };
        let chars = &mut subsets[subset];
        let code = chars.len() as u8 + 1;
        chars.push(character);
        mappings.insert(character, (subset, code));
    }

    let mut content = Vec::new();
    for line in lines {
        if line.text.trim().is_empty() || line.width <= 0.0 || line.height <= 0.0 {
            continue;
        }
        let x = line.x.max(0.0) * scale;
        let y = page_height - (line.y + line.height).min(page_height / scale) * scale;
        let font_size = (line.height * scale).max(1.0);
        let target_width = line.width.min(page_width / scale) * scale;
        let estimated_width = line.text.chars().count() as f32 * font_size * 0.5;
        let horizontal_scale = if estimated_width > 0.0 {
            (target_width / estimated_width * 100.0).clamp(1.0, 10_000.0)
        } else {
            100.0
        };
        content.extend_from_slice(
            format!("BT\n3 Tr\n{horizontal_scale:.3} Tz\n1 0 0 1 {x:.3} {y:.3} Tm\n").as_bytes(),
        );
        let mut current_subset = None;
        let mut encoded = Vec::with_capacity(line.text.len());
        for character in line.text.chars() {
            let (subset, code) = mappings[&character];
            if current_subset != Some(subset) {
                if let Some(active) = current_subset {
                    append_text_run(&mut content, active, font_size, &encoded);
                }
                encoded.clear();
                current_subset = Some(subset);
            }
            encoded.push(code);
        }
        if let Some(subset) = current_subset {
            append_text_run(&mut content, subset, font_size, &encoded);
        }
        content.extend_from_slice(b"ET\n");
    }
    Ok((subsets, content))
}

fn append_text_run(content: &mut Vec<u8>, subset: usize, font_size: f32, encoded: &[u8]) {
    let mut hex = String::with_capacity(encoded.len() * 2 + 8);
    for byte in encoded {
        hex.push_str(&format!("{byte:02X}"));
    }
    content.extend_from_slice(format!("/F{subset} {font_size:.3} Tf\n<{hex}> Tj\n").as_bytes());
}

fn unicode_cmap(chars: &[char]) -> Vec<u8> {
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Chalk-UTF16 def\n/CMapType 2 def\n1 begincodespacerange\n<01> <FF>\nendcodespacerange\n",
    );
    for (chunk_index, chunk) in chars.chunks(100).enumerate() {
        cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (index, character) in chunk.iter().enumerate() {
            let code = chunk_index * 100 + index + 1;
            let mut utf16 = String::new();
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units).iter() {
                utf16.push_str(&format!("{unit:04X}"));
            }
            cmap.push_str(&format!("<{code:02X}> <{utf16}>\n"));
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    cmap.into_bytes()
}

fn deflate(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(bytes)
        .map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())
}

fn searchable_pdf_failed(src: &Path, detail: impl Into<String>) -> EngineError {
    let detail = detail.into();
    log_technical_error("pdf::searchable", &detail);
    EngineError::new(
        format!("Couldn't make a searchable PDF from {}.", display_name(src)),
        "Windows couldn't build the PDF. Nothing was made.",
        detail,
    )
}

/// Copy inherited page attributes onto the page so it survives being moved
/// into another page tree.
fn materialize_page(doc: &Document, page_id: ObjectId) -> Result<Dictionary, lopdf::Error> {
    let mut page = doc.get_dictionary(page_id)?.clone();
    for key in [&b"MediaBox"[..], b"CropBox", b"Resources", b"Rotate"] {
        if page.has(key) {
            continue;
        }
        let mut current = page.get(b"Parent").and_then(Object::as_reference).ok();
        let mut hops = 0;
        while let Some(id) = current {
            hops += 1;
            if hops > 64 {
                break;
            }
            let Ok(node) = doc.get_dictionary(id) else {
                break;
            };
            if let Ok(value) = node.get(key) {
                page.set(key.to_vec(), value.clone());
                break;
            }
            current = node.get(b"Parent").and_then(Object::as_reference).ok();
        }
    }
    if !page.has(b"MediaBox") {
        page.set("MediaBox", vec![0.into(), 0.into(), 612.into(), 792.into()]);
    }
    Ok(page)
}

/// Merge `docs` in order into one new document.
pub fn merge_documents(docs: Vec<Document>) -> Result<Document, String> {
    let mut merged = Document::with_version("1.7");
    let pages_id = merged.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let mut max_id = merged.max_id + 1;

    for mut doc in docs {
        let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for id in &page_ids {
            let page = materialize_page(&doc, *id).map_err(|e| e.to_string())?;
            doc.objects.insert(*id, Object::Dictionary(page));
        }
        // Remember page order by position, then renumber into our id space.
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;
        let ordered: Vec<ObjectId> = doc.get_pages().into_values().collect();

        for (id, object) in doc.objects {
            match object.type_name().unwrap_or(b"") {
                b"Catalog" | b"Pages" | b"Outlines" | b"Outline" => {}
                b"Page" => {
                    let mut dict = object.as_dict().map_err(|e| e.to_string())?.clone();
                    dict.set("Parent", pages_id);
                    dict.remove(b"Annots_");
                    merged.objects.insert(id, Object::Dictionary(dict));
                }
                _ => {
                    merged.objects.insert(id, object);
                }
            }
        }
        kids.extend(ordered.into_iter().map(Object::Reference));
    }

    let count = kids.len() as i64;
    let mut pages = Dictionary::new();
    pages.set("Type", "Pages");
    pages.set("Kids", kids);
    pages.set("Count", count);
    merged.objects.insert(pages_id, Object::Dictionary(pages));

    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", pages_id);
    let catalog_id = merged.add_object(Object::Dictionary(catalog));
    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged.objects.keys().map(|(n, _)| *n).max().unwrap_or(0);
    merged.renumber_objects();
    merged.compress();
    Ok(merged)
}

/// Merge every source (in drag order) into `dst`.
pub fn write_merge(
    sources: &[PathBuf],
    dst: &Path,
    ctl: &JobCancellation,
) -> Result<u64, EngineError> {
    let first = sources.first().map(PathBuf::as_path).unwrap_or(dst);
    let mut docs = Vec::new();
    for src in sources {
        check(src, ctl)?;
        docs.push(load(src)?);
    }
    let mut merged = merge_documents(docs).map_err(|e| {
        log_technical_error("pdf::merge", &e);
        EngineError::new(
            "Couldn't merge these PDFs.",
            "One of them has a layout that can't be combined. Nothing was made.",
            e,
        )
    })?;
    check(first, ctl)?;
    let bytes = save_bytes(first, &mut merged, false)?;
    write_new_file(first, dst, &bytes, ctl)
}

/// One PDF per page: `{stem}-page-1.pdf`, `{stem}-page-2.pdf`, …
pub fn write_split<F: FnMut(Option<u8>)>(
    src: &Path,
    ctl: &JobCancellation,
    mut on_progress: F,
) -> Result<Vec<Made>, EngineError> {
    let doc = load(src)?;
    let numbers: Vec<u32> = doc.get_pages().keys().copied().collect();
    let total = numbers.len().max(1);
    let mut made = Vec::new();
    for (i, n) in numbers.iter().enumerate() {
        check(src, ctl)?;
        let mut single = doc.clone();
        let others: Vec<u32> = numbers.iter().copied().filter(|m| m != n).collect();
        single.delete_pages(&others);
        single.prune_objects();
        single.compress();
        let bytes = save_bytes(src, &mut single, false)?;
        let dst = output_path(src, Some(&format!("-page-{}", i + 1)), "pdf");
        let size = write_new_file(src, &dst, &bytes, ctl)?;
        made.push((dst, size));
        on_progress(Some((((i + 1) * 100) / total).min(99) as u8));
    }
    Ok(made)
}

/// Rewrite with compressed streams and object streams. Must be smaller.
pub fn write_compress(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    let original = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    let mut doc = load(src)?;
    check(src, ctl)?;
    doc.prune_objects();
    doc.delete_zero_length_streams();
    doc.compress();
    let bytes = save_bytes(src, &mut doc, true)?;
    if bytes.len() as u64 >= original {
        return Err(EngineError::new(
            format!("Couldn't make {} smaller.", display_name(src)),
            "It is already about as small as it can get. Nothing was made.",
            format!("compressed {} >= original {}", bytes.len(), original),
        ));
    }
    write_new_file(src, dst, &bytes, ctl)
}

/// AES-128 encrypt with `password` as the open password. The password is
/// never logged or shown.
pub fn write_protected(
    src: &Path,
    dst: &Path,
    password: &str,
    ctl: &JobCancellation,
) -> Result<u64, EngineError> {
    use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};
    use std::sync::Arc;

    if password.is_empty() {
        return Err(EngineError::new(
            "Type a password first.",
            "Nothing was made.",
            "empty password",
        ));
    }
    let mut doc = load(src)?;
    check(src, ctl)?;
    ensure_file_id(&mut doc, src);
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: Permissions::all(),
    })
    .map_err(|e| protect_failed(src, e.to_string()))?;
    doc.encrypt(&state)
        .map_err(|e| protect_failed(src, e.to_string()))?;
    let bytes = save_bytes(src, &mut doc, false)?;
    write_new_file(src, dst, &bytes, ctl)
}

/// Encryption keys are derived from the trailer /ID; add one if missing.
fn ensure_file_id(doc: &mut Document, src: &Path) {
    use std::hash::{DefaultHasher, Hash, Hasher};
    if doc.trailer.get(b"ID").is_ok() {
        return;
    }
    let mut id = Vec::with_capacity(16);
    for salt in 0u8..2 {
        let mut h = DefaultHasher::new();
        salt.hash(&mut h);
        src.hash(&mut h);
        std::time::SystemTime::now().hash(&mut h);
        std::process::id().hash(&mut h);
        id.extend_from_slice(&h.finish().to_le_bytes());
    }
    let id = Object::String(id, lopdf::StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
}

fn protect_failed(src: &Path, technical: String) -> EngineError {
    log_technical_error("pdf::protect", &technical);
    EngineError::new(
        format!("Couldn't protect {}", display_name(src)),
        "Something went wrong while adding the password. Nothing was made.",
        technical,
    )
}

/// Image format for page renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageImage {
    Jpg,
    Png,
}

impl PageImage {
    fn ext(self) -> &'static str {
        match self {
            PageImage::Jpg => "jpg",
            PageImage::Png => "png",
        }
    }
}

/// Output names for `pages` page images: `{stem}.png` for one page, else
/// `{stem}-page-N.png` (SPEC.md §6.3).
pub fn page_image_names(src: &Path, pages: usize, format: PageImage) -> Vec<PathBuf> {
    if pages <= 1 {
        return vec![output_path(src, None, format.ext())];
    }
    (1..=pages)
        .map(|n| output_path(src, Some(&format!("-page-{n}")), format.ext()))
        .collect()
}

/// Render every page of `src` (a PDF) at `dpi` and save them next to
/// `name_like` (the original the user dropped).
pub fn write_page_images<F: FnMut(Option<u8>)>(
    src: &Path,
    name_like: &Path,
    format: PageImage,
    dpi: f32,
    max_pages: Option<usize>,
    ctl: &JobCancellation,
    mut on_progress: F,
) -> Result<Vec<Made>, EngineError> {
    let renders = render::render_pages(src, dpi, max_pages, ctl, &mut on_progress)?;
    let names = page_image_names(name_like, renders.len(), format);
    let mut made = Vec::new();
    for (png, dst) in renders.into_iter().zip(names) {
        check(name_like, ctl)?;
        let bytes = match format {
            PageImage::Png => png,
            PageImage::Jpg => png_to_jpeg(name_like, &png)?,
        };
        let dst = unique(dst);
        let size = write_new_file(name_like, &dst, &bytes, ctl)?;
        made.push((dst, size));
    }
    Ok(made)
}

fn png_to_jpeg(src: &Path, png: &[u8]) -> Result<Vec<u8>, EngineError> {
    let img = image::load_from_memory(png).map_err(|e| render_failed(src, e.to_string()))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = u32::from(px.0[3]);
        let mix = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([mix(px.0[0]), mix(px.0[1]), mix(px.0[2])]));
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
        .encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| render_failed(src, e.to_string()))?;
    Ok(out)
}

pub(crate) fn render_failed(src: &Path, technical: String) -> EngineError {
    log_technical_error("pdf::render", &technical);
    EngineError::new(
        format!("Couldn't turn {} into pictures.", display_name(src)),
        "Windows couldn't draw its pages. Nothing was made.",
        technical,
    )
}

#[cfg(windows)]
mod render {
    use super::render_failed;
    use crate::engine::commit::JobCancellation;
    use crate::engine::{EngineError, cancelled_error};
    use std::path::Path;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::core::HSTRING;

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// PNG bytes for each page (up to `max_pages`).
    pub fn render_pages(
        src: &Path,
        dpi: f32,
        max_pages: Option<usize>,
        ctl: &JobCancellation,
        on_progress: &mut dyn FnMut(Option<u8>),
    ) -> Result<Vec<Vec<u8>>, EngineError> {
        let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
        let fail = |e: windows::core::Error| render_failed(src, e.message().to_string());

        let path = std::path::absolute(src).unwrap_or_else(|_| src.to_path_buf());
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
            .and_then(|op| op.get())
            .map_err(fail)?;
        let doc = PdfDocument::LoadFromFileAsync(&file)
            .and_then(|op| op.get())
            .map_err(|e| {
                if e.code().0 as u32 == 0x8007_052B {
                    // ERROR_WRONG_PASSWORD
                    super::locked(src)
                } else {
                    fail(e)
                }
            })?;
        let count = doc.PageCount().map_err(fail)? as usize;
        let count = max_pages.map_or(count, |m| count.min(m));
        let scale = dpi / 96.0;
        let mut pages = Vec::with_capacity(count);
        for i in 0..count {
            if ctl.is_cancelled() {
                return Err(cancelled_error(src));
            }
            let page = doc.GetPage(i as u32).map_err(fail)?;
            let size = page.Size().map_err(fail)?;
            let options = PdfPageRenderOptions::new().map_err(fail)?;
            options
                .SetDestinationWidth((size.Width * scale).round().max(1.0) as u32)
                .map_err(fail)?;
            options
                .SetDestinationHeight((size.Height * scale).round().max(1.0) as u32)
                .map_err(fail)?;
            let stream = InMemoryRandomAccessStream::new().map_err(fail)?;
            page.RenderWithOptionsToStreamAsync(&stream, &options)
                .and_then(|op| op.get())
                .map_err(fail)?;
            let len = stream.Size().map_err(fail)? as u32;
            let input = stream.GetInputStreamAt(0).map_err(fail)?;
            let reader = DataReader::CreateDataReader(&input).map_err(fail)?;
            reader
                .LoadAsync(len)
                .and_then(|op| op.get())
                .map_err(fail)?;
            let mut bytes = vec![0u8; len as usize];
            reader.ReadBytes(&mut bytes).map_err(fail)?;
            pages.push(bytes);
            on_progress(Some((((i + 1) * 90) / count.max(1)) as u8));
        }
        Ok(pages)
    }
}

#[cfg(not(windows))]
mod render {
    use crate::engine::EngineError;
    use crate::engine::commit::JobCancellation;
    use std::path::Path;

    pub fn render_pages(
        src: &Path,
        _dpi: f32,
        _max_pages: Option<usize>,
        _ctl: &JobCancellation,
        _on_progress: &mut dyn FnMut(Option<u8>),
    ) -> Result<Vec<Vec<u8>>, EngineError> {
        Err(super::render_failed(
            src,
            "page rendering needs Windows".into(),
        ))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{Stream, dictionary};
    use std::fs;

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-pdf-{}-{tag}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A small text PDF with one page per entry in `pages`.
    pub(crate) fn write_text_pdf(path: &Path, pages: &[&str]) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids = Vec::new();
        for text in pages {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![72.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*text)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            });
            kids.push(Object::Reference(page_id));
        }
        let count = kids.len() as i64;
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => count,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        // Uncompressed on purpose so Compress has something to do.
        doc.save(path).unwrap();
    }

    #[test]
    fn text_extracts_every_page() {
        let dir = temp_dir("text");
        let src = dir.join("resume.pdf");
        write_text_pdf(&src, &["Hello resume", "Second page"]);
        let before = fs::read(&src).unwrap();
        let dst = dir.join("resume.txt");
        let ctl = JobCancellation::new();
        write_text(&src, &dst, &ctl).unwrap();
        let text = fs::read_to_string(&dst).unwrap();
        assert!(text.contains("Hello resume"), "{text}");
        assert!(text.contains("Second page"), "{text}");
        assert_eq!(fs::read(&src).unwrap(), before);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn searchable_pdf_keeps_the_image_and_invisible_unicode_text_layer() {
        let dir = temp_dir("searchable");
        let src = dir.join("sample.png");
        let dst = dir.join("sample-searchable.pdf");
        let mut image = image::RgbaImage::new(4, 2);
        image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, image::Rgba([0, 255, 0, 128]));
        image.save(&src).unwrap();
        let original = fs::read(&src).unwrap();
        let lines = [OcrLine {
            text: "Résumé".into(),
            x: 0.0,
            y: 0.0,
            width: 4.0,
            height: 1.0,
        }];

        let bytes = searchable_pdf_bytes(&src, &lines).unwrap();
        fs::write(&dst, bytes).unwrap();
        let doc = Document::load(&dst).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let page_id = doc.get_pages()[&1];
        let page = doc.get_dictionary(page_id).unwrap();
        let resources_id = page.get(b"Resources").unwrap().as_reference().unwrap();
        let resources = doc.get_dictionary(resources_id).unwrap();
        let fonts = resources.get(b"Font").unwrap().as_dict().unwrap();
        let font_id = fonts.get(b"F0").unwrap().as_reference().unwrap();
        let font = doc.get_dictionary(font_id).unwrap();
        let cmap_id = font.get(b"ToUnicode").unwrap().as_reference().unwrap();
        let cmap = doc
            .get_object(cmap_id)
            .unwrap()
            .as_stream()
            .unwrap()
            .decompressed_content()
            .unwrap();
        let cmap = String::from_utf8(cmap).unwrap();
        assert!(cmap.contains("<01> <0052>"));
        assert!(cmap.contains("<02> <00E9>"));
        let image_id = resources
            .get(b"XObject")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Im0")
            .unwrap()
            .as_reference()
            .unwrap();
        let image = doc.get_object(image_id).unwrap().as_stream().unwrap();
        assert!(image.dict.has(b"SMask"));
        let page_content = doc.get_page_content(page_id);
        let page_content = String::from_utf8(page_content).unwrap();
        assert!(page_content.contains("3 Tr"));
        assert!(page_content.contains("<010203040502>"));
        assert_eq!(fs::read(&src).unwrap(), original);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn merge_keeps_page_order_and_count() {
        let dir = temp_dir("merge");
        let a = dir.join("a.pdf");
        let b = dir.join("b.pdf");
        write_text_pdf(&a, &["A one", "A two"]);
        write_text_pdf(&b, &["B one"]);
        let dst = dir.join("a-merged.pdf");
        let ctl = JobCancellation::new();
        write_merge(&[a.clone(), b.clone()], &dst, &ctl).unwrap();
        let merged = Document::load(&dst).unwrap();
        assert_eq!(merged.get_pages().len(), 3);
        let first = merged.extract_text(&[1]).unwrap();
        let last = merged.extract_text(&[3]).unwrap();
        assert!(first.contains("A one"), "{first}");
        assert!(last.contains("B one"), "{last}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn split_writes_one_pdf_per_page() {
        let dir = temp_dir("split");
        let src = dir.join("resume.pdf");
        write_text_pdf(&src, &["One", "Two", "Three"]);
        let ctl = JobCancellation::new();
        let made = write_split(&src, &ctl, |_| {}).unwrap();
        let names: Vec<String> = made
            .iter()
            .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "resume-page-1.pdf",
                "resume-page-2.pdf",
                "resume-page-3.pdf"
            ]
        );
        let two = Document::load(&made[1].0).unwrap();
        assert_eq!(two.get_pages().len(), 1);
        assert!(two.extract_text(&[1]).unwrap().contains("Two"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compress_is_smaller_or_refuses() {
        let dir = temp_dir("compress");
        let src = dir.join("resume.pdf");
        let long = "Lorem ipsum dolor sit amet ".repeat(40);
        let pages: Vec<&str> = std::iter::repeat_n(long.as_str(), 20).collect();
        write_text_pdf(&src, &pages);
        let dst = dir.join("resume-compressed.pdf");
        let ctl = JobCancellation::new();
        let size = write_compress(&src, &dst, &ctl).unwrap();
        assert!(size < fs::metadata(&src).unwrap().len());
        assert_eq!(Document::load(&dst).unwrap().get_pages().len(), 20);

        // Compressing the compressed file again cannot get smaller.
        let again = dir.join("again.pdf");
        let err = write_compress(&dst, &again, &JobCancellation::new()).unwrap_err();
        assert!(err.title.starts_with("Couldn't make"), "{}", err.title);
        assert!(!again.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn protect_needs_the_password_to_open() {
        let dir = temp_dir("protect");
        let src = dir.join("resume.pdf");
        write_text_pdf(&src, &["Secret page"]);
        let dst = dir.join("resume-protected.pdf");
        let ctl = JobCancellation::new();
        write_protected(&src, &dst, "hunter2", &ctl).unwrap();
        let bytes = fs::read(&dst).unwrap();
        assert!(
            bytes.windows(8).any(|w| w == b"/Encrypt"),
            "output must carry an /Encrypt dictionary"
        );
        let opened =
            Document::load_mem_with_options(&bytes, lopdf::LoadOptions::with_password("hunter2"))
                .unwrap();
        assert!(opened.extract_text(&[1]).unwrap().contains("Secret page"));
        assert!(
            !String::from_utf8_lossy(&bytes).contains("hunter2"),
            "password must not be stored in clear"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn page_names_follow_spec() {
        let src = Path::new("C:/x/resume.pdf");
        let one = page_image_names(src, 1, PageImage::Jpg);
        assert_eq!(one[0].file_name().unwrap(), "resume.jpg");
        let many = page_image_names(src, 2, PageImage::Png);
        assert_eq!(many[1].file_name().unwrap(), "resume-page-2.png");
    }

    #[test]
    fn damaged_pdf_is_plain_english() {
        let dir = temp_dir("damaged");
        let src = dir.join("resume.pdf");
        fs::write(&src, b"%PDF-1.4\n1 0 obj << /Type /Catalog").unwrap();
        let err = write_text(&src, &dir.join("resume.txt"), &JobCancellation::new()).unwrap_err();
        assert!(
            err.title.starts_with("Couldn't read resume.pdf"),
            "{}",
            err.title
        );
        assert!(!dir.join("resume.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
