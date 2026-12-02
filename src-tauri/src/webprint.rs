//! Word → PDF through WebView2's own printer (SPEC.md §9.5 option 2). Runs
//! after a drop on a hidden, off-taskbar webview; never during a drag.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const TIMEOUT: Duration = Duration::from_secs(90);

/// Print `html` (a local file) to `pdf`. Blocks the calling worker thread,
/// not the UI thread.
pub fn html_to_pdf(app: &AppHandle, html: &Path, pdf: &Path) -> Result<(), String> {
    let url = tauri::Url::from_file_path(html).map_err(|()| "bad html path".to_string())?;
    let label = format!(
        "print-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let pdf_path = pdf.to_path_buf();
    let (tx, rx) = mpsc::channel::<Result<(), String>>();

    let runtime = app.clone();
    let build_label = label.clone();
    app.run_on_main_thread(move || {
        let tx_load = tx.clone();
        let built = WebviewWindowBuilder::new(&runtime, &build_label, WebviewUrl::External(url))
            .visible(false)
            .skip_taskbar(true)
            .decorations(false)
            .focused(false)
            .inner_size(816.0, 1056.0)
            .on_page_load(move |window, payload| {
                if payload.event() != tauri::webview::PageLoadEvent::Finished {
                    return;
                }
                let tx = tx_load.clone();
                let pdf_path = pdf_path.clone();
                let started = window.with_webview(move |wv| {
                    if let Err(e) = print(&wv, &pdf_path, tx.clone()) {
                        let _ = tx.send(Err(e));
                    }
                });
                if let Err(e) = started {
                    let _ = tx_load.send(Err(e.to_string()));
                }
            })
            .build();
        if let Err(e) = built {
            let _ = tx.send(Err(e.to_string()));
        }
    })
    .map_err(|e| e.to_string())?;

    let result = rx
        .recv_timeout(TIMEOUT)
        .unwrap_or_else(|_| Err("print timed out".into()));

    let runtime = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = runtime.get_webview_window(&label) {
            let _ = w.destroy();
        }
    });
    result
}

#[cfg(windows)]
fn print(
    wv: &tauri::webview::PlatformWebview,
    pdf: &Path,
    tx: mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_7, ICoreWebView2Environment6,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use wv_core::{HSTRING, Interface};

    unsafe {
        let core = wv.controller().CoreWebView2().map_err(|e| e.to_string())?;
        let core7: ICoreWebView2_7 = core.cast().map_err(|e| e.to_string())?;
        let env6: ICoreWebView2Environment6 = wv.environment().cast().map_err(|e| e.to_string())?;
        let settings = env6.CreatePrintSettings().map_err(|e| e.to_string())?;
        settings
            .SetShouldPrintHeaderAndFooter(false)
            .map_err(|e| e.to_string())?;
        settings
            .SetShouldPrintBackgrounds(true)
            .map_err(|e| e.to_string())?;
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
            let _ = tx.send(match result {
                Ok(()) if ok => Ok(()),
                Ok(()) => Err("PrintToPdf reported failure".into()),
                Err(e) => Err(e.to_string()),
            });
            Ok(())
        }));
        core7
            .PrintToPdf(&HSTRING::from(pdf.as_os_str()), &settings, &handler)
            .map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
fn print(
    _wv: &tauri::webview::PlatformWebview,
    _pdf: &Path,
    _tx: mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    Err("printing needs WebView2 on Windows".into())
}
