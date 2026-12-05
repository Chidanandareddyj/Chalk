//! Puck geometry and primary work-area lookup.
//!
//! All layout constants are in DIPs; rects returned by `puck_rect` and
//! `puck_window_rect` are in physical pixels for the given DPI. See SPEC.md
//! §8.1.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

use crate::dpi::dip_to_px;
use crate::ux_timing::{CATCH_ZONE_PX, PUCK_SLIVER_DIP, TILE_ENTRY_DISTANCE_PX};

/// Screen corner that hosts the puck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

// Kept as an explicit impl so the derive list matches the spec verbatim.
#[allow(clippy::derivable_impls)]
impl Default for Corner {
    fn default() -> Self {
        Corner::BottomRight
    }
}

/// Puck diameter in DIPs.
pub const PUCK_SIZE_DIP: f32 = 66.0;
/// Horizontal inset from the left/right work-area edge in DIPs.
pub const PUCK_INSET_X_DIP: f32 = 24.0;
/// Vertical inset from the top/bottom work-area edge in DIPs.
pub const PUCK_INSET_Y_DIP: f32 = 16.0;
/// Padding around the puck for its drop shadow in DIPs.
pub const PUCK_SHADOW_PAD_DIP: f32 = 20.0;

/// Wheel inner hub-edge radius in DIPs (SPEC.md §4).
pub const WHEEL_R0_DIP: f32 = 98.0;
/// Wheel outer resting tile radius in DIPs (SPEC.md §4).
pub const WHEEL_R1_DIP: f32 = 214.0;
/// Wheel outer active tile radius in DIPs (SPEC.md §4).
pub const WHEEL_R1_ACTIVE_DIP: f32 = 226.0;
/// Angular half-gap on each side of a wheel tile in degrees (SPEC.md §4).
pub const WHEEL_GAP_DEG: f32 = 2.0;

const WHEEL_INSET_X_DIP: f32 = 260.0;
const WHEEL_INSET_BOTTOM_DIP: f32 = 254.0;
const WHEEL_INSET_TOP_DIP: f32 = 290.0;

const WHEEL_SIDE_PAD_DIP: f32 = 260.0;
const WHEEL_TOP_PAD_DIP: f32 = 292.0;
const WHEEL_BOTTOM_PAD_DIP: f32 = 254.0;

/// Offset of the drag thumbnail layered window relative to cursor (in DIPs).
pub const THUMB_OFFSET_X_DIP: f32 = -134.0;
pub const THUMB_OFFSET_Y_DIP: f32 = 2.0;
/// Size of the drag thumbnail layered window in DIPs.
pub const THUMB_WIN_W_DIP: f32 = 142.0;
pub const THUMB_WIN_H_DIP: f32 = 134.0;

/// Work area of the primary monitor, in physical pixels.
///
/// Falls back to `SPI_GETWORKAREA`, then to a conservative 1920x1032 rect.
pub fn primary_work_area() -> RECT {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            return info.rcWork;
        }

        let mut work = RECT::default();
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(std::ptr::from_mut(&mut work).cast()),
            Default::default(),
        );
        if ok.is_ok() {
            return work;
        }

        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        }
    }
}

/// Rect of the 66 DIP puck inside `work`, in physical pixels at `dpi`.
pub fn puck_rect(corner: Corner, work: RECT, dpi: u32) -> RECT {
    let size = dip_to_px(PUCK_SIZE_DIP, dpi);
    let inset_x = dip_to_px(PUCK_INSET_X_DIP, dpi);
    let inset_y = dip_to_px(PUCK_INSET_Y_DIP, dpi);

    match corner {
        Corner::BottomRight => {
            let right = work.right - inset_x;
            let left = right - size;
            let bottom = work.bottom - inset_y;
            let top = bottom - size;
            RECT {
                left,
                top,
                right,
                bottom,
            }
        }
        Corner::BottomLeft => {
            let left = work.left + inset_x;
            let right = left + size;
            let bottom = work.bottom - inset_y;
            let top = bottom - size;
            RECT {
                left,
                top,
                right,
                bottom,
            }
        }
        Corner::TopRight => {
            let right = work.right - inset_x;
            let left = right - size;
            let top = work.top + inset_y;
            let bottom = top + size;
            RECT {
                left,
                top,
                right,
                bottom,
            }
        }
        Corner::TopLeft => {
            let left = work.left + inset_x;
            let right = left + size;
            let top = work.top + inset_y;
            let bottom = top + size;
            RECT {
                left,
                top,
                right,
                bottom,
            }
        }
    }
}

