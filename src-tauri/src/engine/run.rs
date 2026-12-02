//! One entry point for every action: picks the engine, runs it over the
//! sources and reports the files it actually made. SPEC.md §6 and §9.

use super::commit::{JobCancellation, commit_or_cleanup, fresh_part_path};
use super::ffmpeg::JobHandle;
use super::media::{self, Runner};
use super::pdf::{self, PageImage};
use super::{EngineError, JobParams, cancelled_error, display_name, docx, image};
use crate::catalog::ActionId;
use std::path::{Path, PathBuf};

/// What a finished job made.
#[derive(Debug, Clone, Default)]
pub struct JobOutput {
    pub outputs: Vec<PathBuf>,
    pub old_total: u64,
    pub new_total: u64,
}

/// Prints an HTML file to a PDF file (WebView2 on Windows). Provided by the
/// app so engines don't depend on Tauri.
pub type HtmlToPdf<'a> = &'a (dyn Fn(&Path, &Path) -> Result<(), String> + Sync);

/// Rendering resolution for page pictures.
const PAGE_DPI: f32 = 150.0;

fn scale(file_index: usize, n_files: usize, pct: u8) -> u8 {
    let n = n_files.max(1) as u32;
    ((file_index as u32 * 100 + u32::from(pct)) / n).min(100) as u8
}

fn word_print_failed(src: &Path, technical: String) -> EngineError {
    super::log_technical_error("docx::print", &technical);
    EngineError::new(
        format!("Couldn't make a PDF from {}", display_name(src)),
        "Windows couldn't lay out the document. Nothing was made.",
        technical,
    )
}

/// Write the Word file as HTML to a private temp file (never next to the
/// original) and print it to a PDF at `pdf_part`.
fn print_docx(src: &Path, pdf_part: &Path, html_to_pdf: HtmlToPdf<'_>) -> Result<(), EngineError> {
    let html = docx::docx_html(src)?;
    let dir = std::env::temp_dir().join("Chalk");
    std::fs::create_dir_all(&dir).map_err(|e| word_print_failed(src, e.to_string()))?;
    let tmp = fresh_part_path(&dir.join(format!(
        "print-{}-{}.html",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )));
    // fresh_part_path appends `.part`; WebView2 needs a real .html name.
    let tmp = tmp.with_extension("html");
    std::fs::write(&tmp, html).map_err(|e| word_print_failed(src, e.to_string()))?;
    let result = html_to_pdf(&tmp, pdf_part).map_err(|e| word_print_failed(src, e));
    let _ = std::fs::remove_file(&tmp);
    result?;
    if !pdf_part.is_file() {
        return Err(word_print_failed(src, "printer wrote no file".into()));
    }
    Ok(())
}

