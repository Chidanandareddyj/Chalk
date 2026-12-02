//! In-process image convert / compress / fit-under / PDF. SPEC.md §9.3.

use super::{EngineError, cancelled_error, display_name, log_technical_error};
use crate::catalog::ActionId;
use image::imageops::FilterType;
use image::{DynamicImage, ImageEncoder, ImageFormat, RgbImage};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageOutputFormat {
    Jpg,
    Webp,
    Png,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobPhase {
    Running,
    Cancelled,
    Completed,
}

struct JobControlState {
    phase: JobPhase,
    committed_outputs: Vec<PathBuf>,
}

/// Coordinates cancellation with atomic output commits. The fast atomic flag is
/// polled during image work; the mutex makes the final rename and cancellation
/// request mutually exclusive.
pub struct JobCancellation {
    cancelled: AtomicBool,
    state: Mutex<JobControlState>,
}

impl JobCancellation {
    pub fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            state: Mutex::new(JobControlState {
                phase: JobPhase::Running,
                committed_outputs: Vec::new(),
            }),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Returns true only when cancellation wins against final job completion.
    /// Any outputs already committed by this job are removed before returning.
    pub fn cancel(&self) -> bool {
        let committed_outputs = {
            let Ok(mut state) = self.state.lock() else {
                return false;
            };
            if state.phase != JobPhase::Running {
                return false;
            }
            state.phase = JobPhase::Cancelled;
            self.cancelled.store(true, Ordering::Relaxed);
            state.committed_outputs.clone()
        };

        for output in committed_outputs {
            if let Err(error) = fs::remove_file(&output)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                log_technical_error("image::cancel_cleanup", &error.to_string());
            }
        }
        true
    }

    /// Marks a finished success or error as terminal. If cancellation already
    /// won, returns false so the manager can keep the card hidden.
    pub fn finish(&self) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        match state.phase {
            JobPhase::Running => {
                state.phase = JobPhase::Completed;
                true
            }
            JobPhase::Completed => true,
            JobPhase::Cancelled => false,
        }
    }

    fn commit_part_file(&self, part: &Path, dst: &Path) -> Result<u64, String> {
        let mut state = self.state.lock().map_err(|e| e.to_string())?;
        if state.phase != JobPhase::Running {
            return Err("image job was cancelled or already completed".into());
        }

        move_part_no_replace(part, dst)?;
        let size = match fs::metadata(dst) {
            Ok(metadata) => metadata.len(),
            Err(error) => {
                if let Err(cleanup_error) = fs::remove_file(dst) {
                    log_technical_error("image::metadata_cleanup", &cleanup_error.to_string());
                }
                return Err(error.to_string());
            }
        };
        state.committed_outputs.push(dst.to_path_buf());
        Ok(size)
    }
}

impl Default for JobCancellation {
    fn default() -> Self {
        Self::new()
    }
}

/// Decode an image file. Truncated / corrupt inputs become plain-English errors.
pub fn decode(path: &Path) -> Result<DynamicImage, EngineError> {
    let name = display_name(path);
    let bytes = fs::read(path).map_err(|e| {
        log_technical_error("image::decode/read", &e.to_string());
        EngineError::new(
            format!("Couldn't read {name}"),
            "The image could not be opened. Nothing was made.",
            e.to_string(),
        )
    })?;

    match image::load_from_memory(&bytes) {
        Ok(img) => Ok(img),
        Err(e) => {
            let detail = e.to_string();
            log_technical_error("image::decode", &detail);
            Err(EngineError::new(
                format!("Couldn't read {name}"),
                "The image stops partway through, so it may be damaged or incomplete. Nothing was made.",
                detail,
            ))
        }
    }
}

/// Convert `src` to JPG / WebP / PNG at `out_path` via an atomic `.part` write.
pub fn convert(
    src: &Path,
    format: ImageOutputFormat,
    out_path: &Path,
    cancel: &JobCancellation,
) -> Result<u64, EngineError> {
    check_cancel(src, cancel)?;
    let img = decode(src)?;
    check_cancel(src, cancel)?;
    write_image_atomic(src, &img, format, out_path, jpeg_quality_default(), cancel)
}

