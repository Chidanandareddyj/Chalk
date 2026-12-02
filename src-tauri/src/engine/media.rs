//! Video and audio through the FFmpeg sidecar. SPEC.md §6.2, §6.5, §9.2.
//!
//! H.264 uses Windows' own Media Foundation encoder (`h264_mf`) and falls back
//! to `libopenh264` (both LGPL-safe, see NOTICE). libx264 is never used.

use super::commit::{JobCancellation, commit_or_cleanup, fresh_part_path};
use super::ffmpeg::{JobHandle, ProbeInfo, ffmpeg_path, probe, run_ffmpeg, run_ffmpeg_to_part};
use super::{
    EngineError, JobParams, cancelled_error, display_name, log_technical_error, size_label,
};
use crate::catalog::ActionId;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const AUDIO_KBPS_VIDEO: u64 = 128;

/// The H.264 encoder this PC can run, tested once with a tiny clip.
pub fn h264_encoder() -> &'static str {
    static PICK: OnceLock<&'static str> = OnceLock::new();
    PICK.get_or_init(|| {
        for enc in ["h264_mf", "libopenh264"] {
            if encoder_works(enc) {
                return enc;
            }
        }
        "libopenh264"
    })
}

fn encoder_works(enc: &str) -> bool {
    let Ok(ffmpeg) = ffmpeg_path() else {
        return false;
    };
    let mut cmd = std::process::Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    }
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=128x128:r=10:d=0.5",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        enc,
        "-b:v",
        "200k",
        "-f",
        "null",
        "-",
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .status()
    .is_ok_and(|s| s.success())
}

fn os(v: &[&str]) -> Vec<OsString> {
    v.iter().map(OsString::from).collect()
}

/// Muxer name for an output extension (`.part` has no extension to guess from).
pub fn muxer_for(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "mp4",
        "mov" => "mov",
        "mkv" => "matroska",
        "webm" => "webm",
        "gif" => "gif",
        "m4a" => "ipod",
        "mp3" => "mp3",
        "wav" => "wav",
        "flac" => "flac",
        "aac" => "adts",
        "ogg" => "ogg",
        "opus" => "opus",
        "wma" => "asf",
        _ => "mp4",
    }
}

/// Audio encoder that keeps a file's format (even out, trim fallback).
pub fn audio_codec_for(ext: &str) -> &'static [&'static str] {
    match ext.to_ascii_lowercase().as_str() {
        "mp3" => &["-c:a", "libmp3lame", "-q:a", "2"],
        "wav" => &["-c:a", "pcm_s16le"],
        "flac" => &["-c:a", "flac"],
        "ogg" => &["-c:a", "libvorbis", "-q:a", "5"],
        "opus" => &["-c:a", "libopus", "-b:a", "128k"],
        "wma" => &["-c:a", "wmav2", "-b:a", "192k"],
        _ => &["-c:a", "aac", "-b:a", "192k"],
    }
}

/// Video bitrate for "looks the same" (`quality` true) or Compress.
pub fn video_bitrate_kbps(probe: &ProbeInfo, compress: bool) -> u64 {
    let w = u64::from(probe.width.unwrap_or(1280));
    let h = u64::from(probe.height.unwrap_or(720));
    // ~0.1 bits per pixel at 30 fps for a clean copy, ~half for Compress.
    let bpp_milli = if compress { 50 } else { 100 };
    let kbps = w * h * 30 * bpp_milli / 1000 / 1000;
    let kbps = kbps.clamp(300, 12_000);
    if compress {
        // Never above the source's own average bitrate.
        match probe.duration_ms.filter(|d| *d > 0) {
            Some(d) => {
                let source_kbps = probe.size_bytes * 8 / d;
                kbps.min((source_kbps * 6 / 10).max(150))
            }
            None => kbps,
        }
    } else {
        kbps
    }
}

fn h264_args(encoder: &str, kbps: u64) -> Vec<OsString> {
    let mut v = os(&["-c:v", encoder, "-pix_fmt", "yuv420p"]);
    v.extend(os(&["-b:v", &format!("{kbps}k")]));
    if encoder == "h264_mf" {
        v.extend(os(&["-rate_control", "u_vbr"]));
    }
    v
}

