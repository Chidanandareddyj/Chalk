use crate::{
    dpi::{dip_to_px, primary_monitor_dpi},
    geometry::{Corner, puck_rect},
};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::RECT;

pub const CARD_WINDOW_LABEL: &str = "card";
pub fn card_rect_px(
    corner: Corner,
    work: RECT,
    dpi: u32,
    card_w_dip: f32,
    card_h_dip: f32,
    shadow_pad_dip: f32,
) -> RECT {
    let puck = puck_rect(corner, work, dpi);
    let pad = dip_to_px(shadow_pad_dip, dpi);
    let gap = dip_to_px(14.0, dpi);
    // Keep the edge nearest the puck fixed. On small work areas or high
    // display scaling the card body scrolls within the remaining space.
    let space_x = match corner {
        Corner::TopLeft | Corner::BottomLeft => work.right - puck.left,
        _ => puck.right - work.left,
    };
    let space_y = match corner {
        Corner::BottomLeft | Corner::BottomRight => puck.top - gap - work.top,
        _ => work.bottom - puck.bottom - gap,
    };
    let width = dip_to_px(card_w_dip, dpi).min((space_x - pad).max(1));
    let height = dip_to_px(card_h_dip, dpi).min((space_y - pad).max(1));
    let left = match corner {
        Corner::TopLeft | Corner::BottomLeft => puck.left,
        _ => puck.right - width,
    };
    let top = match corner {
        Corner::BottomLeft | Corner::BottomRight => puck.top - gap - height,
        _ => puck.bottom + gap,
    };
    RECT {
        left: left - pad,
        top: top - pad,
        right: left + width + pad,
        bottom: top + height + pad,
    }
}
pub fn show_card(app: &AppHandle, corner: Corner, card_w_dip: f32, card_h_dip: f32) {
    let runtime = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = runtime.get_webview_window(CARD_WINDOW_LABEL).or_else(|| {
            WebviewWindowBuilder::new(
                &runtime,
                CARD_WINDOW_LABEL,
                WebviewUrl::App("index.html".into()),
            )
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .visible(false)
            .build()
            .ok()
        });
        if let Some(window) = window {
            let dpi = primary_monitor_dpi();
            let work = crate::geometry::primary_work_area();
            let r = card_rect_px(corner, work, dpi, card_w_dip, card_h_dip, 16.0);
            let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
                r.left, r.top,
            )));
            let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
                (r.right - r.left) as u32,
                (r.bottom - r.top) as u32,
            )));
            set_visible(&window, true);
            let _ = window.show();
        }
    });
}
/// Give the card keyboard focus (More search, question fields). Only after a
/// drop finished, never during a drag.
pub fn focus_card(app: &AppHandle) {
    let runtime = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = runtime.get_webview_window(CARD_WINDOW_LABEL) {
            let _ = w.set_focus();
        }
    });
}

pub fn hide_card(app: &AppHandle) {
    let runtime = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = runtime.get_webview_window(CARD_WINDOW_LABEL) {
            set_visible(&w, false);
            let _ = w.hide();
        }
    });
}
fn set_visible(window: &WebviewWindow, visible: bool) {
    #[cfg(windows)]
    {
        let _ = window.with_webview(move |wv| unsafe {
            let _ = wv.controller().SetIsVisible(visible);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORK: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    #[test]
    fn small_scaled_desktops_keep_the_entire_window_in_the_work_area() {
        let work = RECT {
            left: 48,
            top: 40,
            right: 1072,
            bottom: 720,
        };
        for dpi in [96, 120, 144, 192] {
            for corner in [
                Corner::TopLeft,
                Corner::TopRight,
                Corner::BottomLeft,
                Corner::BottomRight,
            ] {
                let r = card_rect_px(corner, work, dpi, 560.0, 740.0, 16.0);
                assert!(r.left >= work.left && r.right <= work.right);
                assert!(r.top >= work.top && r.bottom <= work.bottom);
                let puck = puck_rect(corner, work, dpi);
                let visible_gap = dip_to_px(14.0, dpi) - dip_to_px(16.0, dpi);
                assert!(r.top == puck.bottom + visible_gap || r.bottom == puck.top - visible_gap);
            }
        }
    }

    #[test]
    fn visible_card_gap_and_alignment_at_96_and_144_dpi() {
        for dpi in [96, 144] {
            for corner in [
                Corner::TopLeft,
                Corner::TopRight,
                Corner::BottomLeft,
                Corner::BottomRight,
            ] {
                let puck = puck_rect(corner, WORK, dpi);
                let r = card_rect_px(corner, WORK, dpi, 330.0, 200.0, 12.0);
                let pad = dip_to_px(12.0, dpi);
                let gap = dip_to_px(14.0, dpi);
                let l = r.left + pad;
                let rr = r.right - pad;
                let t = r.top + pad;
                let b = r.bottom - pad;
                if matches!(corner, Corner::BottomLeft | Corner::BottomRight) {
                    assert_eq!(puck.top - b, gap);
                } else {
                    assert_eq!(t - puck.bottom, gap);
                }
                if matches!(corner, Corner::TopLeft | Corner::BottomLeft) {
                    assert_eq!(l, puck.left);
                } else {
                    assert_eq!(rr, puck.right);
                }
            }
        }
    }
}
