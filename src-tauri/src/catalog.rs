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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionId {
    // Image wheel
    ImageJpg,
    ImagePdf,
    ImageWebp,
    ImageCompress,
    ImageFit1Mb,
    ImageFit100Kb,
    ImageFit50Kb,
    // Video wheel
    VideoMp4,
    VideoGif,
    VideoMp3,
    VideoCompress,
    VideoFit25Mb,
    VideoFit10Mb,
    VideoFit20Mb,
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

        VideoMp4 => (None, "mp4".to_string()),
        VideoGif => (None, "gif".to_string()),
        VideoMp3 => (None, "mp3".to_string()),
        VideoCompress => (Some("-compressed"), "mp4".to_string()),
        VideoFit25Mb => (Some("-25mb"), "mp4".to_string()),
        VideoFit10Mb => (Some("-10mb"), "mp4".to_string()),
        VideoFit20Mb => (Some("-20mb"), "mp4".to_string()),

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

#[cfg(test)]
mod tests {
    use super::{
        caption, kind_of, wheel, wheel_start_deg, ActionId, FileKind, Tile,
    };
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
    fn caption_counts_multiple_outputs() {
        let sources = [p("a.png"), p("b.png")];
        assert_eq!(
            caption(ActionId::ImageFit50Kb, &sources),
            "makes a-50kb.jpg (+1 more)"
        );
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
