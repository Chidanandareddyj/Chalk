//! File kind detection, wheel tiles, output plans and captions.
//! See SPEC.md §4, §6 and §13.

use crate::job::names::output_path;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Image,
    Video,
    Pdf,
    Docx,
    Audio,
}

/// Every action that can appear on a wheel or in More.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionId {
    // Image wheel
    ImageJpg,
    ImagePdf,
    ImageWebp,
    ImageCompress,
    ImageFit1Mb,
    ImageFit100Kb,
    ImageFit50Kb,
    // Image More (SPEC.md §6.1)
    ImageAvif,
    ImageTiff,
    ImageGif,
    ImageBmp,
    ImageIco,
    ImageFit200Kb,
    ImageFit500Kb,
    ImageFit2Mb,
    ImageFitCustom,
    ImageResize,
    ImageHeic,
    ImageOcr,
    ImageSearchablePdf,
    // Video wheel
    VideoMp4,
    VideoGif,
    VideoMp3,
    VideoCompress,
    VideoFit25Mb,
    VideoFit10Mb,
    VideoFit20Mb,
    // Video More (SPEC.md §6.2)
    VideoMov,
    VideoMkv,
    VideoWebm,
    VideoM4a,
    VideoWav,
    VideoFitCustom,
    VideoTrim,
    // PDF wheel
    PdfJpg,
    PdfPng,
    PdfText,
    PdfPassword,
    PdfMerge,
    PdfCompress,
    PdfSplit,
    // Word wheel
    DocxPdf,
    DocxText,
    DocxHtml,
    DocxPng,
    DocxZip,
    // Audio wheel
    AudioM4a,
    AudioWav,
    AudioFlac,
    AudioTrim,
    AudioJoin,
    AudioMp3,
    AudioEvenOut,
    // Shared
    More,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub id: ActionId,
    pub label: &'static str,
    pub sub: &'static str,
    pub enabled: bool,
}

const fn tile(id: ActionId, label: &'static str, sub: &'static str, enabled: bool) -> Tile {
    Tile {
        id,
        label,
        sub,
        enabled,
    }
}

fn kind_of_ext(ext: &str) -> Option<FileKind> {
    match ext {
        "png" | "jpg" | "jpeg" | "jfif" | "jpe" | "webp" | "heic" | "heif" | "tif" | "tiff"
        | "bmp" | "gif" | "ico" | "avif" => Some(FileKind::Image),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => Some(FileKind::Video),
        "pdf" => Some(FileKind::Pdf),
        "docx" => Some(FileKind::Docx),
        "m4a" | "mp3" | "wav" | "flac" | "aac" | "ogg" | "opus" | "wma" => Some(FileKind::Audio),
        _ => None,
    }
}

fn kind_of_path(path: &Path) -> Option<FileKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    kind_of_ext(&ext)
}

/// Kind of the drag, or `None` if empty, unknown, or mixed (SPEC.md §6.6).
pub fn kind_of(paths: &[PathBuf]) -> Option<FileKind> {
    let mut kind = None;
    for path in paths {
        let next = kind_of_path(path)?;
        match kind {
            None => kind = Some(next),
            Some(current) if current == next => {}
            Some(_) => return None,
        }
    }
    kind
}

/// Word sits at -90 - 120 so its six tiles match `word-wheel.png`; every other
/// wheel starts at 12 o'clock.
pub fn wheel_start_deg(kind: FileKind) -> f32 {
    match kind {
        FileKind::Docx => -210.0,
        _ => -90.0,
    }
}

