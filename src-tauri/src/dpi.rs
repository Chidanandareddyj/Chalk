//! DPI helpers: DIP <-> physical pixel conversion.
//!
//! Layout is authored in DIPs, then converted with the DPI of the monitor the
//! window is on. Per-monitor v2 awareness is declared in the manifest. See
//! SPEC.md §7 (Compatibility).

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};

const DEFAULT_DPI: u32 = 96;

/// Converts device-independent pixels (DIPs) to physical pixels at `dpi`.
pub fn dip_to_px(dip: f32, dpi: u32) -> i32 {
    (dip * (dpi as f32 / 96.0)).round() as i32
}

/// Converts physical pixels to device-independent pixels (DIPs) at `dpi`.
pub fn px_to_dip(px: i32, dpi: u32) -> f32 {
    px as f32 * 96.0 / dpi as f32
}

/// DPI of the monitor that currently hosts `hwnd`, or 96 if it cannot be read.
pub fn window_dpi(hwnd: HWND) -> u32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { DEFAULT_DPI } else { dpi }
}

/// Effective DPI of the primary monitor, or 96 if it cannot be read.
pub fn primary_monitor_dpi() -> u32 {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() && dpi_x != 0 {
            dpi_x
        } else {
            DEFAULT_DPI
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{dip_to_px, primary_monitor_dpi, px_to_dip, window_dpi};
    use windows::Win32::Foundation::HWND;

    #[test]
    fn dip_to_px_at_96_dpi() {
        assert_eq!(dip_to_px(66.0, 96), 66);
        assert_eq!(dip_to_px(24.0, 96), 24);
        assert_eq!(dip_to_px(16.0, 96), 16);
        assert_eq!(dip_to_px(20.0, 96), 20);
        assert_eq!(dip_to_px(0.0, 96), 0);
        assert_eq!(dip_to_px(1.0, 96), 1);
    }

    #[test]
    fn dip_to_px_at_144_dpi() {
        assert_eq!(dip_to_px(66.0, 144), 99);
        assert_eq!(dip_to_px(24.0, 144), 36);
        assert_eq!(dip_to_px(16.0, 144), 24);
        assert_eq!(dip_to_px(20.0, 144), 30);
        assert_eq!(dip_to_px(1.0, 144), 2);
    }

    #[test]
    fn dip_to_px_rounds_to_nearest_pixel() {
        // 0.5 * 1.5 = 0.75 -> 1; 0.1 * 1.5 = 0.15 -> 0.
        assert_eq!(dip_to_px(0.5, 144), 1);
        assert_eq!(dip_to_px(0.1, 144), 0);
        // Rust rounds halves away from zero.
        assert_eq!(dip_to_px(0.5, 96), 1);
        assert_eq!(dip_to_px(1.5, 96), 2);
    }

    #[test]
    fn px_to_dip_at_96_and_144_dpi() {
        assert_eq!(px_to_dip(66, 96), 66.0);
        assert_eq!(px_to_dip(99, 144), 66.0);
        assert_eq!(px_to_dip(24, 96), 24.0);
        assert_eq!(px_to_dip(36, 144), 24.0);
        assert_eq!(px_to_dip(0, 96), 0.0);
    }

    #[test]
    fn px_to_dip_inverts_dip_to_px_for_whole_pixels() {
        for dpi in [96, 120, 144, 192] {
            for px in [0, 1, 16, 24, 66, 99, 123, 1920] {
                let dip = px_to_dip(px, dpi);
                assert_eq!(dip_to_px(dip, dpi), px, "px {px} at {dpi} DPI");
            }
        }
    }

    #[test]
    fn window_dpi_falls_back_for_invalid_window() {
        // GetDpiForWindow returns 0 for a null HWND.
        assert_eq!(window_dpi(HWND::default()), 96);
    }

    #[test]
    fn primary_monitor_dpi_is_usable() {
        let dpi = primary_monitor_dpi();
        assert!(dpi >= 96, "unexpected primary DPI {dpi}");
    }
}