/// Arguments (without input/output) for a video-to-file action.
pub fn video_args(
    action: ActionId,
    probe: &ProbeInfo,
    encoder: &str,
    video_kbps: Option<u64>,
    audio_kbps: u64,
) -> Vec<OsString> {
    use ActionId::*;
    let mut v = Vec::new();
    match action {
        VideoMp4 | VideoMov | VideoMkv | VideoCompress | VideoFit25Mb | VideoFit10Mb
        | VideoFit20Mb | VideoFitCustom => {
            let compress = action == VideoCompress;
            let kbps = video_kbps.unwrap_or_else(|| video_bitrate_kbps(probe, compress));
            v.extend(os(&["-map", "0:v:0", "-map", "0:a:0?"]));
            v.extend(h264_args(encoder, kbps));
            v.extend(os(&["-c:a", "aac", "-b:a", &format!("{audio_kbps}k")]));
            if matches!(action, VideoMp4 | VideoMov) || compress || video_kbps.is_some() {
                v.extend(os(&["-movflags", "+faststart"]));
            }
        }
        VideoWebm => {
            v.extend(os(&[
                "-map",
                "0:v:0",
                "-map",
                "0:a:0?",
                "-c:v",
                "libvpx-vp9",
                "-b:v",
                "0",
                "-crf",
                "33",
                "-deadline",
                "good",
                "-cpu-used",
                "4",
                "-row-mt",
                "1",
                "-c:a",
                "libopus",
                "-b:a",
                "128k",
            ]));
        }
        VideoGif => {
            v.extend(os(&[
                "-vf",
                "fps=12,scale='min(480,iw)':-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
                "-loop",
                "0",
            ]));
        }
        VideoMp3 => v.extend(os(&["-vn", "-c:a", "libmp3lame", "-q:a", "2"])),
        VideoM4a => v.extend(os(&["-vn", "-c:a", "aac", "-b:a", "192k"])),
        VideoWav => v.extend(os(&["-vn", "-c:a", "pcm_s16le"])),
        _ => {}
    }
    v
}

/// Arguments (without input/output) for an audio action on one file.
pub fn audio_args(action: ActionId, out_ext: &str) -> Vec<OsString> {
    use ActionId::*;
    let mut v = os(&["-vn"]);
    match action {
        AudioM4a => v.extend(os(&["-c:a", "aac", "-b:a", "192k"])),
        AudioMp3 => v.extend(os(&["-c:a", "libmp3lame", "-q:a", "2"])),
        AudioWav => v.extend(os(&["-c:a", "pcm_s16le"])),
        AudioFlac => v.extend(os(&["-c:a", "flac"])),
        AudioEvenOut => {
            v.extend(os(&["-af", "loudnorm=I=-16:TP=-1.5:LRA=11"]));
            v.extend(os(audio_codec_for(out_ext)));
        }
        _ => {}
    }
    v
}

/// Video bitrate (kbps) that should land under `target_bytes`, leaving 5%
/// headroom for the container. `None` when it can't fit at a watchable rate.
pub fn fit_bitrate_kbps(target_bytes: u64, duration_ms: u64, audio_kbps: u64) -> Option<u64> {
    if duration_ms == 0 {
        return None;
    }
    let total_kbps = target_bytes * 8 * 95 / 100 / duration_ms; // bits/ms == kbit/s
    let video = total_kbps.checked_sub(audio_kbps)?;
    (video >= 40).then_some(video)
}

fn fit_target(action: ActionId, params: &JobParams) -> Option<u64> {
    match action {
        ActionId::VideoFit25Mb => Some(25 * 1_048_576),
        ActionId::VideoFit10Mb => Some(10 * 1_048_576),
        ActionId::VideoFit20Mb => Some(20 * 1_048_576),
        ActionId::VideoFitCustom => params.target_bytes,
        _ => None,
    }
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn ms_arg(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

fn input(src: &Path) -> Vec<OsString> {
    vec![OsString::from("-i"), src.as_os_str().to_os_string()]
}

fn output(part: &Path, ext: &str) -> Vec<OsString> {
    vec![
        OsString::from("-f"),
        OsString::from(muxer_for(ext)),
        part.as_os_str().to_os_string(),
    ]
}

/// Context passed through to [`run_ffmpeg`].
pub struct Runner<'a> {
    pub ctl: &'a JobCancellation,
    pub on_handle: &'a (dyn Fn(JobHandle) + Sync),
    pub on_progress: &'a mut dyn FnMut(Option<u8>),
}

impl Runner<'_> {
    fn run(
        &mut self,
        args: Vec<OsString>,
        src: &Path,
        part: &Path,
        dst: &Path,
        duration_ms: Option<u64>,
    ) -> Result<u64, EngineError> {
        let on_handle = self.on_handle;
        run_ffmpeg(
            &args,
            src,
            part,
            dst,
            duration_ms,
            self.ctl,
            on_handle,
            &mut *self.on_progress,
        )
    }
}