/// The wheel for `kind`. Merge and Join are muted unless the drag has enough
/// files; every other tile is always enabled.
pub fn wheel(kind: FileKind, paths: &[PathBuf]) -> Vec<Tile> {
    let many = paths.len() >= 2;

    match kind {
        FileKind::Image => vec![
            tile(ActionId::ImageJpg, "JPG", "Convert", true),
            tile(ActionId::ImagePdf, "PDF", "Convert", true),
            tile(ActionId::ImageWebp, "WebP", "Convert", true),
            tile(ActionId::ImageCompress, "Compress", "Edit", true),
            tile(ActionId::More, "More", "All actions", true),
            tile(ActionId::ImageFit1Mb, "1 MB", "Fit under", true),
            tile(ActionId::ImageFit100Kb, "100 KB", "Fit under", true),
            tile(ActionId::ImageFit50Kb, "50 KB", "Fit under", true),
        ],
        FileKind::Video => vec![
            tile(ActionId::VideoMp4, "MP4", "Convert", true),
            tile(ActionId::VideoGif, "GIF", "Convert", true),
            tile(ActionId::VideoMp3, "MP3", "Audio only", true),
            tile(ActionId::VideoCompress, "Compress", "Edit", true),
            tile(ActionId::More, "More", "All actions", true),
            tile(ActionId::VideoFit25Mb, "25 MB", "Fit under", true),
            tile(ActionId::VideoFit10Mb, "10 MB", "Fit under", true),
            tile(ActionId::VideoFit20Mb, "20 MB", "Fit under", true),
        ],
        FileKind::Pdf => vec![
            tile(ActionId::PdfJpg, "JPG", "Each page", true),
            tile(ActionId::PdfPng, "PNG", "Each page", true),
            tile(ActionId::PdfText, "Text", "Extract", true),
            tile(ActionId::PdfPassword, "Password", "Protect", true),
            tile(ActionId::More, "More", "All actions", true),
            tile(ActionId::PdfMerge, "Merge", "Join files", many),
            tile(ActionId::PdfCompress, "Compress", "Smaller", true),
            tile(ActionId::PdfSplit, "Split", "Into pages", true),
        ],
        FileKind::Docx => vec![
            tile(ActionId::DocxPdf, "PDF", "Convert", true),
            tile(ActionId::DocxText, "Text", "Convert", true),
            tile(ActionId::DocxHtml, "HTML", "Web page", true),
            tile(ActionId::DocxPng, "PNG", "Image", true),
            tile(ActionId::DocxZip, "ZIP", "Archive", true),
            tile(ActionId::More, "More", "All actions", true),
        ],
        FileKind::Audio => vec![
            tile(ActionId::AudioM4a, "M4A", "Convert", true),
            tile(ActionId::AudioWav, "WAV", "Convert", true),
            tile(ActionId::AudioFlac, "FLAC", "Convert", true),
            tile(ActionId::AudioTrim, "Trim", "Edit", true),
            tile(ActionId::More, "More", "All actions", true),
            tile(ActionId::AudioJoin, "Join", "With others", many),
            tile(ActionId::AudioMp3, "MP3", "Convert", true),
            tile(ActionId::AudioEvenOut, "Even out", "Volume", true),
        ],
    }
}

/// Image compress keeps jpg/jpeg/webp/png; anything else becomes jpg.
fn compress_ext(source: &Path) -> String {
    match source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg" | "webp" | "png") => source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_string(),
        _ => "jpg".to_string(),
    }
}

/// Audio edits keep the source container; unknown extensions fall back to m4a.
fn audio_ext(source: &Path) -> String {
    match source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("m4a" | "mp3" | "wav" | "flac" | "aac" | "ogg" | "opus" | "wma") => source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("m4a")
            .to_string(),
        _ => "m4a".to_string(),
    }
}

/// Video trim keeps mp4/mov/mkv/webm/m4v; anything else becomes mp4.
fn video_ext(source: &Path) -> String {
    match source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some(ext @ ("mp4" | "mov" | "mkv" | "webm" | "m4v")) => ext.to_string(),
        _ => "mp4".to_string(),
    }
}