/// Run `action` over `sources`. `planned` comes from
/// [`crate::catalog::output_plan_with`]; engines that make one file per page
/// name their own outputs.
#[allow(clippy::too_many_arguments)]
pub fn run_job(
    action: ActionId,
    sources: &[PathBuf],
    planned: &[PathBuf],
    params: &JobParams,
    ctl: &JobCancellation,
    on_handle: &(dyn Fn(JobHandle) + Sync),
    on_progress: &mut dyn FnMut(usize, Option<u8>),
    html_to_pdf: HtmlToPdf<'_>,
) -> Result<JobOutput, EngineError> {
    use ActionId::*;
    let first = sources
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("file"));
    let mut out = JobOutput {
        old_total: sources
            .iter()
            .map(|s| std::fs::metadata(s).map(|m| m.len()).unwrap_or(0))
            .sum(),
        ..Default::default()
    };
    let n = sources.len();

    // Whole-drag actions first.
    match action {
        PdfMerge | AudioJoin => {
            let dst = planned
                .first()
                .ok_or_else(|| EngineError::new("Nothing to make.", "", "empty plan"))?;
            let size = if action == PdfMerge {
                on_progress(0, None);
                pdf::write_merge(sources, dst, ctl)?
            } else {
                let mut p = |pct: Option<u8>| on_progress(0, pct);
                let mut r = Runner {
                    ctl,
                    on_handle,
                    on_progress: &mut p,
                };
                media::join_audio(sources, dst, &mut r)?
            };
            out.outputs.push(dst.clone());
            out.new_total = size;
            return Ok(out);
        }
        More => {
            return Err(EngineError::new(
                "Pick an action first.",
                "Nothing was made.",
                "More is not a job",
            ));
        }
        _ => {}
    }

    for (i, src) in sources.iter().enumerate() {
        if ctl.is_cancelled() {
            return Err(cancelled_error(src));
        }
        let planned_dst = planned.get(i).cloned();
        let mut progress = |pct: Option<u8>| on_progress(i, pct.map(|p| scale(i, n, p)));
        let need_dst = || {
            planned_dst
                .clone()
                .ok_or_else(|| EngineError::new("Nothing to make.", "", "missing planned output"))
        };

        let made: Vec<(PathBuf, u64)> = match action {
            ImageJpg | ImagePdf | ImageWebp | ImageCompress | ImageFit1Mb | ImageFit100Kb
            | ImageFit50Kb | ImageAvif | ImageHeic | ImageTiff | ImageGif | ImageBmp | ImageIco
            | ImageFit200Kb | ImageFit500Kb | ImageFit2Mb | ImageFitCustom | ImageResize => {
                let dst = need_dst()?;
                let size =
                    image::run_image_action_with(action, src, &dst, params, ctl, &mut progress)?;
                vec![(dst, size)]
            }

            ImageOcr => {
                let dst = need_dst()?;
                vec![(dst.clone(), super::ocr::write_text(src, &dst, ctl)?)]
            }
            ImageSearchablePdf => {
                let dst = need_dst()?;
                vec![(dst.clone(), pdf::write_searchable(src, &dst, ctl)?)]
            }

            VideoMp4 | VideoGif | VideoMp3 | VideoCompress | VideoFit25Mb | VideoFit10Mb
            | VideoFit20Mb | VideoMov | VideoMkv | VideoWebm | VideoM4a | VideoWav
            | VideoFitCustom | VideoTrim => {
                let dst = need_dst()?;
                let mut r = Runner {
                    ctl,
                    on_handle,
                    on_progress: &mut progress,
                };
                let size = media::run_video(action, src, &dst, params, &mut r)?;
                vec![(dst, size)]
            }

            AudioM4a | AudioWav | AudioFlac | AudioTrim | AudioMp3 | AudioEvenOut => {
                let dst = need_dst()?;
                let mut r = Runner {
                    ctl,
                    on_handle,
                    on_progress: &mut progress,
                };
                let size = media::run_audio(action, src, &dst, params, &mut r)?;
                vec![(dst, size)]
            }

            PdfText => {
                let dst = need_dst()?;
                vec![(dst.clone(), pdf::write_text(src, &dst, ctl)?)]
            }
            PdfCompress => {
                let dst = need_dst()?;
                vec![(dst.clone(), pdf::write_compress(src, &dst, ctl)?)]
            }
            PdfPassword => {
                let dst = need_dst()?;
                let password = params.password.as_deref().unwrap_or("");
                vec![(dst.clone(), pdf::write_protected(src, &dst, password, ctl)?)]
            }
            PdfSplit => pdf::write_split(src, ctl, &mut progress)?,
            PdfJpg | PdfPng => {
                let format = if action == PdfJpg {
                    PageImage::Jpg
                } else {
                    PageImage::Png
                };
                pdf::write_page_images(src, src, format, PAGE_DPI, None, ctl, &mut progress)?
            }

            DocxText => {
                let dst = need_dst()?;
                vec![(dst.clone(), docx::write_docx_text(src, &dst, ctl)?)]
            }
            DocxHtml => {
                let dst = need_dst()?;
                vec![(dst.clone(), docx::write_docx_html(src, &dst, ctl)?)]
            }
            DocxZip => {
                let dst = need_dst()?;
                vec![(dst.clone(), docx::write_docx_zip(src, &dst, ctl)?)]
            }
            DocxPdf => {
                let dst = need_dst()?;
                progress(None);
                let part = fresh_part_path(&dst);
                if let Err(e) = print_docx(src, &part, html_to_pdf) {
                    let _ = std::fs::remove_file(&part);
                    return Err(e);
                }
                let size = commit_or_cleanup(src, &part, &dst, ctl)?;
                vec![(dst, size)]
            }
            DocxPng => {
                progress(None);
                let dir = std::env::temp_dir().join("Chalk");
                let _ = std::fs::create_dir_all(&dir);
                let tmp_pdf =
                    fresh_part_path(&dir.join(format!("print-{}-{i}.pdf", std::process::id())))
                        .with_extension("pdf");
                let result = print_docx(src, &tmp_pdf, html_to_pdf).and_then(|()| {
                    pdf::write_page_images(
                        &tmp_pdf,
                        src,
                        PageImage::Png,
                        PAGE_DPI,
                        None,
                        ctl,
                        &mut progress,
                    )
                });
                let _ = std::fs::remove_file(&tmp_pdf);
                result?
            }

            PdfMerge | AudioJoin | More => unreachable!("handled above"),
        };

        for (path, size) in made {
            out.new_total += size;
            out.outputs.push(path);
        }
        on_progress(i, Some(scale(i, n, 100)));
    }

    if out.outputs.is_empty() {
        return Err(EngineError::new(
            format!("Couldn't make anything from {}", display_name(&first)),
            "Nothing was made.",
            "engine returned no outputs",
        ));
    }
    Ok(out)
}