/// Run one video action on `src`, writing `dst`.
pub fn run_video(
    action: ActionId,
    src: &Path,
    dst: &Path,
    params: &JobParams,
    r: &mut Runner<'_>,
) -> Result<u64, EngineError> {
    let info = probe(src)?;
    if r.ctl.is_cancelled() {
        return Err(cancelled_error(src));
    }
    let out_ext = ext_of(dst);

    if action == ActionId::VideoTrim {
        return trim(src, dst, params, &info, true, r);
    }

    if let Some(target) = fit_target(action, params) {
        return fit_under(action, src, dst, target, &info, r);
    }

    let no_video = info.video_codec.is_none();
    if no_video
        && !matches!(
            action,
            ActionId::VideoMp3 | ActionId::VideoM4a | ActionId::VideoWav
        )
    {
        return Err(EngineError::new(
            format!("Couldn't read {}", display_name(src)),
            "It has no picture, only sound. Nothing was made.",
            "no video stream",
        ));
    }
    if info.audio_codec.is_none()
        && matches!(
            action,
            ActionId::VideoMp3 | ActionId::VideoM4a | ActionId::VideoWav
        )
    {
        return Err(EngineError::new(
            format!("Couldn't find sound in {}.", display_name(src)),
            "Nothing was made.",
            "no audio stream",
        ));
    }

    let part = fresh_part_path(dst);
    let mut args = input(src);
    args.extend(video_args(
        action,
        &info,
        h264_encoder(),
        None,
        AUDIO_KBPS_VIDEO.max(160),
    ));
    args.extend(output(&part, &out_ext));
    let size = r.run(args, src, &part, dst, info.duration_ms)?;

    if action == ActionId::VideoCompress && size >= info.size_bytes {
        let _ = super::commit::remove_if_same_file(dst, super::commit::file_identity(dst));
        return Err(EngineError::new(
            format!("Couldn't make {} smaller.", display_name(src)),
            "It is already about as small as this setting can make it. Nothing was made.",
            format!("compressed {size} >= original {}", info.size_bytes),
        ));
    }
    Ok(size)
}

fn fit_under(
    action: ActionId,
    src: &Path,
    dst: &Path,
    target: u64,
    info: &ProbeInfo,
    r: &mut Runner<'_>,
) -> Result<u64, EngineError> {
    let label = size_label(target);
    let fail = |technical: String| {
        log_technical_error("media::fit_under", &technical);
        EngineError::new(
            format!("Couldn't fit {} under {label}.", display_name(src)),
            "It is too long to fit that size and still be watchable. Nothing was made.",
            technical,
        )
    };
    let Some(duration) = info.duration_ms.filter(|d| *d > 0) else {
        return Err(EngineError::new(
            format!("Couldn't read {}", display_name(src)),
            "Chalk couldn't tell how long the video is, so it can't aim for a size. Nothing was made.",
            "duration unknown",
        ));
    };
    let audio_kbps = if info.audio_codec.is_some() {
        AUDIO_KBPS_VIDEO
    } else {
        0
    };
    let mut kbps = fit_bitrate_kbps(target, duration, audio_kbps)
        .ok_or_else(|| fail("bitrate too low".into()))?;
    // Never aim above a clean-copy bitrate; small files stay small.
    kbps = kbps.min(video_bitrate_kbps(info, false));

    for attempt in 0..3 {
        if r.ctl.is_cancelled() {
            return Err(cancelled_error(src));
        }
        let part = fresh_part_path(dst);
        let mut args = input(src);
        args.extend(video_args(
            action,
            info,
            h264_encoder(),
            Some(kbps),
            audio_kbps.max(32),
        ));
        args.extend(output(&part, "mp4"));
        let on_handle = r.on_handle;
        run_ffmpeg_to_part(
            &args,
            src,
            &part,
            dst,
            info.duration_ms,
            r.ctl,
            on_handle,
            &mut *r.on_progress,
        )?;
        let size = std::fs::metadata(&part)
            .map(|m| m.len())
            .unwrap_or(u64::MAX);
        if size <= target {
            let size = commit_or_cleanup(src, &part, dst, r.ctl)?;
            (r.on_progress)(Some(100));
            return Ok(size);
        }
        let _ = std::fs::remove_file(&part);
        // Aim lower by how far over we were, plus 10%.
        let next = kbps * target / size.max(1) * 9 / 10;
        log_technical_error(
            "media::fit_under",
            &format!("attempt {attempt}: {size} bytes > {target}; {kbps}k -> {next}k"),
        );
        if next < 40 {
            break;
        }
        kbps = next;
    }
    Err(fail("still over target after 3 tries".into()))
}