/// Window rect for a layered window that holds `puck` plus its shadow padding.
pub fn puck_window_rect(puck: RECT, dpi: u32) -> RECT {
    let pad = dip_to_px(PUCK_SHADOW_PAD_DIP, dpi);
    RECT {
        left: puck.left - pad,
        top: puck.top - pad,
        right: puck.right + pad,
        bottom: puck.bottom + pad,
    }
}

/// Horizontal pixel shift for the puck window at `tuck` in `0.0..=1.0`,
/// where `0.0` is the resting corner position and `1.0` tucks the puck into
/// the screen edge with only `PUCK_SLIVER_DIP` (6 DIP) visible.
pub fn puck_sliver_offset_px(corner: Corner, dpi: u32, tuck: f32) -> i32 {
    let max_shift_dip = PUCK_INSET_X_DIP + PUCK_SIZE_DIP - PUCK_SLIVER_DIP;
    let shift_dip = max_shift_dip * tuck.clamp(0.0, 1.0);
    let px = dip_to_px(shift_dip, dpi);
    match corner {
        Corner::TopLeft | Corner::BottomLeft => -px,
        Corner::TopRight | Corner::BottomRight => px,
    }
}

/// Horizontal pixel shift for the welcome slide-in at `hidden` in `0.0..=1.0`,
/// where `1.0` starts just outside the screen edge and `0.0` is resting.
pub fn puck_entry_offset_px(corner: Corner, dpi: u32, hidden: f32) -> i32 {
    let max_shift_dip = PUCK_INSET_X_DIP + PUCK_SIZE_DIP;
    let shift_dip = max_shift_dip * hidden.clamp(0.0, 1.0);
    let px = dip_to_px(shift_dip, dpi);
    match corner {
        Corner::TopLeft | Corner::BottomLeft => -px,
        Corner::TopRight | Corner::BottomRight => px,
    }
}

/// Returns `rect` shifted horizontally by `dx_px`.
pub fn offset_rect_x(rect: RECT, dx_px: i32) -> RECT {
    RECT {
        left: rect.left + dx_px,
        top: rect.top,
        right: rect.right + dx_px,
        bottom: rect.bottom,
    }
}

/// Centre of `puck` in physical pixels.
#[allow(dead_code)] // Used by geometry tests and kept as a public layout helper.
pub fn puck_center_px(puck: RECT) -> POINT {
    POINT {
        x: (puck.left + puck.right) / 2,
        y: (puck.top + puck.bottom) / 2,
    }
}

/// Centre of the radial wheel in physical pixels, placed inward from `corner` so the
/// full wheel + caption remain inside `work` (matching `mockups/wheel.png`).
pub fn wheel_center_px(corner: Corner, work: RECT, dpi: u32) -> POINT {
    let ix = dip_to_px(WHEEL_INSET_X_DIP, dpi);
    let ib = dip_to_px(WHEEL_INSET_BOTTOM_DIP, dpi);
    let it = dip_to_px(WHEEL_INSET_TOP_DIP, dpi);

    let work_w = (work.right - work.left).max(1);
    let work_h = (work.bottom - work.top).max(1);
    let clamp_x = ix.min(work_w / 2);
    let clamp_top = it.min(work_h / 2);
    let clamp_bot = ib.min(work_h / 2);

    let raw_x = match corner {
        Corner::TopLeft | Corner::BottomLeft => work.left + ix,
        Corner::TopRight | Corner::BottomRight => work.right - ix,
    };
    let raw_y = match corner {
        Corner::TopLeft | Corner::TopRight => work.top + it,
        Corner::BottomLeft | Corner::BottomRight => work.bottom - ib,
    };

    POINT {
        x: raw_x.clamp(work.left + clamp_x, work.right - clamp_x),
        y: raw_y.clamp(work.top + clamp_top, work.bottom - clamp_bot),
    }
}