/// Fit under `target_bytes` as JPEG. Always writes a new JPEG (even if source is already smaller).
pub fn fit_under<F>(
    src: &Path,
    target_bytes: u64,
    out_jpeg_path: &Path,
    cancel: &JobCancellation,
    mut on_progress: F,
) -> Result<u64, EngineError>
where
    F: FnMut(Option<u8>),
{
    let name = display_name(src);
    let target_label = format_size_label(target_bytes);
    check_cancel(src, cancel)?;
    on_progress(Some(1));

    let img = decode(src)?;
    check_cancel(src, cancel)?;

    let mut working = flatten_to_rgb8(&img);
    let part = part_path_for(out_jpeg_path);
    let _ = fs::remove_file(&part);

    let mut scale_round: u32 = 0;
    loop {
        check_cancel(src, cancel)?;
        cleanup_part(&part);

        // Binary search highest quality in 20..=92 whose encoded size <= target.
        let mut lo: u8 = 20;
        let mut hi: u8 = 92;
        let mut best: Option<(u8, Vec<u8>)> = None;
        let mut iter = 0u32;

        while lo <= hi {
            check_cancel(src, cancel)?;
            let mid = lo + (hi - lo) / 2;
            let encoded = encode_jpeg_bytes(&working, mid).map_err(|e| {
                cleanup_part(&part);
                fit_fail(&name, &target_label, e)
            })?;
            iter += 1;
            let pct = progress_pct(scale_round, iter);
            on_progress(Some(pct));

            if (encoded.len() as u64) <= target_bytes {
                best = Some((mid, encoded));
                lo = mid.saturating_add(1);
            } else {
                if mid == 20 {
                    // quality 20 still too big — leave best unset for this scale
                    break;
                }
                hi = mid.saturating_sub(1);
            }
        }

        if let Some((_q, bytes)) = best {
            check_cancel(src, cancel)?;
            let size = write_bytes_atomic(src, &part, out_jpeg_path, &bytes, cancel)?;
            on_progress(Some(100));
            return Ok(size);
        }

        // quality 20 still > target (or search found nothing): downscale and retry
        let (w, h) = working.dimensions();
        let longest = w.max(h) as f32;
        let new_long = (longest * 0.85).round().max(16.0);
        if new_long >= longest {
            cleanup_part(&part);
            return Err(fit_fail(
                &name,
                &target_label,
                "image already at minimum dimensions".into(),
            ));
        }
        let scale = new_long / longest;
        let nw = ((w as f32) * scale).round().max(16.0) as u32;
        let nh = ((h as f32) * scale).round().max(16.0) as u32;
        if nw < 16 || nh < 16 || (nw == w && nh == h) {
            cleanup_part(&part);
            return Err(fit_fail(
                &name,
                &target_label,
                format!("cannot downscale further from {w}x{h}"),
            ));
        }

        // Verify quality 20 at current size is still over before downscaling further.
        let q20 = encode_jpeg_bytes(&working, 20).map_err(|e| {
            cleanup_part(&part);
            fit_fail(&name, &target_label, e)
        })?;
        if (q20.len() as u64) <= target_bytes {
            // Should have been caught as best; write it.
            let size = write_bytes_atomic(src, &part, out_jpeg_path, &q20, cancel)?;
            on_progress(Some(100));
            return Ok(size);
        }

        working = image::imageops::resize(&working, nw, nh, FilterType::Lanczos3);
        scale_round += 1;
        if scale_round > 64 {
            cleanup_part(&part);
            return Err(fit_fail(
                &name,
                &target_label,
                "exceeded downscale rounds".into(),
            ));
        }
        on_progress(Some(progress_pct(scale_round, 0)));
    }
}

/// Re-encode keeping jpg/jpeg/webp/png (else jpg). Must be strictly smaller than the source.
pub fn compress(src: &Path, out_path: &Path, cancel: &JobCancellation) -> Result<u64, EngineError> {
    let name = display_name(src);
    check_cancel(src, cancel)?;
    let src_size = fs::metadata(src).map(|m| m.len()).map_err(|e| {
        log_technical_error("image::compress/meta", &e.to_string());
        EngineError::new(
            format!("Couldn't read {name}"),
            "The image could not be opened. Nothing was made.",
            e.to_string(),
        )
    })?;

    let img = decode(src)?;
    check_cancel(src, cancel)?;

    let format = compress_format(src);
    let part = part_path_for(out_path);
    let _ = fs::remove_file(&part);

    let bytes = encode_image_bytes(&img, format, 75).map_err(|e| {
        cleanup_part(&part);
        log_technical_error("image::compress/encode", &e);
        EngineError::new(
            format!("Couldn't make {name} smaller."),
            "Something went wrong while shrinking the file. Nothing was made.",
            e,
        )
    })?;

    if (bytes.len() as u64) >= src_size {
        cleanup_part(&part);
        return Err(EngineError::new(
            format!("Couldn't make {name} smaller."),
            "The file is already as small as this setting can make it. Nothing was made.",
            format!(
                "compressed {} bytes >= original {} bytes",
                bytes.len(),
                src_size
            ),
        ));
    }

    write_bytes_atomic(src, &part, out_path, &bytes, cancel)
}