fn trim(
    src: &Path,
    dst: &Path,
    params: &JobParams,
    info: &ProbeInfo,
    is_video: bool,
    r: &mut Runner<'_>,
) -> Result<u64, EngineError> {
    let start = params.start_ms.unwrap_or(0);
    let end = params.end_ms.or(info.duration_ms).unwrap_or(u64::MAX);
    if end <= start || info.duration_ms.is_some_and(|d| start >= d) {
        return Err(EngineError::new(
            "Check the start and end times.",
            "The end has to come after the start, inside the file. Nothing was made.",
            format!("bad trim range {start}..{end}"),
        ));
    }
    let out_ext = ext_of(dst);
    let span = info
        .duration_ms
        .map(|d| end.min(d) - start)
        .or(Some(end - start));
    let range = |args: &mut Vec<OsString>| {
        args.extend(os(&["-ss", &ms_arg(start)]));
        if end != u64::MAX {
            args.extend(os(&["-to", &ms_arg(end)]));
        }
    };

    // First a lossless cut.
    let part = fresh_part_path(dst);
    let mut args = Vec::new();
    range(&mut args);
    args.extend(input(src));
    args.extend(os(&["-map", "0", "-c", "copy"]));
    args.extend(output(&part, &out_ext));
    match r.run(args, src, &part, dst, span) {
        Ok(size) => return Ok(size),
        Err(e) if r.ctl.is_cancelled() => return Err(e),
        Err(e) => log_technical_error("media::trim/copy", &e.technical),
    }

    // Copy failed (keyframes, odd container): re-encode with the source's kind.
    let part = fresh_part_path(dst);
    let mut args = Vec::new();
    range(&mut args);
    args.extend(input(src));
    if is_video {
        args.extend(video_args(
            ActionId::VideoMp4,
            info,
            h264_encoder(),
            None,
            160,
        ));
    } else {
        args.extend(os(&["-vn"]));
        args.extend(os(audio_codec_for(&out_ext)));
    }
    args.extend(output(&part, &out_ext));
    r.run(args, src, &part, dst, span)
}

/// Run one audio action on `src` (all but Join), writing `dst`.
pub fn run_audio(
    action: ActionId,
    src: &Path,
    dst: &Path,
    params: &JobParams,
    r: &mut Runner<'_>,
) -> Result<u64, EngineError> {
    let info = probe(src)?;
    if info.audio_codec.is_none() {
        return Err(EngineError::new(
            format!("Couldn't find sound in {}.", display_name(src)),
            "Nothing was made.",
            "no audio stream",
        ));
    }
    if action == ActionId::AudioTrim {
        return trim(src, dst, params, &info, false, r);
    }
    let out_ext = ext_of(dst);
    let part = fresh_part_path(dst);
    let mut args = input(src);
    args.extend(audio_args(action, &out_ext));
    args.extend(output(&part, &out_ext));
    r.run(args, src, &part, dst, info.duration_ms)
}