/// Bounding rect for `wheel_hwnd` in physical pixels.
///
/// Covers the wheel (`R1_active`), caption (`makes ...`), drop shadow, and the
/// corner `puck` (with small padding) so cursor movement from puck to wheel stays
/// inside the layered window.
pub fn wheel_window_rect(wheel_center: POINT, puck: RECT, dpi: u32) -> RECT {
    let side = dip_to_px(WHEEL_SIDE_PAD_DIP, dpi);
    let top = dip_to_px(WHEEL_TOP_PAD_DIP, dpi);
    let bottom = dip_to_px(WHEEL_BOTTOM_PAD_DIP, dpi);
    let puck_pad = dip_to_px(8.0, dpi);

    RECT {
        left: (wheel_center.x - side).min(puck.left - puck_pad),
        top: (wheel_center.y - top).min(puck.top - puck_pad),
        right: (wheel_center.x + side).max(puck.right + puck_pad),
        bottom: (wheel_center.y + bottom).max(puck.bottom + puck_pad),
    }
}

/// Invisible drag catch zone around the puck, in physical pixels.
///
/// A square of half-side `CATCH_ZONE_PX` DIPs centred on the puck centre,
/// clipped to the work area. The window is only shown while a drag is in
/// progress, so it never blocks clicks at idle (Fix 2).
pub fn catch_rect(corner: Corner, work: RECT, dpi: u32) -> RECT {
    let puck = puck_rect(corner, work, dpi);
    let centre = puck_center_px(puck);
    let half = dip_to_px(CATCH_ZONE_PX, dpi);
    RECT {
        left: (centre.x - half).max(work.left),
        top: (centre.y - half).max(work.top),
        right: (centre.x + half).min(work.right),
        bottom: (centre.y + half).min(work.bottom),
    }
}

/// Radius of the ring a tile centre sits on, used to aim the wheel at the
/// drag entry point (Fix 3). Midpoint of the hub edge and resting outer edge.
const WHEEL_TILE_MID_DIP: f32 = (WHEEL_R0_DIP + WHEEL_R1_DIP) / 2.0;

/// Chooses `start_deg` so the wheel faces the drag entry point.
///
/// `entry_dx_dip`/`entry_dy_dip` are the entry point's offset from the wheel
/// centre in DIPs (screen space, y down). The returned start angle rotates the
/// whole wheel so that a tile centre lands on the ring point closest to the
/// entry point while staying `TILE_ENTRY_DISTANCE_PX` DIPs from it — i.e. the
/// nearest tile sits roughly 60-80 DIPs from where the drag came in. Tile
/// order is preserved and the rotation stays within half a sweep of
/// `base_start_deg`, so the mockup layout is kept whenever geometry allows.
pub fn aimed_wheel_start_deg(
    n: usize,
    entry_dx_dip: f32,
    entry_dy_dip: f32,
    base_start_deg: f32,
) -> f32 {
    if n == 0 {
        return base_start_deg;
    }
    let d = entry_dx_dip.hypot(entry_dy_dip);
    if d < 1.0 {
        return base_start_deg;
    }

    let r = WHEEL_TILE_MID_DIP;
    let target = TILE_ENTRY_DISTANCE_PX;
    // Point T on the ring with |T - E| = target:
    //   d² + r² - 2dr·cos(θT - θE) = target²
    let cos_delta = ((d * d + r * r - target * target) / (2.0 * d * r)).clamp(-1.0, 1.0);
    let delta = cos_delta.acos().to_degrees();
    let theta_e = entry_dy_dip.atan2(entry_dx_dip).to_degrees();
    let sweep = 360.0 / n as f32;

    // Both mirror solutions give the same entry distance; keep whichever
    // rotates the wheel least from the catalog default.
    let mut best_start = base_start_deg;
    let mut best_turn = f32::INFINITY;
    for sign in [1.0f32, -1.0] {
        let theta_star = theta_e + sign * delta;
        // Pick the tile index nearest the default layout, then solve for the
        // start angle that puts that tile on theta_star.
        let index = ((theta_star - base_start_deg) / sweep)
            .round()
            .rem_euclid(n as f32) as usize;
        let start = theta_star - index as f32 * sweep;
        let turn = (start - base_start_deg + 540.0).rem_euclid(360.0) - 180.0;
        if turn.abs() < best_turn {
            best_turn = turn.abs();
            best_start = start;
        }
    }
    best_start
}