/// Suffix and extension for one source file, or `None` when the action has no
/// per-file output (`More`, `PdfMerge`, `AudioJoin`).
fn plan_for(action: ActionId, source: &Path) -> Option<(Option<&'static str>, String)> {
    use ActionId::*;

    let plan = match action {
        ImageJpg => (None, "jpg".to_string()),
        ImagePdf => (None, "pdf".to_string()),
        ImageWebp => (None, "webp".to_string()),
        ImageCompress => (Some("-compressed"), compress_ext(source)),
        ImageFit1Mb => (Some("-1mb"), "jpg".to_string()),
        ImageFit100Kb => (Some("-100kb"), "jpg".to_string()),
        ImageFit50Kb => (Some("-50kb"), "jpg".to_string()),
        ImageAvif => (None, "avif".to_string()),
        ImageTiff => (None, "tiff".to_string()),
        ImageGif => (None, "gif".to_string()),
        ImageBmp => (None, "bmp".to_string()),
        ImageIco => (None, "ico".to_string()),
        ImageHeic => (None, "heic".to_string()),
        ImageOcr => (None, "txt".to_string()),
        ImageSearchablePdf => (Some("-searchable"), "pdf".to_string()),
        ImageFit200Kb => (Some("-200kb"), "jpg".to_string()),
        ImageFit500Kb => (Some("-500kb"), "jpg".to_string()),
        ImageFit2Mb => (Some("-2mb"), "jpg".to_string()),

        VideoMp4 => (None, "mp4".to_string()),
        VideoGif => (None, "gif".to_string()),
        VideoMp3 => (None, "mp3".to_string()),
        VideoCompress => (Some("-compressed"), "mp4".to_string()),
        VideoFit25Mb => (Some("-25mb"), "mp4".to_string()),
        VideoFit10Mb => (Some("-10mb"), "mp4".to_string()),
        VideoFit20Mb => (Some("-20mb"), "mp4".to_string()),
        VideoMov => (None, "mov".to_string()),
        VideoMkv => (None, "mkv".to_string()),
        VideoWebm => (None, "webm".to_string()),
        VideoM4a => (None, "m4a".to_string()),
        VideoWav => (None, "wav".to_string()),
        VideoTrim => (Some("-trim"), video_ext(source)),

        PdfJpg => (None, "jpg".to_string()),
        PdfPng => (None, "png".to_string()),
        PdfText => (None, "txt".to_string()),
        PdfPassword => (Some("-protected"), "pdf".to_string()),
        PdfCompress => (Some("-compressed"), "pdf".to_string()),
        PdfSplit => (Some("-page-1"), "pdf".to_string()),

        DocxPdf => (None, "pdf".to_string()),
        DocxText => (None, "txt".to_string()),
        DocxHtml => (None, "html".to_string()),
        DocxPng => (None, "png".to_string()),
        DocxZip => (None, "zip".to_string()),

        AudioM4a => (None, "m4a".to_string()),
        AudioWav => (None, "wav".to_string()),
        AudioFlac => (None, "flac".to_string()),
        AudioTrim => (Some("-trim"), audio_ext(source)),
        AudioMp3 => (None, "mp3".to_string()),
        AudioEvenOut => (Some("-even"), audio_ext(source)),

        // Named after the user's answer (size or WxH); see `output_plan_with`.
        ImageFitCustom | ImageResize | VideoFitCustom => return None,
        More | PdfMerge | AudioJoin => return None,
    };

    Some(plan)
}

/// Output paths for `action`, never equal to a source and never overwriting an
/// existing file (SPEC.md §6.7).
pub fn output_plan(action: ActionId, sources: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    use ActionId::*;

    let first = sources.first().ok_or_else(|| "no files".to_string())?;

    match action {
        More => Ok(Vec::new()),
        PdfMerge => {
            if sources.len() < 2 {
                return Err("needs more than one PDF".to_string());
            }
            Ok(vec![output_path(first, Some("-merged"), "pdf")])
        }
        AudioJoin => {
            if sources.len() < 2 {
                return Err("needs more than one audio file".to_string());
            }
            Ok(vec![output_path(first, Some("-joined"), "m4a")])
        }
        _ => Ok(sources
            .iter()
            .filter_map(|source| {
                let (suffix, ext) = plan_for(action, source)?;
                Some(output_path(source, suffix, &ext))
            })
            .collect()),
    }
}

/// Like [`output_plan`], but also names actions that depend on the answer
/// from the question card (custom size, exact size).
pub fn output_plan_with(
    action: ActionId,
    sources: &[PathBuf],
    params: &crate::engine::JobParams,
) -> Result<Vec<PathBuf>, String> {
    use crate::engine::size_suffix;
    use ActionId::*;

    match action {
        ImageFitCustom | VideoFitCustom => {
            let target = params.target_bytes.ok_or("needs a size")?;
            let ext = if action == ImageFitCustom {
                "jpg"
            } else {
                "mp4"
            };
            Ok(sources
                .iter()
                .map(|s| output_path(s, Some(&size_suffix(target)), ext))
                .collect())
        }
        ImageResize => {
            let (w, h) = params.width.zip(params.height).ok_or("needs a size")?;
            Ok(sources
                .iter()
                .map(|s| {
                    let ext = match compress_ext(s).to_ascii_lowercase().as_str() {
                        "jpg" | "jpeg" => "jpg",
                        _ => "png",
                    };
                    output_path(s, Some(&format!("-{w}x{h}")), ext)
                })
                .collect())
        }
        _ => output_plan(action, sources),
    }
}