/// Join audio files in drag order into one m4a.
pub fn join_audio(sources: &[PathBuf], dst: &Path, r: &mut Runner<'_>) -> Result<u64, EngineError> {
    let first = sources.first().map(PathBuf::as_path).unwrap_or(dst);
    let mut total = 0u64;
    for src in sources {
        let info = probe(src)?;
        if info.audio_codec.is_none() {
            return Err(EngineError::new(
                format!("Couldn't find sound in {}.", display_name(src)),
                "Nothing was made.",
                "no audio stream",
            ));
        }
        total += info.duration_ms.unwrap_or(0);
    }
    let part = fresh_part_path(dst);
    let mut args = Vec::new();
    for src in sources {
        args.extend(input(src));
    }
    args.extend(os(&["-filter_complex", &join_filter(sources.len())]));
    args.extend(os(&["-map", "[out]", "-c:a", "aac", "-b:a", "192k"]));
    args.extend(output(&part, "m4a"));
    r.run(args, first, &part, dst, Some(total).filter(|t| *t > 0))
}

/// `[0:a]aresample…[a0];…;[a0][a1]concat=n=2:v=0:a=1[out]`
pub fn join_filter(n: usize) -> String {
    let mut f = String::new();
    for i in 0..n {
        f.push_str(&format!(
            "[{i}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo[a{i}];"
        ));
    }
    for i in 0..n {
        f.push_str(&format!("[a{i}]"));
    }
    f.push_str(&format!("concat=n={n}:v=0:a=1[out]"));
    f
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-media-{}-{tag}-{}",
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

    /// Make a sample file with the sidecar (lavfi test sources).
    pub(crate) fn make_sample(path: &Path, lavfi: &[&str], extra: &[&str]) {
        let mut args: Vec<String> = vec!["-nostdin".into(), "-v".into(), "error".into()];
        for l in lavfi {
            args.extend(["-f".into(), "lavfi".into(), "-i".into(), (*l).into()]);
        }
        args.extend(extra.iter().map(|s| s.to_string()));
        args.push(path.to_string_lossy().into_owned());
        let status = std::process::Command::new(ffmpeg_path().unwrap())
            .args(&args)
            .status()
            .unwrap();
        assert!(status.success(), "sample {args:?}");
    }

    fn runner_parts() -> (JobCancellation, Box<dyn Fn(JobHandle) + Sync>) {
        (JobCancellation::new(), Box::new(|_| {}))
    }

    #[test]
    fn fit_bitrate_math() {
        // 10 MB over 60 s with 128k audio: about 1.2 Mbit/s of video.
        let kbps = fit_bitrate_kbps(10 * 1_048_576, 60_000, 128).unwrap();
        assert!((1100..1300).contains(&kbps), "{kbps}");
        assert_eq!(fit_bitrate_kbps(100_000, 600_000, 128), None);
        assert_eq!(fit_bitrate_kbps(1_000_000, 0, 128), None);
    }

    #[test]
    fn recipes_never_use_libx264_and_name_the_muxer() {
        let probe = ProbeInfo {
            duration_ms: Some(10_000),
            width: Some(1920),
            height: Some(1080),
            video_codec: Some("h264".into()),
            audio_codec: Some("aac".into()),
            size_bytes: 20_000_000,
        };
        for action in [
            ActionId::VideoMp4,
            ActionId::VideoCompress,
            ActionId::VideoFit10Mb,
            ActionId::VideoMov,
            ActionId::VideoMkv,
        ] {
            let args = video_args(action, &probe, "h264_mf", None, 128);
            let joined = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(joined.contains("-c:v h264_mf"), "{joined}");
            assert!(!joined.contains("libx264"), "{joined}");
        }
        assert_eq!(muxer_for("m4a"), "ipod");
        assert_eq!(muxer_for("MKV"), "matroska");
        assert!(join_filter(2).ends_with("[a0][a1]concat=n=2:v=0:a=1[out]"));
    }

    #[test]
    fn audio_recipes_end_to_end() {
        let dir = temp_dir("audio");
        let src = dir.join("talk.m4a");
        make_sample(
            &src,
            &["sine=frequency=440:duration=3"],
            &["-c:a", "aac", "-f", "ipod"],
        );
        let before = fs::read(&src).unwrap();
        let (ctl, h) = runner_parts();
        let mut progress = |_p: Option<u8>| {};
        let mut r = Runner {
            ctl: &ctl,
            on_handle: &*h,
            on_progress: &mut progress,
        };
        let params = JobParams::default();
        for (action, name, codec) in [
            (ActionId::AudioWav, "talk.wav", "pcm_s16le"),
            (ActionId::AudioFlac, "talk.flac", "flac"),
            (ActionId::AudioMp3, "talk.mp3", "mp3"),
            (ActionId::AudioEvenOut, "talk-even.m4a", "aac"),
        ] {
            let dst = dir.join(name);
            let size = run_audio(action, &src, &dst, &params, &mut r).unwrap();
            assert!(size > 0);
            let info = probe(&dst).unwrap();
            assert_eq!(info.audio_codec.as_deref(), Some(codec), "{name}");
        }
        let trim_dst = dir.join("talk-trim.m4a");
        let trim = JobParams {
            start_ms: Some(500),
            end_ms: Some(1500),
            ..Default::default()
        };
        run_audio(ActionId::AudioTrim, &src, &trim_dst, &trim, &mut r).unwrap();
        let d = probe(&trim_dst).unwrap().duration_ms.unwrap();
        assert!((700..1400).contains(&d), "trim duration {d}");

        let joined = dir.join("talk-joined.m4a");
        join_audio(&[src.clone(), dir.join("talk.wav")], &joined, &mut r).unwrap();
        let d = probe(&joined).unwrap().duration_ms.unwrap();
        assert!((5500..6500).contains(&d), "join duration {d}");

        assert_eq!(fs::read(&src).unwrap(), before, "original untouched");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn video_recipes_end_to_end() {
        let dir = temp_dir("video");
        let src = dir.join("intro.mkv");
        make_sample(
            &src,
            &[
                "testsrc2=size=320x240:rate=15:duration=3",
                "sine=frequency=330:duration=3",
            ],
            &[
                "-c:v", "mpeg4", "-q:v", "3", "-c:a", "aac", "-f", "matroska",
            ],
        );
        let before = fs::read(&src).unwrap();
        let (ctl, h) = runner_parts();
        let mut progress = |_p: Option<u8>| {};
        let mut r = Runner {
            ctl: &ctl,
            on_handle: &*h,
            on_progress: &mut progress,
        };
        let params = JobParams::default();

        let mp4 = dir.join("intro.mp4");
        run_video(ActionId::VideoMp4, &src, &mp4, &params, &mut r).unwrap();
        let info = probe(&mp4).unwrap();
        assert_eq!(info.video_codec.as_deref(), Some("h264"));
        assert_eq!(info.audio_codec.as_deref(), Some("aac"));

        let gif = dir.join("intro.gif");
        run_video(ActionId::VideoGif, &src, &gif, &params, &mut r).unwrap();
        assert_eq!(probe(&gif).unwrap().video_codec.as_deref(), Some("gif"));

        let mp3 = dir.join("intro.mp3");
        run_video(ActionId::VideoMp3, &src, &mp3, &params, &mut r).unwrap();
        assert_eq!(probe(&mp3).unwrap().audio_codec.as_deref(), Some("mp3"));

        let fit = dir.join("intro-100kb.mp4");
        let custom = JobParams {
            target_bytes: Some(200 * 1024),
            ..Default::default()
        };
        let size = run_video(ActionId::VideoFitCustom, &src, &fit, &custom, &mut r).unwrap();
        assert!(size <= 200 * 1024, "fit size {size}");

        assert_eq!(fs::read(&src).unwrap(), before, "original untouched");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_before_start_writes_nothing() {
        let dir = temp_dir("cancel");
        let src = dir.join("talk.wav");
        make_sample(&src, &["sine=duration=1"], &["-f", "wav"]);
        let (ctl, h) = runner_parts();
        assert!(ctl.cancel().won());
        let mut progress = |_p: Option<u8>| {};
        let mut r = Runner {
            ctl: &ctl,
            on_handle: &*h,
            on_progress: &mut progress,
        };
        let dst = dir.join("talk.m4a");
        assert!(
            run_audio(
                ActionId::AudioM4a,
                &src,
                &dst,
                &JobParams::default(),
                &mut r
            )
            .is_err()
        );
        assert!(!dst.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