/// Single-page PDF at full pixel size (1px = 1pt, 72 DPI), written atomically.
pub fn to_pdf(
    src: &Path,
    out_pdf_path: &Path,
    cancel: &JobCancellation,
) -> Result<u64, EngineError> {
    check_cancel(src, cancel)?;
    let img = decode(src)?;
    check_cancel(src, cancel)?;
    let rgb = flatten_to_rgb8(&img);
    let (w, h) = rgb.dimensions();

    let jpeg = encode_jpeg_bytes(&rgb, 92).map_err(|e| {
        log_technical_error("image::to_pdf/jpeg", &e);
        EngineError::new(
            format!("Couldn't make a PDF from {}", display_name(src)),
            "Something went wrong while building the PDF. Nothing was made.",
            e,
        )
    })?;

    check_cancel(src, cancel)?;
    let pdf = build_single_image_pdf(w, h, &jpeg);
    let part = part_path_for(out_pdf_path);
    write_bytes_atomic(src, &part, out_pdf_path, &pdf, cancel)
}

/// Dispatch image wheel / More actions that this engine owns.
pub fn run_image_action<F>(
    action: ActionId,
    src: &Path,
    dst: &Path,
    cancel: &JobCancellation,
    mut on_progress: F,
) -> Result<u64, EngineError>
where
    F: FnMut(Option<u8>),
{
    match action {
        ActionId::ImageJpg => {
            on_progress(Some(5));
            let n = convert(src, ImageOutputFormat::Jpg, dst, cancel)?;
            on_progress(Some(100));
            Ok(n)
        }
        ActionId::ImageWebp => {
            on_progress(Some(5));
            let n = convert(src, ImageOutputFormat::Webp, dst, cancel)?;
            on_progress(Some(100));
            Ok(n)
        }
        ActionId::ImagePdf => {
            on_progress(Some(5));
            let n = to_pdf(src, dst, cancel)?;
            on_progress(Some(100));
            Ok(n)
        }
        ActionId::ImageCompress => {
            on_progress(Some(5));
            let n = compress(src, dst, cancel)?;
            on_progress(Some(100));
            Ok(n)
        }
        ActionId::ImageFit1Mb => fit_under(src, 1_048_576, dst, cancel, on_progress),
        ActionId::ImageFit100Kb => fit_under(src, 102_400, dst, cancel, on_progress),
        ActionId::ImageFit50Kb => fit_under(src, 51_200, dst, cancel, on_progress),
        other => Err(EngineError::new(
            "Couldn't run that action.",
            "This image action is not available. Nothing was made.",
            format!("unsupported ActionId: {other:?}"),
        )),
    }
}

// --- helpers ----------------------------------------------------------------

fn jpeg_quality_default() -> u8 {
    90
}

fn check_cancel(src: &Path, cancel: &JobCancellation) -> Result<(), EngineError> {
    if cancel.is_cancelled() {
        Err(cancelled_error(src))
    } else {
        Ok(())
    }
}

fn part_path_for(dst: &Path) -> PathBuf {
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let mut name = dst
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("out"));
    name.push(".part");
    parent.join(name)
}

fn cleanup_part(part: &Path) {
    let _ = fs::remove_file(part);
}

