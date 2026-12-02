//! Local OCR through Windows.Media.Ocr.
//! See SPEC.md §9.6.

use super::commit::{JobCancellation, write_new_file};
use super::{EngineError, cancelled_error, display_name, log_technical_error};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OcrDocument {
    pub text: String,
    pub lines: Vec<OcrLine>,
}

fn failed(src: &Path, detail: impl Into<String>) -> EngineError {
    let detail = detail.into();
    log_technical_error("ocr::recognize", &detail);
    EngineError::new(
        format!("Couldn't read text from {}.", display_name(src)),
        "Windows couldn't read this image. Nothing was made.",
        detail,
    )
}

fn language_missing(src: &Path, detail: impl Into<String>) -> EngineError {
    let detail = detail.into();
    log_technical_error("ocr::language", &detail);
    EngineError::new(
        format!("Couldn't read text from {}.", display_name(src)),
        "No Windows OCR language is ready. Install an OCR language in Windows Settings and try again. Nothing was made.",
        detail,
    )
}

/// Recognize text with OCR languages available to the current Windows user.
pub fn recognize(src: &Path, ctl: &JobCancellation) -> Result<OcrDocument, EngineError> {
    if ctl.is_cancelled() {
        return Err(cancelled_error(src));
    }
    let recognized = platform::recognize(src);
    if ctl.is_cancelled() {
        return Err(cancelled_error(src));
    }
    let result = recognized.map_err(|error| match error {
        OcrFailure::NoLanguage(detail) => language_missing(src, detail),
        OcrFailure::Other(detail) => failed(src, detail),
    })?;
    if result.text.trim().is_empty() {
        return Err(EngineError::new(
            format!("Couldn't find text in {}.", display_name(src)),
            "This image may not contain readable text. Nothing was made.",
            "Windows OCR returned no text",
        ));
    }
    Ok(result)
}

/// Write recognized text as UTF-8 with Windows line endings.
pub fn write_text(src: &Path, dst: &Path, ctl: &JobCancellation) -> Result<u64, EngineError> {
    let result = recognize(src, ctl)?;
    if ctl.is_cancelled() {
        return Err(cancelled_error(src));
    }
    let mut text = result.text.replace("\r\n", "\n").replace('\r', "\n");
    text = text.replace('\n', "\r\n");
    if !text.is_empty() && !text.ends_with("\r\n") {
        text.push_str("\r\n");
    }
    write_new_file(src, dst, text.as_bytes(), ctl)
}

enum OcrFailure {
    NoLanguage(String),
    Other(String),
}

#[cfg(windows)]
mod platform {
    use super::{OcrDocument, OcrFailure, OcrLine};
    use std::path::Path;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::{FileAccessMode, StorageFile};
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    use windows::core::HSTRING;

    struct WinRtGuard(bool);

    impl WinRtGuard {
        fn initialize() -> Result<Self, String> {
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
                .map(|()| Self(true))
                .map_err(|error| error.message().to_string())
        }
    }