/// Actions that ask a small question on the card before they run.
pub fn needs_question(action: ActionId) -> bool {
    use ActionId::*;
    matches!(
        action,
        PdfPassword | AudioTrim | VideoTrim | ImageFitCustom | VideoFitCustom | ImageResize
    )
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Caption above the wheel: always `makes <exact output file name>`.
pub fn caption(action: ActionId, sources: &[PathBuf]) -> String {
    match action {
        ActionId::More => return "see all actions".to_string(),
        ActionId::PdfMerge if sources.len() < 2 => {
            return "needs more than one PDF".to_string();
        }
        ActionId::AudioJoin if sources.len() < 2 => {
            return "needs more than one audio file".to_string();
        }
        _ => {}
    }

    match output_plan(action, sources) {
        Ok(outputs) if !outputs.is_empty() => {
            let first = display_name(&outputs[0]);
            if outputs.len() > 1 {
                format!("makes {} (+{} more)", first, outputs.len() - 1)
            } else {
                format!("makes {first}")
            }
        }
        _ => "nothing to make".to_string(),
    }
}

// --- More panel (SPEC.md §6, Phase 6) -----------------------------------------

/// One chip / result row in the More panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoreRow {
    pub id: ActionId,
    pub label: &'static str,
    /// Small Space Mono tag after the label (`Text OCR`).
    pub tag: &'static str,
    /// Size chips use Space Mono.
    pub mono: bool,
    /// Opens a small question before running (dashed chip, label ends in `…`).
    pub asks: bool,
    /// Extra words search matches besides label and tag.
    pub keywords: &'static str,
    /// What it does, before ` → output-name`.
    pub what: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoreGroup {
    pub title: &'static str,
    pub rows: Vec<MoreRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoreCatalog {
    pub groups: Vec<MoreGroup>,
}

impl MoreCatalog {
    /// Number of actions actually shown. The search placeholder and `N of M`
    /// use this, so the count always matches the chips (SPEC.md §2).
    pub fn total(&self) -> usize {
        self.groups.iter().map(|g| g.rows.len()).sum()
    }
}

const fn row(
    id: ActionId,
    label: &'static str,
    keywords: &'static str,
    what: &'static str,
) -> MoreRow {
    MoreRow {
        id,
        label,
        tag: "",
        mono: false,
        asks: false,
        keywords,
        what,
    }
}

const fn size_row(id: ActionId, label: &'static str, what: &'static str) -> MoreRow {
    MoreRow {
        id,
        label,
        tag: "",
        mono: true,
        asks: false,
        keywords: match id {
            ActionId::VideoFit10Mb | ActionId::VideoFit20Mb | ActionId::VideoFit25Mb => {
                "fit under size mp4"
            }
            _ => "fit under size jpg",
        },
        what,
    }
}

const fn ask_row(
    id: ActionId,
    label: &'static str,
    keywords: &'static str,
    what: &'static str,
) -> MoreRow {
    MoreRow {
        id,
        label,
        tag: "",
        mono: false,
        asks: true,
        keywords,
        what,
    }
}

fn group(title: &'static str, rows: Vec<MoreRow>) -> MoreGroup {
    MoreGroup { title, rows }
}

/// The More list for `kind`. HEIC is listed only when the installed WIC HEIF
/// encoder can complete a real HEVC encode. OCR actions use Windows.Media.Ocr
/// (with a plain-English error when no language is installed); background
/// removal stays hidden until its bundled model and runtime are available.
pub fn more(kind: FileKind, paths: &[PathBuf]) -> MoreCatalog {
    use ActionId::*;
    let many = paths.len() >= 2;
    let groups = match kind {
        FileKind::Image => {
            let mut convert = vec![
                row(ImageJpg, "JPG", "jpeg convert", "Convert to JPG"),
                row(
                    ImagePdf,
                    "PDF",
                    "convert",
                    "One page, the photo at full size",
                ),
                row(ImageWebp, "WebP", "convert", "Smaller file, same look"),
                row(ImageAvif, "AVIF", "convert", "Very small, newer format"),
                row(ImageTiff, "TIFF", "tif convert", "Lossless, for print"),
                row(ImageGif, "GIF", "convert", "Simple picture, 256 colours"),
                row(
                    ImageBmp,
                    "BMP",
                    "bitmap convert",
                    "Plain bitmap, no compression",
                ),
                row(
                    ImageIco,
                    "ICO",
                    "icon convert",
                    "Windows icon, up to 256 px",
                ),
            ];
            if crate::engine::image::heic_encoder_available() {
                convert.push(row(
                    ImageHeic,
                    "HEIC",
                    "heif hevc convert",
                    "HEIF image using HEVC",
                ));
            }
            vec![
                group("Convert to", convert),
                group(
                    "Fit under a size",
                    vec![
                        size_row(ImageFit50Kb, "50 KB", "Fit under 50 KB as JPG"),
                        size_row(ImageFit100Kb, "100 KB", "Fit under 100 KB as JPG"),
                        size_row(ImageFit200Kb, "200 KB", "Fit under 200 KB as JPG"),
                        size_row(ImageFit500Kb, "500 KB", "Fit under 500 KB as JPG"),
                        size_row(ImageFit1Mb, "1 MB", "Fit under 1 MB as JPG"),
                        size_row(ImageFit2Mb, "2 MB", "Fit under 2 MB as JPG"),
                        ask_row(
                            ImageFitCustom,
                            "Custom size…",
                            "kb mb fit under size",
                            "Fit under a size you type",
                        ),
                    ],
                ),
                group(
                    "Edit",
                    vec![
                        row(
                            ImageCompress,
                            "Compress",
                            "smaller shrink",
                            "Smaller, same format",
                        ),
                        ask_row(
                            ImageResize,
                            "Resize to exact size…",
                            "dimensions pixels px width height",
                            "Width × height you type",
                        ),
                    ],
                ),
                group(
                    "Read the text",
                    vec![
                        MoreRow {
                            id: ImageOcr,
                            label: "Text",
                            tag: "OCR",
                            mono: false,
                            asks: false,
                            keywords: "read recognize extract words",
                            what: "The words, as plain text",
                        },
                        row(
                            ImageSearchablePdf,
                            "Searchable PDF",
                            "ocr text recognize",
                            "Photo with searchable text",
                        ),
                    ],
                ),
            ]
        }
        FileKind::Video => vec![
            group(
                "Convert to",
                vec![
                    row(VideoMp4, "MP4", "convert h264", "Plays everywhere"),
                    row(VideoMov, "MOV", "convert quicktime", "QuickTime movie"),
                    row(VideoMkv, "MKV", "convert matroska", "Matroska video"),
                    row(VideoWebm, "WebM", "convert vp9 web", "For the web"),
                    row(VideoGif, "GIF", "convert animation", "Short silent loop"),
                ],
            ),
            group(
                "Audio only",
                vec![
                    row(VideoMp3, "MP3", "audio sound music", "Just the sound"),
                    row(VideoM4a, "M4A", "audio sound aac", "Just the sound"),
                    row(
                        VideoWav,
                        "WAV",
                        "audio sound",
                        "Just the sound, uncompressed",
                    ),
                ],
            ),
            group(
                "Fit under a size",
                vec![
                    size_row(VideoFit10Mb, "10 MB", "Fit under 10 MB as MP4"),
                    size_row(VideoFit20Mb, "20 MB", "Fit under 20 MB as MP4"),
                    size_row(VideoFit25Mb, "25 MB", "Fit under 25 MB as MP4"),
                    ask_row(
                        VideoFitCustom,
                        "Custom size…",
                        "mb fit under size",
                        "Fit under a size you type",
                    ),
                ],
            ),
            group(
                "Edit",
                vec![
                    row(VideoCompress, "Compress", "smaller shrink", "Smaller MP4"),
                    ask_row(
                        VideoTrim,
                        "Trim…",
                        "cut start end",
                        "Keep the part you pick",
                    ),
                ],
            ),
        ],
        FileKind::Pdf => {
            let mut pages = Vec::new();
            if many {
                pages.push(row(PdfMerge, "Merge", "join combine", "All PDFs in one"));
            }
            pages.push(row(PdfSplit, "Split", "pages separate", "One PDF per page"));
            vec![
                group(
                    "Convert to",
                    vec![
                        row(
                            PdfJpg,
                            "JPG",
                            "jpeg pictures images each page",
                            "Each page as a picture",
                        ),
                        row(
                            PdfPng,
                            "PNG",
                            "pictures images each page",
                            "Each page as a picture",
                        ),
                        row(PdfText, "Text", "txt extract", "The words, as plain text"),
                    ],
                ),
                group("Pages", pages),
                group(
                    "Edit",
                    vec![
                        row(PdfCompress, "Compress", "smaller shrink", "Smaller PDF"),
                        ask_row(
                            PdfPassword,
                            "Password…",
                            "protect lock encrypt",
                            "Needs a password to open",
                        ),
                    ],
                ),
            ]
        }
        FileKind::Docx => vec![group(
            "Convert to",
            vec![
                row(DocxPdf, "PDF", "convert", "Pages you can share"),
                row(DocxText, "Text", "txt convert", "The words, as plain text"),
                row(DocxHtml, "HTML", "web page", "A simple web page"),
                row(DocxPng, "PNG", "image picture", "Each page as a picture"),
                row(DocxZip, "ZIP", "archive compress", "The document, zipped"),
            ],
        )],
        FileKind::Audio => {
            let mut edit = vec![
                ask_row(
                    AudioTrim,
                    "Trim…",
                    "cut start end",
                    "Keep the part you pick",
                ),
                row(
                    AudioEvenOut,
                    "Even out",
                    "volume loudness normalize",
                    "Same loudness all the way",
                ),
            ];
            if many {
                edit.push(row(
                    AudioJoin,
                    "Join",
                    "combine merge",
                    "All files in one M4A",
                ));
            }
            vec![
                group(
                    "Convert to",
                    vec![
                        row(AudioM4a, "M4A", "aac convert", "Small, plays everywhere"),
                        row(AudioMp3, "MP3", "convert", "Plays everywhere"),
                        row(AudioWav, "WAV", "convert", "Uncompressed"),
                        row(AudioFlac, "FLAC", "convert lossless", "Lossless"),
                    ],
                ),
                group("Edit", edit),
            ]
        }
    };
    MoreCatalog { groups }
}

/// Rows whose label, tag or keywords contain `q` (case-insensitive), in
/// panel order. An empty query matches everything.
#[cfg(test)]
fn search_more(cat: &MoreCatalog, q: &str) -> Vec<MoreRow> {
    let q = q.trim().to_lowercase();
    cat.groups
        .iter()
        .flat_map(|g| g.rows.iter())
        .filter(|r| {
            q.is_empty()
                || r.label.to_lowercase().contains(&q)
                || r.tag.to_lowercase().contains(&q)
                || r.keywords.contains(q.as_str())
        })
        .copied()
        .collect()
}

/// Result-row description: `One page, the photo at full size → photo.pdf`.
pub fn more_description(r: &MoreRow, sources: &[PathBuf]) -> String {
    if r.asks {
        return r.what.to_string();
    }
    match output_plan(r.id, sources) {
        Ok(outputs) if !outputs.is_empty() => {
            let name = display_name(&outputs[0]);
            if outputs.len() > 1 {
                format!("{} → {} (+{} more)", r.what, name, outputs.len() - 1)
            } else {
                format!("{} → {name}", r.what)
            }
        }
        _ => r.what.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{ActionId, FileKind, Tile, caption, kind_of, output_plan, wheel, wheel_start_deg};
    use super::{more, more_description, search_more};
    use std::fs;
    use std::path::PathBuf;

    fn p(name: &str) -> PathBuf {
        PathBuf::from(name)
    }

    fn find(tiles: &[Tile], id: ActionId) -> Tile {
        *tiles.iter().find(|t| t.id == id).expect("tile present")
    }

    #[test]
    fn merge_enabled_only_with_two_pdfs() {
        let one = [p("resume.pdf")];
        let two = [p("resume.pdf"), p("notes.pdf")];

        assert!(!find(&wheel(FileKind::Pdf, &one), ActionId::PdfMerge).enabled);
        assert!(find(&wheel(FileKind::Pdf, &two), ActionId::PdfMerge).enabled);
    }

    #[test]
    fn join_enabled_only_with_two_audio_files() {
        let one = [p("talk.m4a")];
        let two = [p("talk.m4a"), p("music.mp3")];

        assert!(!find(&wheel(FileKind::Audio, &one), ActionId::AudioJoin).enabled);
        assert!(find(&wheel(FileKind::Audio, &two), ActionId::AudioJoin).enabled);
    }

    #[test]
    fn word_has_six_tiles_and_its_own_start() {
        let tiles = wheel(FileKind::Docx, &[p("notes.docx")]);
        assert_eq!(tiles.len(), 6);
        assert_eq!(wheel_start_deg(FileKind::Docx), -210.0);
        assert_eq!(wheel_start_deg(FileKind::Image), -90.0);
    }

    #[test]
    fn image_has_eight_tiles_and_all_actions_label() {
        let tiles = wheel(FileKind::Image, &[p("photo.png")]);
        assert_eq!(tiles.len(), 8);
        let more = find(&tiles, ActionId::More);
        assert_eq!(more.label, "More");
        assert_eq!(more.sub, "All actions");
    }

    #[test]
    fn wheel_copy_matches_mockups() {
        let audio = wheel(FileKind::Audio, &[p("talk.m4a")]);
        assert_eq!(find(&audio, ActionId::AudioTrim).sub, "Edit");
        assert_eq!(find(&audio, ActionId::AudioJoin).sub, "With others");
        assert_eq!(find(&audio, ActionId::AudioEvenOut).sub, "Volume");

        let pdf = wheel(FileKind::Pdf, &[p("resume.pdf")]);
        assert_eq!(find(&pdf, ActionId::PdfJpg).sub, "Each page");
        assert_eq!(find(&pdf, ActionId::PdfMerge).sub, "Join files");
        assert_eq!(find(&pdf, ActionId::PdfCompress).sub, "Smaller");

        let video = wheel(FileKind::Video, &[p("intro.mp4")]);
        assert_eq!(find(&video, ActionId::VideoMp3).sub, "Audio only");
        assert_eq!(find(&video, ActionId::VideoFit10Mb).label, "10 MB");

        let word = wheel(FileKind::Docx, &[p("notes.docx")]);
        assert_eq!(find(&word, ActionId::DocxHtml).sub, "Web page");
        assert_eq!(find(&word, ActionId::DocxZip).sub, "Archive");
    }

    #[test]
    fn kind_of_accepts_one_kind_and_rejects_mixed_or_unknown() {
        assert_eq!(kind_of(&[]), None);
        assert_eq!(kind_of(&[p("photo.png")]), Some(FileKind::Image));
        assert_eq!(
            kind_of(&[p("photo.png"), p("second.jpg")]),
            Some(FileKind::Image)
        );
        assert_eq!(kind_of(&[p("photo.png"), p("resume.pdf")]), None);
        assert_eq!(kind_of(&[p("notes.xyz")]), None);
        assert_eq!(kind_of(&[p("notes")]), None);
        // Extension matching is case-insensitive.
        assert_eq!(kind_of(&[p("INTRO.MP4")]), Some(FileKind::Video));
        // gif is an image by extension on DragEnter.
        assert_eq!(kind_of(&[p("loop.gif")]), Some(FileKind::Image));
    }

    #[test]
    fn caption_names_the_output() {
        let dir = std::env::temp_dir().join(format!("chalk-catalog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let photo = dir.join("photo.png");
        assert_eq!(
            caption(ActionId::ImageFit100Kb, std::slice::from_ref(&photo)),
            "makes photo-100kb.jpg"
        );

        let more = caption(ActionId::More, &[photo]);
        assert_eq!(more, "see all actions");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn heic_output_uses_a_new_heic_path_even_for_a_heic_source() {
        let png_output = output_plan(ActionId::ImageHeic, &[p("photo.png")]).unwrap();
        assert_eq!(png_output[0].file_name().unwrap(), "photo.heic");

        let heic_source = p("photo.heic");
        let heic_output =
            output_plan(ActionId::ImageHeic, std::slice::from_ref(&heic_source)).unwrap();
        assert_ne!(heic_output[0], heic_source);
        assert_eq!(heic_output[0].file_name().unwrap(), "photo-heic.heic");
    }

    #[test]
    fn caption_counts_multiple_outputs() {
        let sources = [p("a.png"), p("b.png")];
        assert_eq!(
            caption(ActionId::ImageFit50Kb, &sources),
            "makes a-50kb.jpg (+1 more)"
        );
    }

    #[test]
    fn image_more_lists_only_runnable_actions_and_counts_them() {
        let cat = more(FileKind::Image, &[p("photo.png")]);
        let heic_available = crate::engine::image::heic_encoder_available();
        let labels: Vec<&str> = cat
            .groups
            .iter()
            .flat_map(|g| g.rows.iter().map(|r| r.label))
            .collect();
        assert_eq!(cat.total(), labels.len());
        assert_eq!(cat.total(), 19 + usize::from(heic_available));
        assert_eq!(labels.contains(&"HEIC"), heic_available);
        assert!(labels.contains(&"Text"));
        assert!(labels.contains(&"Searchable PDF"));
        assert!(!cat.groups[3].rows[0].tag.is_empty());
        assert_eq!(cat.groups[3].rows[0].tag, "OCR");
        assert!(
            !labels.contains(&"Remove background"),
            "background removal must stay hidden until its bundled engine is available"
        );
        assert_eq!(cat.groups[0].title, "Convert to");
        assert_eq!(cat.groups[1].title, "Fit under a size");
        assert_eq!(cat.groups[2].title, "Edit");
        assert_eq!(cat.groups[3].title, "Read the text");
    }

    #[test]
    fn image_ocr_actions_plan_the_specified_output_names() {
        let text = output_plan(ActionId::ImageOcr, &[p("photo.png")]).unwrap();
        assert_eq!(text[0].file_name().unwrap(), "photo.txt");
        let searchable = output_plan(ActionId::ImageSearchablePdf, &[p("photo.png")]).unwrap();
        assert_eq!(searchable[0].file_name().unwrap(), "photo-searchable.pdf");
    }

    #[test]
    fn more_search_matches_label_tag_and_keywords() {
        let cat = more(FileKind::Image, &[p("photo.png")]);
        let pdf: Vec<_> = search_more(&cat, "PDF").iter().map(|r| r.label).collect();
        assert_eq!(pdf, ["PDF", "Searchable PDF"]);
        let kb: Vec<_> = search_more(&cat, "kb").iter().map(|r| r.label).collect();
        assert_eq!(kb, ["50 KB", "100 KB", "200 KB", "500 KB", "Custom size…"]);
        assert_eq!(search_more(&cat, "").len(), cat.total());
        assert!(search_more(&cat, "zzz").is_empty());
        let row = search_more(&cat, "pdf")[0];
        assert_eq!(
            more_description(&row, &[p("photo.png")]),
            "One page, the photo at full size → photo.pdf"
        );
    }

    #[test]
    fn more_lists_for_other_kinds_follow_the_spec() {
        let video = more(FileKind::Video, &[p("intro.mp4")]);
        assert_eq!(video.total(), 14);
        let pdf_one = more(FileKind::Pdf, &[p("resume.pdf")]);
        assert!(search_more(&pdf_one, "merge").is_empty());
        let pdf_two = more(FileKind::Pdf, &[p("a.pdf"), p("b.pdf")]);
        assert_eq!(search_more(&pdf_two, "merge").len(), 1);
        assert_eq!(more(FileKind::Docx, &[p("notes.docx")]).total(), 5);
        let audio_one = more(FileKind::Audio, &[p("talk.m4a")]);
        assert!(search_more(&audio_one, "join").is_empty());
    }

    #[test]
    fn caption_handles_disabled_merge_and_join() {
        assert_eq!(
            caption(ActionId::PdfMerge, &[p("resume.pdf")]),
            "needs more than one PDF"
        );
        assert_eq!(
            caption(ActionId::AudioJoin, &[p("talk.m4a")]),
            "needs more than one audio file"
        );
    }
}