/// Bounding rect for the click-through drag thumbnail window positioned down-left of `cursor`.
pub fn thumb_window_rect(cursor: POINT, dpi: u32) -> RECT {
    let left = cursor.x + dip_to_px(THUMB_OFFSET_X_DIP, dpi);
    let top = cursor.y + dip_to_px(THUMB_OFFSET_Y_DIP, dpi);
    RECT {
        left,
        top,
        right: left + dip_to_px(THUMB_WIN_W_DIP, dpi),
        bottom: top + dip_to_px(THUMB_WIN_H_DIP, dpi),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1920x1080 monitor with a 40 px taskbar at the bottom.
    const WORK_96: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    /// A monitor to the left of the primary, to exercise negative origins.
    const WORK_NEGATIVE_96: RECT = RECT {
        left: -1920,
        top: -100,
        right: 0,
        bottom: 940,
    };

    #[test]
    fn corner_default_is_bottom_right() {
        assert_eq!(Corner::default(), Corner::BottomRight);
    }

    #[test]
    fn corner_serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&Corner::BottomRight).unwrap(),
            "\"bottom_right\""
        );
        assert_eq!(
            serde_json::to_string(&Corner::TopLeft).unwrap(),
            "\"top_left\""
        );
        assert_eq!(
            serde_json::from_str::<Corner>("\"top_right\"").unwrap(),
            Corner::TopRight
        );
    }

    #[test]
    fn puck_rect_bottom_right_at_96_dpi() {
        assert_eq!(
            puck_rect(Corner::BottomRight, WORK_96, 96),
            RECT {
                left: 1830,
                top: 958,
                right: 1896,
                bottom: 1024,
            }
        );
    }

    #[test]
    fn puck_rect_bottom_left_at_96_dpi() {
        assert_eq!(
            puck_rect(Corner::BottomLeft, WORK_96, 96),
            RECT {
                left: 24,
                top: 958,
                right: 90,
                bottom: 1024,
            }
        );
    }

    #[test]
    fn puck_rect_top_right_at_96_dpi() {
        assert_eq!(
            puck_rect(Corner::TopRight, WORK_96, 96),
            RECT {
                left: 1830,
                top: 16,
                right: 1896,
                bottom: 82,
            }
        );
    }

    #[test]
    fn puck_rect_top_left_at_96_dpi() {
        assert_eq!(
            puck_rect(Corner::TopLeft, WORK_96, 96),
            RECT {
                left: 24,
                top: 16,
                right: 90,
                bottom: 82,
            }
        );
    }

    #[test]
    fn puck_rect_bottom_right_at_144_dpi() {
        assert_eq!(
            puck_rect(Corner::BottomRight, WORK_96, 144),
            RECT {
                left: 1785,
                top: 917,
                right: 1884,
                bottom: 1016,
            }
        );
    }

    #[test]
    fn puck_rect_bottom_left_at_144_dpi() {
        assert_eq!(
            puck_rect(Corner::BottomLeft, WORK_96, 144),
            RECT {
                left: 36,
                top: 917,
                right: 135,
                bottom: 1016,
            }
        );
    }

    #[test]
    fn puck_rect_top_right_at_144_dpi() {
        assert_eq!(
            puck_rect(Corner::TopRight, WORK_96, 144),
            RECT {
                left: 1785,
                top: 24,
                right: 1884,
                bottom: 123,
            }
        );
    }

    #[test]
    fn puck_rect_top_left_at_144_dpi() {
        assert_eq!(
            puck_rect(Corner::TopLeft, WORK_96, 144),
            RECT {
                left: 36,
                top: 24,
                right: 135,
                bottom: 123,
            }
        );
    }

    #[test]
    fn puck_is_exactly_66_dip_at_96_dpi() {
        for corner in [
            Corner::TopLeft,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::BottomRight,
        ] {
            let puck = puck_rect(corner, WORK_96, 96);
            assert_eq!(puck.right - puck.left, 66, "{corner:?} width");
            assert_eq!(puck.bottom - puck.top, 66, "{corner:?} height");
        }
    }

    #[test]
    fn puck_is_exactly_99_px_at_144_dpi() {
        for corner in [
            Corner::TopLeft,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::BottomRight,
        ] {
            let puck = puck_rect(corner, WORK_96, 144);
            assert_eq!(puck.right - puck.left, 99, "{corner:?} width");
            assert_eq!(puck.bottom - puck.top, 99, "{corner:?} height");
        }
    }

    #[test]
    fn puck_respects_work_area_insets_at_96_dpi() {
        let inset_x = dip_to_px(PUCK_INSET_X_DIP, 96);
        let inset_y = dip_to_px(PUCK_INSET_Y_DIP, 96);

        let bottom_right = puck_rect(Corner::BottomRight, WORK_96, 96);
        assert_eq!(bottom_right.right, WORK_96.right - inset_x);
        assert_eq!(bottom_right.bottom, WORK_96.bottom - inset_y);

        let bottom_left = puck_rect(Corner::BottomLeft, WORK_96, 96);
        assert_eq!(bottom_left.left, WORK_96.left + inset_x);
        assert_eq!(bottom_left.bottom, WORK_96.bottom - inset_y);

        let top_right = puck_rect(Corner::TopRight, WORK_96, 96);
        assert_eq!(top_right.right, WORK_96.right - inset_x);
        assert_eq!(top_right.top, WORK_96.top + inset_y);

        let top_left = puck_rect(Corner::TopLeft, WORK_96, 96);
        assert_eq!(top_left.left, WORK_96.left + inset_x);
        assert_eq!(top_left.top, WORK_96.top + inset_y);
    }

    #[test]
    fn puck_respects_work_area_insets_at_144_dpi() {
        let inset_x = dip_to_px(PUCK_INSET_X_DIP, 144);
        let inset_y = dip_to_px(PUCK_INSET_Y_DIP, 144);

        let bottom_right = puck_rect(Corner::BottomRight, WORK_96, 144);
        assert_eq!(bottom_right.right, WORK_96.right - inset_x);
        assert_eq!(bottom_right.bottom, WORK_96.bottom - inset_y);

        let bottom_left = puck_rect(Corner::BottomLeft, WORK_96, 144);
        assert_eq!(bottom_left.left, WORK_96.left + inset_x);
        assert_eq!(bottom_left.bottom, WORK_96.bottom - inset_y);

        let top_right = puck_rect(Corner::TopRight, WORK_96, 144);
        assert_eq!(top_right.right, WORK_96.right - inset_x);
        assert_eq!(top_right.top, WORK_96.top + inset_y);

        let top_left = puck_rect(Corner::TopLeft, WORK_96, 144);
        assert_eq!(top_left.left, WORK_96.left + inset_x);
        assert_eq!(top_left.top, WORK_96.top + inset_y);
    }

    #[test]
    fn puck_stays_inside_a_work_area_with_negative_origin() {
        for corner in [
            Corner::TopLeft,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::BottomRight,
        ] {
            let puck = puck_rect(corner, WORK_NEGATIVE_96, 96);
            assert!(puck.left >= WORK_NEGATIVE_96.left, "{corner:?} left");
            assert!(puck.top >= WORK_NEGATIVE_96.top, "{corner:?} top");
            assert!(puck.right <= WORK_NEGATIVE_96.right, "{corner:?} right");
            assert!(puck.bottom <= WORK_NEGATIVE_96.bottom, "{corner:?} bottom");
            assert_eq!(puck.right - puck.left, 66);
            assert_eq!(puck.bottom - puck.top, 66);
        }
    }

    #[test]
    fn puck_window_rect_adds_shadow_pad_at_96_dpi() {
        let puck = RECT {
            left: 1830,
            top: 958,
            right: 1896,
            bottom: 1024,
        };
        assert_eq!(
            puck_window_rect(puck, 96),
            RECT {
                left: 1810,
                top: 938,
                right: 1916,
                bottom: 1044,
            }
        );
    }

    #[test]
    fn puck_window_rect_adds_shadow_pad_at_144_dpi() {
        let puck = RECT {
            left: 1785,
            top: 917,
            right: 1884,
            bottom: 1016,
        };
        assert_eq!(
            puck_window_rect(puck, 144),
            RECT {
                left: 1755,
                top: 887,
                right: 1914,
                bottom: 1046,
            }
        );
    }

    #[test]
    fn puck_window_rect_is_larger_by_twice_the_pad() {
        let puck = puck_rect(Corner::BottomRight, WORK_96, 96);
        let window = puck_window_rect(puck, 96);
        assert_eq!(window.right - window.left, 66 + 2 * 20);
        assert_eq!(window.bottom - window.top, 66 + 2 * 20);

        let puck_144 = puck_rect(Corner::BottomRight, WORK_96, 144);
        let window_144 = puck_window_rect(puck_144, 144);
        assert_eq!(window_144.right - window_144.left, 99 + 2 * 30);
        assert_eq!(window_144.bottom - window_144.top, 99 + 2 * 30);
    }

    #[test]
    fn puck_center_is_midpoint_at_96_dpi() {
        let puck = puck_rect(Corner::BottomRight, WORK_96, 96);
        assert_eq!(puck_center_px(puck), POINT { x: 1863, y: 991 });

        let puck = puck_rect(Corner::TopLeft, WORK_96, 96);
        assert_eq!(puck_center_px(puck), POINT { x: 57, y: 49 });
    }

    #[test]
    fn puck_center_is_midpoint_at_144_dpi() {
        // 99 px is odd, so the midpoint truncates toward zero.
        let puck = puck_rect(Corner::BottomRight, WORK_96, 144);
        assert_eq!(puck_center_px(puck), POINT { x: 1834, y: 966 });

        let puck = puck_rect(Corner::TopLeft, WORK_96, 144);
        assert_eq!(puck_center_px(puck), POINT { x: 85, y: 73 });
    }

    #[test]
    fn puck_center_stays_fixed_when_shadow_padded() {
        let puck = puck_rect(Corner::BottomRight, WORK_96, 144);
        let window = puck_window_rect(puck, 144);
        assert_eq!(puck_center_px(puck), puck_center_px(window));
    }

    #[test]
    fn primary_work_area_is_a_real_rect() {
        let work = primary_work_area();
        assert!(work.right > work.left, "work area has no width: {work:?}");
        assert!(work.bottom > work.top, "work area has no height: {work:?}");
    }

    #[test]
    fn wheel_center_matches_mockup_insets_at_96_dpi() {
        // 1440x900 with 48px taskbar -> work = (0,0)-(1440,852) -> CX=1180, CY=598.
        let mockup_work = RECT {
            left: 0,
            top: 0,
            right: 1440,
            bottom: 852,
        };
        assert_eq!(
            wheel_center_px(Corner::BottomRight, mockup_work, 96),
            POINT { x: 1180, y: 598 }
        );
    }

    #[test]
    fn wheel_window_rect_covers_wheel_caption_and_puck() {
        let puck = puck_rect(Corner::BottomRight, WORK_96, 96);
        let wc = wheel_center_px(Corner::BottomRight, WORK_96, 96);
        let wr = wheel_window_rect(wc, puck, 96);
        assert!(wr.left <= wc.x - 214);
        assert!(wr.top <= wc.y - 280);
        assert!(wr.right >= puck.right);
        assert!(wr.bottom >= puck.bottom);
    }

    #[test]
    fn thumb_window_rect_sits_down_left_of_cursor() {
        let r = thumb_window_rect(POINT { x: 978, y: 540 }, 96);
        assert!(r.left < 978);
        assert!(r.top > 540);
        assert_eq!(r.right - r.left, 142);
        assert_eq!(r.bottom - r.top, 134);
    }

    #[test]
    fn catch_rect_is_centered_on_puck_and_clipped_to_work() {
        let r = catch_rect(Corner::BottomRight, WORK_96, 96);
        let puck = puck_rect(Corner::BottomRight, WORK_96, 96);
        let centre = puck_center_px(puck);
        assert_eq!(centre, POINT { x: 1863, y: 991 });
        // Half-side is 220 DIP = 220 px at 96 DPI, clipped at the work edges.
        assert_eq!(r.left, 1863 - 220);
        assert_eq!(r.top, 991 - 220);
        assert_eq!(r.right, WORK_96.right);
        assert_eq!(r.bottom, WORK_96.bottom);
        // Scales with DPI (the puck — and so the centre — moves with it).
        let r144 = catch_rect(Corner::BottomRight, WORK_96, 144);
        let centre144 = puck_center_px(puck_rect(Corner::BottomRight, WORK_96, 144));
        assert_eq!(r144.left, centre144.x - dip_to_px(CATCH_ZONE_PX, 144));
    }

    /// Distance from entry point E to the nearest tile centre under `start`.
    fn nearest_tile_distance(n: usize, start: f32, ex: f32, ey: f32) -> f32 {
        let sweep = 360.0 / n as f32;
        (0..n)
            .map(|i| {
                let a = (start + i as f32 * sweep).to_radians();
                let tx = WHEEL_TILE_MID_DIP * a.cos();
                let ty = WHEEL_TILE_MID_DIP * a.sin();
                (tx - ex).hypot(ty - ey)
            })
            .fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn aimed_start_places_nearest_tile_about_70_dip_from_entry() {
        // Entry from screen centre toward a bottom-right corner puck: the
        // catch-zone edge is roughly 205 DIPs from the wheel centre.
        for (ex, ey) in [(-205.0, 0.0), (0.0, -205.0), (-150.0, -150.0), (205.0, 0.0)] {
            let start = aimed_wheel_start_deg(8, ex, ey, -90.0);
            let dist = nearest_tile_distance(8, start, ex, ey);
            assert!(
                (55.0..=85.0).contains(&dist),
                "entry ({ex},{ey}) nearest tile {dist} DIP away, start {start}"
            );
        }
    }

    #[test]
    fn aimed_start_keeps_tile_order_and_bounds_rotation() {
        let start = aimed_wheel_start_deg(8, -205.0, 10.0, -90.0);
        // Rotation stays within half a sweep (22.5°) of the catalog default.
        let turn = (start + 90.0 + 540.0).rem_euclid(360.0) - 180.0;
        assert!(turn.abs() <= 22.6, "turn {turn}");
        // Degenerate entries fall back to the catalog angle.
        assert_eq!(aimed_wheel_start_deg(8, 0.0, 0.0, -90.0), -90.0);
        assert_eq!(aimed_wheel_start_deg(0, -205.0, 10.0, -90.0), -90.0);
    }

    #[test]
    fn sliver_and_entry_offsets_leave_6px_edge_and_offscreen_start() {
        let puck_br = puck_rect(Corner::BottomRight, WORK_96, 96);
        let tucked_br = offset_rect_x(puck_br, puck_sliver_offset_px(Corner::BottomRight, 96, 1.0));
        assert_eq!(WORK_96.right - tucked_br.left, 6);

        let puck_bl = puck_rect(Corner::BottomLeft, WORK_96, 96);
        let tucked_bl = offset_rect_x(puck_bl, puck_sliver_offset_px(Corner::BottomLeft, 96, 1.0));
        assert_eq!(tucked_bl.right - WORK_96.left, 6);

        let entry_br = offset_rect_x(puck_br, puck_entry_offset_px(Corner::BottomRight, 96, 1.0));
        assert_eq!(entry_br.left, WORK_96.right);
    }
}
