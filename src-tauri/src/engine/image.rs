//! In-process image convert / compress / fit-under / PDF. SPEC.md §9.3.

pub use super::commit::JobCancellation;
use super::commit::fresh_part_path;
#[cfg(test)]
use super::commit::part_path_for;
use super::{EngineError, cancelled_error, display_name, log_technical_error};
use crate::catalog::ActionId;
use image::imageops::FilterType;
use image::{DynamicImage, ImageEncoder, ImageFormat, RgbImage};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageOutputFormat {
    Jpg,
    Webp,
    Png,
    Tiff,
    Gif,
    Bmp,
    Ico,
}

/// Whether this PC can actually encode a HEIC image through its installed
/// WIC HEIF and HEVC codecs. The probe writes only a small file under TEMP.
pub fn heic_encoder_available() -> bool {
    #[cfg(windows)]
    {
        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        *AVAILABLE.get_or_init(probe_heic_encoder)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn probe_heic_encoder() -> bool {
    let dir = std::env::temp_dir().join("Chalk");
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let path = dir.join(format!("heic-probe-{}-{stamp}.heic", std::process::id()));
    let sample = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        32,
        32,
        image::Rgba([120, 160, 200, 255]),
    ));
    let available = encode_heic_to_path(&sample, &path).is_ok()
        && fs::metadata(&path)
            .map(|metadata| metadata.len() > 0)
            .unwrap_or(false);
    let _ = fs::remove_file(path);
    available
}

#[cfg(windows)]
fn encode_heic_to_path(img: &DynamicImage, path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatHeif, GUID_WICPixelFormat32bppRGBA,
        IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
        WICBitmapPaletteTypeCustom,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::core::PCWSTR;

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(|error| error.to_string())?;

    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    let stride = width
        .checked_mul(4)
        .ok_or_else(|| "Image is too wide to encode as HEIC.".to_string())?;
    let source = unsafe {
        factory.CreateBitmapFromMemory(
            width,
            height,
            &GUID_WICPixelFormat32bppRGBA,
            stride,
            rgba.as_raw(),
        )
    }
    .map_err(|error| error.to_string())?;

    let stream = unsafe { factory.CreateStream() }.map_err(|error| error.to_string())?;
    let path_wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe { stream.InitializeFromFilename(PCWSTR(path_wide.as_ptr()), GENERIC_WRITE.0) }
        .map_err(|error| error.to_string())?;

    let encoder = unsafe { factory.CreateEncoder(&GUID_ContainerFormatHeif, std::ptr::null()) }
        .map_err(|error| error.to_string())?;
    unsafe { encoder.Initialize(&stream, WICBitmapEncoderNoCache) }
        .map_err(|error| error.to_string())?;

    let mut frame = None;
    let mut options = None;
    unsafe { encoder.CreateNewFrame(&mut frame, &mut options) }
        .map_err(|error| error.to_string())?;
    let frame =
        frame.ok_or_else(|| "The HEIF encoder did not create an image frame.".to_string())?;
    unsafe { frame.Initialize(options.as_ref()) }.map_err(|error| error.to_string())?;
    unsafe { frame.SetSize(width, height) }.map_err(|error| error.to_string())?;

    let mut pixel_format = GUID_WICPixelFormat32bppRGBA;
    unsafe { frame.SetPixelFormat(&mut pixel_format) }.map_err(|error| error.to_string())?;
    let converter =
        unsafe { factory.CreateFormatConverter() }.map_err(|error| error.to_string())?;
    unsafe {
        converter.Initialize(
            &source,
            &pixel_format,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    }
    .map_err(|error| error.to_string())?;
    unsafe { frame.WriteSource(&converter, std::ptr::null()) }
        .map_err(|error| error.to_string())?;
    unsafe { frame.Commit() }.map_err(|error| error.to_string())?;
    unsafe { encoder.Commit() }.map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(not(windows))]
fn encode_heic_to_path(_img: &DynamicImage, _path: &Path) -> Result<(), String> {
    Err("HEIC encoding is only available on Windows.".to_string())
}

fn to_heic(src: &Path, out_path: &Path, cancel: &JobCancellation) -> Result<u64, EngineError> {
    check_cancel(src, cancel)?;
    let img = decode(src)?;
    check_cancel(src, cancel)?;

    let part = fresh_part_path(out_path);
    if let Some(parent) = part.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            EngineError::new(
                format!("Couldn't write {}", display_name(out_path)),
                "Something went wrong while saving the new file. Nothing was made.",
                error.to_string(),
            )
        })?;
    }
    if let Err(error) = encode_heic_to_path(&img, &part) {
        cleanup_part(&part);
        log_technical_error("image::heic", &error);
        return Err(EngineError::new(
            format!("Couldn't make a HEIC from {}", display_name(src)),
            "The HEIF and HEVC image codecs aren't ready on this PC. Nothing was made.",
            error,
        ));
    }
    if let Err(error) = check_cancel(src, cancel) {
        cleanup_part(&part);
        return Err(error);
    }

    let file = fs::OpenOptions::new()
        .write(true)
        .open(&part)
        .map_err(|error| {
            cleanup_part(&part);
            EngineError::new(
                format!("Couldn't write {}", display_name(out_path)),
                "Something went wrong while saving the new file. Nothing was made.",
                error.to_string(),
            )
        })?;
    let size = match file.metadata() {
        Ok(metadata) => metadata.len(),
        Err(error) => {
            drop(file);
            cleanup_part(&part);
            return Err(EngineError::new(
                format!("Couldn't write {}", display_name(out_path)),
                "Something went wrong while saving the new file. Nothing was made.",
                error.to_string(),
            ));
        }
    };
    if let Err(error) = file.sync_all() {
        drop(file);
        cleanup_part(&part);
        return Err(EngineError::new(
            format!("Couldn't write {}", display_name(out_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            error.to_string(),
        ));
    }
    drop(file);
    if size == 0 {
        cleanup_part(&part);
        return Err(EngineError::new(
            format!("Couldn't write {}", display_name(out_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            "WIC produced an empty HEIC file",
        ));
    }
    cancel.commit_part_file(&part, out_path).map_err(|error| {
        cleanup_part(&part);
        if cancel.is_cancelled() {
            return cancelled_error(src);
        }
        EngineError::new(
            format!("Couldn't write {}", display_name(out_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            error,
        )
    })?;
    Ok(size)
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
            if let Some(img) = decode_with_ffmpeg(path) {
                log_technical_error("image::decode/fallback", &detail);
                return Ok(img);
            }
            log_technical_error("image::decode", &detail);
            Err(EngineError::new(
                format!("Couldn't read {name}"),
                "The image stops partway through, so it may be damaged or incomplete. Nothing was made.",
                detail,
            ))
        }
    }
}

/// HEIC / HEIF / AVIF, which the image crate can't read here: let
/// the FFmpeg sidecar decode the first frame to PNG (SPEC.md §9.3).
fn decode_with_ffmpeg(path: &Path) -> Option<DynamicImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())?;
    if !matches!(ext.as_str(), "heic" | "heif" | "avif") {
        // Damaged PNG/JPEG must stay an error, not a half picture.
        return None;
    }
    let ffmpeg = super::ffmpeg::ffmpeg_path().ok()?;
    let mut cmd = std::process::Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    }
    let out = cmd
        .arg("-nostdin")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    image::load_from_memory(&out.stdout).ok()
}