fn flatten_to_rgb8(img: &DynamicImage) -> RgbImage {
    // Flatten alpha onto white.
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px.0[3] as f32 / 255.0;
        let r = (px.0[0] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let g = (px.0[1] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let b = (px.0[2] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        rgb.put_pixel(x, y, image::Rgb([r, g, b]));
    }
    rgb
}

fn compress_format(src: &Path) -> ImageOutputFormat {
    match src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => ImageOutputFormat::Jpg,
        Some("webp") => ImageOutputFormat::Webp,
        Some("png") => ImageOutputFormat::Png,
        _ => ImageOutputFormat::Jpg,
    }
}

fn write_image_atomic(
    src: &Path,
    img: &DynamicImage,
    format: ImageOutputFormat,
    out_path: &Path,
    jpeg_quality: u8,
    cancel: &JobCancellation,
) -> Result<u64, EngineError> {
    let part = part_path_for(out_path);
    let _ = fs::remove_file(&part);
    let bytes = encode_image_bytes(img, format, jpeg_quality).map_err(|e| {
        cleanup_part(&part);
        log_technical_error("image::encode", &e);
        EngineError::new(
            format!("Couldn't write {}", display_name(out_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            e,
        )
    })?;
    write_bytes_atomic(src, &part, out_path, &bytes, cancel)
}

fn write_bytes_atomic(
    src: &Path,
    part: &Path,
    dst: &Path,
    bytes: &[u8],
    cancel: &JobCancellation,
) -> Result<u64, EngineError> {
    write_bytes_atomic_with_hook(src, part, dst, bytes, cancel, || {})
}

fn write_bytes_atomic_with_hook(
    src: &Path,
    part: &Path,
    dst: &Path,
    bytes: &[u8],
    cancel: &JobCancellation,
    before_commit: impl FnOnce(),
) -> Result<u64, EngineError> {
    if let Err(e) = check_cancel(src, cancel) {
        cleanup_part(part);
        return Err(e);
    }

    let write_result = (|| -> Result<(), String> {
        if let Some(parent) = part.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = File::create(part).map_err(|e| e.to_string())?;
        let mut writer = BufWriter::new(file);
        writer.write_all(bytes).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        writer.get_ref().sync_all().map_err(|e| e.to_string())?;
        Ok(())
    })();

    if let Err(e) = write_result {
        cleanup_part(part);
        log_technical_error("image::atomic_write", &e);
        return Err(EngineError::new(
            format!("Couldn't write {}", display_name(dst)),
            "Something went wrong while saving the new file. Nothing was made.",
            e,
        ));
    }

    if let Err(e) = check_cancel(src, cancel) {
        cleanup_part(part);
        return Err(e);
    }

    // This hook keeps the finalization boundary deterministic in the race test.
    // Production passes a no-op; cancellation and rename are synchronized by
    // JobCancellation::commit_part_file below.
    before_commit();

    cancel.commit_part_file(part, dst).map_err(|e| {
        cleanup_part(part);
        if cancel.is_cancelled() {
            return cancelled_error(src);
        }
        log_technical_error("image::rename", &e);
        EngineError::new(
            format!("Couldn't write {}", display_name(dst)),
            "Something went wrong while saving the new file. Nothing was made.",
            e,
        )
    })
}

/// Move the completed part file into place without replacing an existing
/// destination. This also makes cancellation cleanup safe when another process
/// creates the planned output name while the image is being encoded.
#[cfg(windows)]
fn move_part_no_replace(part: &Path, dst: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::MoveFileW;
    use windows::core::PCWSTR;

    let part_wide: Vec<u16> = part.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst_wide: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe { MoveFileW(PCWSTR(part_wide.as_ptr()), PCWSTR(dst_wide.as_ptr())) }
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn move_part_no_replace(part: &Path, dst: &Path) -> Result<(), String> {
    // Hard-link creation is atomic and fails if `dst` already exists. The
    // product targets Windows; this branch preserves equivalent test behavior
    // on filesystems that support hard links.
    fs::hard_link(part, dst).map_err(|e| e.to_string())?;
    fs::remove_file(part).map_err(|e| e.to_string())
}

fn encode_image_bytes(
    img: &DynamicImage,
    format: ImageOutputFormat,
    jpeg_quality: u8,
) -> Result<Vec<u8>, String> {
    match format {
        ImageOutputFormat::Jpg => {
            let rgb = flatten_to_rgb8(img);
            encode_jpeg_bytes(&rgb, jpeg_quality)
        }
        ImageOutputFormat::Png => {
            let mut buf = Vec::new();
            {
                let encoder = image::codecs::png::PngEncoder::new_with_quality(
                    &mut buf,
                    image::codecs::png::CompressionType::Best,
                    image::codecs::png::FilterType::Adaptive,
                );
                let rgba = img.to_rgba8();
                encoder
                    .write_image(
                        rgba.as_raw(),
                        rgba.width(),
                        rgba.height(),
                        image::ExtendedColorType::Rgba8,
                    )
                    .map_err(|e| e.to_string())?;
            }
            Ok(buf)
        }
        ImageOutputFormat::Webp => {
            let mut buf = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut buf), ImageFormat::WebP)
                .map_err(|e| e.to_string())?;
            Ok(buf)
        }
    }
}

fn encode_jpeg_bytes(rgb: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

fn fit_fail(name: &str, target_label: &str, technical: String) -> EngineError {
    log_technical_error("image::fit_under", &technical);
    EngineError::new(
        format!("Couldn't fit {name} under {target_label}"),
        "The file could not be made small enough. Nothing was made.",
        technical,
    )
}

fn format_size_label(bytes: u64) -> String {
    match bytes {
        1_048_576 => "1 MB".into(),
        102_400 => "100 KB".into(),
        51_200 => "50 KB".into(),
        n if n >= 1_048_576 && n.is_multiple_of(1_048_576) => {
            format!("{} MB", n / 1_048_576)
        }
        n if n >= 1024 && n.is_multiple_of(1024) => format!("{} KB", n / 1024),
        n => format!("{n} bytes"),
    }
}

fn progress_pct(scale_round: u32, iter: u32) -> u8 {
    let base = (scale_round.saturating_mul(12)).min(80);
    let bump = iter.min(10).saturating_mul(2);
    (base + bump).min(99) as u8
}

/// Minimal one-page PDF embedding a JPEG image stream (DCTDecode).
fn build_single_image_pdf(width: u32, height: u32, jpeg: &[u8]) -> Vec<u8> {
    let w = width;
    let h = height;
    let content = format!("q\n{w} 0 0 {h} 0 0 cm\n/Im0 Do\nQ\n");
    let content_bytes = content.as_bytes();

    let mut objs: Vec<Vec<u8>> = Vec::new();

    // 1: Catalog
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    // 2: Pages
    objs.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
    // 3: Page
    objs.push(
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] \
             /Contents 4 0 R /Resources << /XObject << /Im0 5 0 R >> >> >>"
        )
        .into_bytes(),
    );
    // 4: Contents
    objs.push(
        format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content_bytes.len(),
            content.trim_end()
        )
        .into_bytes(),
    );
    // 5: Image XObject
    let mut img_obj = format!(
        "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
         /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode \
         /Length {} >>\nstream\n",
        jpeg.len()
    )
    .into_bytes();
    img_obj.extend_from_slice(jpeg);
    img_obj.extend_from_slice(b"\nendstream");
    objs.push(img_obj);

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = Vec::with_capacity(objs.len() + 1);
    offsets.push(0); // object 0

    for (i, obj) in objs.iter().enumerate() {
        offsets.push(out.len());
        let n = i + 1;
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_pos = out.len();
    let count = objs.len() + 1;
    out.extend_from_slice(format!("xref\n0 {count}\n").as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n")
            .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-image-{}-{tag}-{}",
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

    fn write_noisy_png(path: &Path, w: u32, h: u32) {
        let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(w, h);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let r = ((x * 37 + y * 17) % 255) as u8;
            let g = ((x * 13 + y * 53) % 255) as u8;
            let b = ((x * 7 + y * 29) % 255) as u8;
            // Opaque noisy gradient — compresses poorly as PNG.
            *px = Rgba([r, g, b, 255]);
        }
        img.save(path).unwrap();
    }

    #[test]
    fn fit_under_100kb_leaves_original_untouched() {
        let dir = temp_dir("fit");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 1200, 900);
        let before = fs::read(&src).unwrap();
        assert!(
            before.len() > 150_000,
            "fixture PNG should be > 150 KB, got {}",
            before.len()
        );

        let dst = dir.join("photo-100kb.jpg");
        let cancel = JobCancellation::new();
        let size = fit_under(&src, 102_400, &dst, &cancel, |_| {}).unwrap();

        assert!(size <= 102_400, "output {size} exceeds 100 KB");
        assert!(dst.exists());
        let jpeg = fs::read(&dst).unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]), "missing JPEG SOI");
        assert_eq!(
            fs::read(&src).unwrap(),
            before,
            "original must be unchanged"
        );
        assert!(!part_path_for(&dst).exists(), ".part must be gone");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn truncated_png_returns_plain_english_and_cleans_part() {
        let dir = temp_dir("trunc");
        let src = dir.join("broken.png");
        // Valid PNG signature + IHDR start, then truncated.
        let mut bytes = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // signature
            0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D', b'R',
        ];
        bytes.extend_from_slice(&[0u8; 8]); // truncated IHDR payload
        fs::write(&src, &bytes).unwrap();
        let before = fs::read(&src).unwrap();

        let dst = dir.join("broken.jpg");
        let cancel = JobCancellation::new();
        let err = convert(&src, ImageOutputFormat::Jpg, &dst, &cancel).unwrap_err();

        assert!(err.title.contains("Couldn't read"), "title={}", err.title);
        assert!(
            err.body.contains("damaged") || err.body.contains("incomplete"),
            "body={}",
            err.body
        );
        assert!(err.body.contains("Nothing was made."));
        assert!(!dst.exists());
        assert!(!part_path_for(&dst).exists());
        assert_eq!(fs::read(&src).unwrap(), before);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compress_refuses_when_not_smaller_and_cleans_part() {
        let dir = temp_dir("compress");
        let src = dir.join("tiny.jpg");
        // Tiny solid JPEG — re-encoding at q=75 will not shrink it.
        let rgb = RgbImage::from_pixel(8, 8, image::Rgb([200, 100, 50]));
        let bytes = encode_jpeg_bytes(&rgb, 50).unwrap();
        fs::write(&src, &bytes).unwrap();
        let before = fs::read(&src).unwrap();

        let dst = dir.join("tiny-compress.jpg");
        let cancel = JobCancellation::new();
        let err = compress(&src, &dst, &cancel).unwrap_err();

        assert!(
            err.title.contains("Couldn't make") && err.title.contains("smaller"),
            "title={}",
            err.title
        );
        assert!(err.body.contains("already as small"));
        assert!(!dst.exists());
        assert!(!part_path_for(&dst).exists());
        assert_eq!(fs::read(&src).unwrap(), before);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn to_pdf_writes_percent_pdf_via_part() {
        let dir = temp_dir("pdf");
        let src = dir.join("shot.png");
        write_noisy_png(&src, 64, 48);
        let before = fs::read(&src).unwrap();

        let dst = dir.join("shot.pdf");
        let cancel = JobCancellation::new();
        let size = to_pdf(&src, &dst, &cancel).unwrap();
        assert!(size > 0);
        let pdf = fs::read(&dst).unwrap();
        assert!(pdf.starts_with(b"%PDF-"), "missing PDF header");
        assert!(!part_path_for(&dst).exists());
        assert_eq!(fs::read(&src).unwrap(), before);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_during_fit_cleans_part() {
        let dir = temp_dir("cancel");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 800, 600);
        let before = fs::read(&src).unwrap();
        let dst = dir.join("photo-100kb.jpg");
        let cancel = JobCancellation::new();
        assert!(cancel.cancel());
        let err = fit_under(&src, 102_400, &dst, &cancel, |_| {}).unwrap_err();
        assert!(
            err.title.contains("Stopped")
                || err.body.contains("cancelled")
                || err.body.contains("Nothing")
        );
        assert!(!dst.exists());
        assert!(!part_path_for(&dst).exists());
        assert_eq!(fs::read(&src).unwrap(), before);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_between_final_check_and_commit_leaves_no_output_or_part() {
        let dir = temp_dir("cancel-finalize");
        let src = dir.join("photo.png");
        let original = b"original source bytes";
        fs::write(&src, original).unwrap();
        let dst = dir.join("photo-out.jpg");
        let part = part_path_for(&dst);
        let cancel = JobCancellation::new();

        let err =
            write_bytes_atomic_with_hook(&src, &part, &dst, b"new output bytes", &cancel, || {
                // This runs after the last fast cancellation check and just
                // before the synchronized final rename.
                assert!(cancel.cancel(), "cancellation should win before commit");
            })
            .unwrap_err();

        assert!(err.title.contains("Stopped"), "title={}", err.title);
        assert!(!dst.exists(), "cancelled output must not be committed");
        assert!(!part.exists(), ".part must be cleaned after cancellation");
        assert_eq!(
            fs::read(&src).unwrap(),
            original,
            "source must be unchanged"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_cleanup_never_removes_a_preexisting_destination() {
        let dir = temp_dir("cancel-existing");
        let src = dir.join("photo.png");
        fs::write(&src, b"original source bytes").unwrap();
        let dst = dir.join("photo-out.jpg");
        let preexisting = b"user-owned destination";
        fs::write(&dst, preexisting).unwrap();
        let part = part_path_for(&dst);
        let cancel = JobCancellation::new();

        let err = write_bytes_atomic(&src, &part, &dst, b"new output bytes", &cancel).unwrap_err();
        assert!(err.title.contains("Couldn't write"), "title={}", err.title);
        assert!(!part.exists(), ".part must be cleaned after rename failure");
        assert_eq!(fs::read(&dst).unwrap(), preexisting);

        assert!(cancel.cancel());
        assert_eq!(
            fs::read(&dst).unwrap(),
            preexisting,
            "cancel must not remove a destination this job never committed"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