    impl Drop for WinRtGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }

    pub fn recognize(src: &Path) -> Result<OcrDocument, OcrFailure> {
        use windows::Graphics::Imaging::BitmapDecoder;

        let _winrt = WinRtGuard::initialize().map_err(OcrFailure::Other)?;
        let path = std::path::absolute(src).unwrap_or_else(|_| src.to_path_buf());
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
            .and_then(|op| op.get())
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        let stream = file
            .OpenAsync(FileAccessMode::Read)
            .and_then(|op| op.get())
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        let decoder = BitmapDecoder::CreateAsync(&stream)
            .and_then(|op| op.get())
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        let width = decoder
            .PixelWidth()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        let height = decoder
            .PixelHeight()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;

        let languages = OcrEngine::AvailableRecognizerLanguages()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        if languages
            .Size()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?
            == 0
        {
            return Err(OcrFailure::NoLanguage(
                "Windows reports no installed OCR recognizer languages".into(),
            ));
        }
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|error| {
            OcrFailure::NoLanguage(format!(
                "Windows could not create an OCR engine for the user's language profile: {}",
                error.message()
            ))
        })?;
        let max_dimension = OcrEngine::MaxImageDimension()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        if width > max_dimension || height > max_dimension {
            return Err(OcrFailure::Other(format!(
                "image dimensions {width}x{height} exceed Windows OCR's {max_dimension}-pixel limit"
            )));
        }

        let bitmap = decoder
            .GetSoftwareBitmapConvertedAsync(
                windows::Graphics::Imaging::BitmapPixelFormat::Bgra8,
                windows::Graphics::Imaging::BitmapAlphaMode::Premultiplied,
            )
            .and_then(|op| op.get())
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        let recognized = engine
            .RecognizeAsync(&bitmap)
            .and_then(|op| op.get())
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;

        let mut lines = Vec::new();
        let recognized_lines = recognized
            .Lines()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
        for index in 0..recognized_lines
            .Size()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?
        {
            let line = recognized_lines
                .GetAt(index)
                .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
            let text = line
                .Text()
                .map_err(|error| OcrFailure::Other(error.message().to_string()))?
                .to_string();
            let words = line
                .Words()
                .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
            let mut bounds: Option<(f32, f32, f32, f32)> = None;
            for word_index in 0..words
                .Size()
                .map_err(|error| OcrFailure::Other(error.message().to_string()))?
            {
                let rect = words
                    .GetAt(word_index)
                    .and_then(|word| word.BoundingRect())
                    .map_err(|error| OcrFailure::Other(error.message().to_string()))?;
                let right = rect.X + rect.Width;
                let bottom = rect.Y + rect.Height;
                bounds = Some(match bounds {
                    Some((left, top, old_right, old_bottom)) => (
                        left.min(rect.X),
                        top.min(rect.Y),
                        old_right.max(right),
                        old_bottom.max(bottom),
                    ),
                    None => (rect.X, rect.Y, right, bottom),
                });
            }
            if let Some((x, y, right, bottom)) = bounds
                && !text.trim().is_empty()
            {
                lines.push(OcrLine {
                    text,
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                });
            }
        }
        let text = recognized
            .Text()
            .map_err(|error| OcrFailure::Other(error.message().to_string()))?
            .to_string();
        Ok(OcrDocument { text, lines })
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{OcrDocument, OcrFailure};
    use std::path::Path;

    pub fn recognize(_src: &Path) -> Result<OcrDocument, OcrFailure> {
        Err(OcrFailure::Other(
            "text recognition requires Windows.Media.Ocr".into(),
        ))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn generated_image_is_recognized_or_missing_language_is_plain_english() {
        let dir = std::env::temp_dir().join(format!(
            "chalk-ocr-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("hello.png");
        let dst = dir.join("hello.txt");
        let glyphs = [
            [
                "10001", "10001", "10001", "11111", "10001", "10001", "10001",
            ],
            [
                "11111", "10000", "10000", "11110", "10000", "10000", "11111",
            ],
            [
                "10000", "10000", "10000", "10000", "10000", "10000", "11111",
            ],
            [
                "10000", "10000", "10000", "10000", "10000", "10000", "11111",
            ],
            [
                "01110", "10001", "10001", "10001", "10001", "10001", "01110",
            ],
        ];
        let scale = 12u32;
        let margin = 20u32;
        let mut bitmap = image::RgbaImage::from_pixel(
            margin * 2 + 5 * scale * 5 + scale * 4,
            margin * 2 + 7 * scale,
            image::Rgba([255, 255, 255, 255]),
        );
        for (letter, glyph) in glyphs.iter().enumerate() {
            for (row, pixels) in glyph.iter().enumerate() {
                for (column, pixel) in pixels.bytes().enumerate() {
                    if pixel != b'1' {
                        continue;
                    }
                    for dy in 0..scale {
                        for dx in 0..scale {
                            bitmap.put_pixel(
                                margin + (letter as u32 * 6 + column as u32) * scale + dx,
                                margin + row as u32 * scale + dy,
                                image::Rgba([0, 0, 0, 255]),
                            );
                        }
                    }
                }
            }
        }
        bitmap.save(&src).unwrap();
        let original = fs::read(&src).unwrap();
        match recognize(&src, &JobCancellation::new()) {
            Ok(result) => {
                assert!(
                    result.text.to_ascii_uppercase().contains("HELLO"),
                    "{:?}",
                    result.text
                );
                write_text(&src, &dst, &JobCancellation::new()).unwrap();
                assert!(fs::read_to_string(&dst).unwrap().contains("HELLO"));
                assert_eq!(fs::read(&src).unwrap(), original);
            }
            Err(error) => assert!(
                error
                    .body
                    .contains("Install an OCR language in Windows Settings"),
                "{}",
                error.body
            ),
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