/// Exact width × height, Lanczos (SPEC.md §6.1 "Resize to exact size…").
pub fn resize_exact(
    src: &Path,
    w: u32,
    h: u32,
    out_path: &Path,
    cancel: &JobCancellation,
) -> Result<u64, EngineError> {
    if w == 0 || h == 0 || w > 20_000 || h > 20_000 {
        return Err(EngineError::new(
            "Check the width and height.",
            "Use whole numbers between 1 and 20000. Nothing was made.",
            format!("bad size {w}x{h}"),
        ));
    }
    check_cancel(src, cancel)?;
    let img = decode(src)?;
    check_cancel(src, cancel)?;
    let resized = img.resize_exact(w, h, FilterType::Lanczos3);
    let format = match out_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => ImageOutputFormat::Jpg,
        _ => ImageOutputFormat::Png,
    };
    write_image_atomic(
        src,
        &resized,
        format,
        out_path,
        jpeg_quality_default(),
        cancel,
    )
}

/// AVIF through the sidecar (libaom AV1 still picture).
pub fn to_avif(src: &Path, out_path: &Path, cancel: &JobCancellation) -> Result<u64, EngineError> {
    use std::ffi::OsString;
    check_cancel(src, cancel)?;
    // Make sure the image is readable first so errors read like images.
    let img = decode(src)?;
    let part = fresh_part_path(out_path);
    // Feed a PNG so any source format (HEIC, ICO…) works the same way.
    let png = encode_image_bytes(&img, ImageOutputFormat::Png, 90).map_err(|e| {
        EngineError::new(
            format!("Couldn't write {}", display_name(out_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            e,
        )
    })?;
    let tmp_dir = std::env::temp_dir().join("Chalk");
    let _ = fs::create_dir_all(&tmp_dir);
    let tmp_png = super::commit::fresh_part_path(
        &tmp_dir.join(format!("avif-src-{}.png", std::process::id())),
    );
    fs::write(&tmp_png, &png).map_err(|e| {
        EngineError::new(
            format!("Couldn't write {}", display_name(out_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            e.to_string(),
        )
    })?;
    let args: Vec<OsString> = vec![
        "-f".into(),
        "png_pipe".into(),
        "-i".into(),
        tmp_png.clone().into_os_string(),
        "-frames:v".into(),
        "1".into(),
        "-c:v".into(),
        "libaom-av1".into(),
        "-still-picture".into(),
        "1".into(),
        "-crf".into(),
        "28".into(),
        "-cpu-used".into(),
        "6".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-f".into(),
        "avif".into(),
        part.clone().into_os_string(),
    ];
    let result =
        super::ffmpeg::run_ffmpeg(&args, src, &part, out_path, None, cancel, |_| {}, |_| {});
    let _ = fs::remove_file(&tmp_png);
    result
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
    let part = fresh_part_path(out_jpeg_path);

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
    let part = fresh_part_path(out_path);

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
    let part = fresh_part_path(out_pdf_path);
    write_bytes_atomic(src, &part, out_pdf_path, &pdf, cancel)
}

/// Dispatch image wheel / More actions that this engine owns.
pub fn run_image_action<F>(
    action: ActionId,
    src: &Path,
    dst: &Path,
    cancel: &JobCancellation,
    on_progress: F,
) -> Result<u64, EngineError>
where
    F: FnMut(Option<u8>),
{
    run_image_action_with(
        action,
        src,
        dst,
        &super::JobParams::default(),
        cancel,
        on_progress,
    )
}

/// Same as [`run_image_action`], with answers from the question card.
pub fn run_image_action_with<F>(
    action: ActionId,
    src: &Path,
    dst: &Path,
    params: &super::JobParams,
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
        ActionId::ImageFit200Kb => fit_under(src, 204_800, dst, cancel, on_progress),
        ActionId::ImageFit500Kb => fit_under(src, 512_000, dst, cancel, on_progress),
        ActionId::ImageFit2Mb => fit_under(src, 2_097_152, dst, cancel, on_progress),
        ActionId::ImageFitCustom => match params.target_bytes {
            Some(t) if t >= 1024 => fit_under(src, t, dst, cancel, on_progress),
            _ => Err(EngineError::new(
                "Check the size.",
                "Type a size of at least 1 KB. Nothing was made.",
                "missing or tiny custom size",
            )),
        },
        ActionId::ImageResize => {
            on_progress(Some(5));
            let n = resize_exact(
                src,
                params.width.unwrap_or(0),
                params.height.unwrap_or(0),
                dst,
                cancel,
            )?;
            on_progress(Some(100));
            Ok(n)
        }
        ActionId::ImageAvif => {
            on_progress(None);
            to_avif(src, dst, cancel)
        }
        ActionId::ImageHeic => {
            on_progress(None);
            to_heic(src, dst, cancel)
        }
        ActionId::ImageTiff | ActionId::ImageGif | ActionId::ImageBmp | ActionId::ImageIco => {
            on_progress(Some(5));
            let format = match action {
                ActionId::ImageTiff => ImageOutputFormat::Tiff,
                ActionId::ImageGif => ImageOutputFormat::Gif,
                ActionId::ImageBmp => ImageOutputFormat::Bmp,
                _ => ImageOutputFormat::Ico,
            };
            let n = convert(src, format, dst, cancel)?;
            on_progress(Some(100));
            Ok(n)
        }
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
    let part = fresh_part_path(out_path);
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
        ImageOutputFormat::Webp => write_with(img, ImageFormat::WebP),
        ImageOutputFormat::Tiff => {
            write_with(&DynamicImage::ImageRgba8(img.to_rgba8()), ImageFormat::Tiff)
        }
        ImageOutputFormat::Gif => {
            write_with(&DynamicImage::ImageRgba8(img.to_rgba8()), ImageFormat::Gif)
        }
        ImageOutputFormat::Bmp => write_with(
            &DynamicImage::ImageRgb8(flatten_to_rgb8(img)),
            ImageFormat::Bmp,
        ),
        ImageOutputFormat::Ico => {
            // ICO holds at most 256×256.
            let icon = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, FilterType::Lanczos3)
            } else {
                img.clone()
            };
            write_with(&DynamicImage::ImageRgba8(icon.to_rgba8()), ImageFormat::Ico)
        }
    }
}

fn write_with(img: &DynamicImage, format: ImageFormat) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), format)
        .map_err(|e| e.to_string())?;
    Ok(buf)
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
    fn heic_uses_the_installed_wic_encoder_without_touching_the_source() {
        let dir = temp_dir("heic");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 32, 32);
        let before = fs::read(&src).unwrap();
        let available = heic_encoder_available();
        println!("WIC HEIF/HEVC encoder available: {available}");

        if available {
            let dst = dir.join("photo.heic");
            let size = run_image_action(
                ActionId::ImageHeic,
                &src,
                &dst,
                &JobCancellation::new(),
                |_| {},
            )
            .unwrap();
            let bytes = fs::read(&dst).unwrap();
            assert!(size > 0);
            assert!(bytes.len() > 12);
            assert_eq!(&bytes[4..8], b"ftyp", "HEIC uses the ISO media container");
            assert!(!part_path_for(&dst).exists(), "HEIC .part must be gone");
        }

        assert_eq!(
            fs::read(&src).unwrap(),
            before,
            "original must be unchanged"
        );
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
        assert!(cancel.cancel().won());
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
                assert!(
                    cancel.cancel().won(),
                    "cancellation should win before commit"
                );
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

        assert!(cancel.cancel().won());
        assert_eq!(
            fs::read(&dst).unwrap(),
            preexisting,
            "cancel must not remove a destination this job never committed"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn more_formats_resize_and_custom_fit_decode_and_leave_original() {
        let dir = temp_dir("more-formats");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 640, 480);
        let before = fs::read(&src).unwrap();
        let none = super::super::JobParams::default();
        for (action, name, magic) in [
            (ActionId::ImageTiff, "photo.tiff", &b"II*\0"[..]),
            (ActionId::ImageGif, "photo.gif", &b"GIF8"[..]),
            (ActionId::ImageBmp, "photo.bmp", &b"BM"[..]),
            (ActionId::ImageIco, "photo.ico", &[0u8, 0, 1, 0][..]),
            (ActionId::ImageAvif, "photo.avif", &b""[..]),
        ] {
            let dst = dir.join(name);
            let cancel = JobCancellation::new();
            let n = run_image_action_with(action, &src, &dst, &none, &cancel, |_| {})
                .unwrap_or_else(|e| panic!("{name}: {} / {}", e.title, e.technical));
            let bytes = fs::read(&dst).unwrap();
            assert_eq!(n, bytes.len() as u64, "{name} size");
            assert!(bytes.starts_with(magic), "{name} header");
            if action == ActionId::ImageAvif {
                assert_eq!(&bytes[4..8], b"ftyp", "avif box");
            } else {
                let img = image::load_from_memory(&bytes).unwrap();
                if action == ActionId::ImageIco {
                    assert!(img.width() <= 256 && img.height() <= 256, "icon capped");
                }
            }
            assert!(!part_path_for(&dst).exists(), "{name} .part gone");
        }

        let resize = super::super::JobParams {
            width: Some(200),
            height: Some(100),
            ..Default::default()
        };
        let dst = dir.join("photo-200x100.png");
        run_image_action_with(
            ActionId::ImageResize,
            &src,
            &dst,
            &resize,
            &JobCancellation::new(),
            |_| {},
        )
        .unwrap();
        let img = image::open(&dst).unwrap();
        assert_eq!((img.width(), img.height()), (200, 100));

        let fit = super::super::JobParams {
            target_bytes: Some(30 * 1024),
            ..Default::default()
        };
        let dst = dir.join("photo-30kb.jpg");
        let n = run_image_action_with(
            ActionId::ImageFitCustom,
            &src,
            &dst,
            &fit,
            &JobCancellation::new(),
            |_| {},
        )
        .unwrap();
        assert!(n <= 30 * 1024, "custom fit {n}");
        assert!(
            run_image_action_with(
                ActionId::ImageFitCustom,
                &src,
                &dir.join("x.jpg"),
                &none,
                &JobCancellation::new(),
                |_| {}
            )
            .is_err(),
            "custom fit needs a size"
        );

        assert_eq!(fs::read(&src).unwrap(), before, "original untouched");
        fs::remove_dir_all(&dir).unwrap();
    }
}
