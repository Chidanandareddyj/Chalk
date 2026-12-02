//! Output naming for jobs. See SPEC.md §6.7.
//!
//! Every output is written next to the original and never overwrites it. The
//! original path is never produced by these helpers: if the candidate name
//! would equal the source (case-insensitively, as Windows compares paths), the
//! extension is appended as a suffix (`photo.jpg` -> `photo-jpg.jpg`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Build a non-colliding output path next to `original`.
///
/// `suffix` is inserted after the stem (e.g. `Some("-100kb")`), and `ext` is the
/// output extension with or without a leading dot. The result is passed through
/// [`unique`], so an existing file becomes `-2`, `-3`, and so on.
pub fn output_path(original: &Path, suffix: Option<&str>, ext: &str) -> PathBuf {
    let dir = original.parent().unwrap_or_else(|| Path::new("."));
    let stem = original
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = ext.trim_start_matches('.');

    let suf = suffix.unwrap_or("");
    let candidate = format!("{stem}{suf}.{ext}");

    // Windows paths compare case-insensitively. Compare file names so that a
    // relative original such as `photo.jpg` still matches `./photo.jpg`.
    let same_as_original = original
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(&candidate));

    let suffix = if same_as_original {
        format!("-{}", ext.to_ascii_lowercase())
    } else {
        suf.to_string()
    };

    unique(dir.join(format!("{stem}{suffix}.{ext}")))
}

/// Return `path` unchanged if it does not exist, otherwise the first free
/// `{stem}-N.{ext}` (`N` from 2 upward) in the same directory.
pub fn unique(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| OsString::from("output"));
    let ext = path.extension().map(|s| s.to_os_string());

    let mut n: u64 = 2;
    loop {
        let mut name = stem.clone();
        name.push(format!("-{n}"));
        if let Some(ext) = &ext {
            name.push(".");
            name.push(ext);
        }

        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{output_path, unique};
    use std::fs;
    use std::path::{Path, PathBuf};

    /// A clean, test-private directory under the OS temp dir.
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("chalk-names-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn name(path: &Path) -> String {
        path.file_name().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn adds_suffix_and_extension() {
        let dir = temp_dir("suffix");
        let src = dir.join("photo.png");
        fs::write(&src, b"x").unwrap();

        let out = output_path(&src, Some("-100kb"), "jpg");
        assert_eq!(name(&out), "photo-100kb.jpg");
        assert_eq!(out.parent(), Some(dir.as_path()));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn never_equals_original_same_extension() {
        let dir = temp_dir("same-ext");
        let src = dir.join("photo.jpg");
        fs::write(&src, b"x").unwrap();

        let out = output_path(&src, None, "jpg");
        assert_eq!(name(&out), "photo-jpg.jpg");
        assert_ne!(out, src);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn never_equals_original_case_insensitive() {
        let dir = temp_dir("case");
        let src = dir.join("photo.JPG");
        fs::write(&src, b"x").unwrap();

        let out = output_path(&src, None, "jpg");
        assert_eq!(name(&out), "photo-jpg.jpg");
        assert_ne!(out, src);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn strips_leading_dot_from_extension() {
        let dir = temp_dir("dot-ext");
        let src = dir.join("photo.png");
        fs::write(&src, b"x").unwrap();

        let out = output_path(&src, None, ".webp");
        assert_eq!(name(&out), "photo.webp");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn avoids_existing_files_with_counter() {
        let dir = temp_dir("collide");
        let src = dir.join("photo.png");
        fs::write(&src, b"x").unwrap();
        fs::write(dir.join("photo-100kb.jpg"), b"x").unwrap();

        let out = output_path(&src, Some("-100kb"), "jpg");
        assert_eq!(name(&out), "photo-100kb-2.jpg");

        fs::write(dir.join("photo-100kb-2.jpg"), b"x").unwrap();
        let out = output_path(&src, Some("-100kb"), "jpg");
        assert_eq!(name(&out), "photo-100kb-3.jpg");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn size_suffixes() {
        let dir = temp_dir("sizes");
        let photo = dir.join("photo.png");
        let intro = dir.join("intro.mp4");
        fs::write(&photo, b"x").unwrap();
        fs::write(&intro, b"x").unwrap();

        assert_eq!(
            name(&output_path(&photo, Some("-1mb"), "jpg")),
            "photo-1mb.jpg"
        );
        assert_eq!(
            name(&output_path(&intro, Some("-10mb"), "mp4")),
            "intro-10mb.mp4"
        );

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unique_leaves_free_path_alone() {
        let dir = temp_dir("unique-free");
        let free = dir.join("fresh.jpg");
        assert_eq!(unique(free.clone()), free);
        fs::remove_dir_all(&dir).unwrap();
    }
}
