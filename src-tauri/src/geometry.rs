//! Puck geometry and primary work-area lookup.
//!
//! All layout constants are in DIPs; rects returned by `puck_rect` and
//! `puck_window_rect` are in physical pixels for the given DPI. See SPEC.md
//! §8.1.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};

use crate::dpi::dip_to_px;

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

/// Centre of `puck` in physical pixels.
#[allow(dead_code)]
pub fn puck_center_px(puck: RECT) -> POINT {
    POINT {
        x: (puck.left + puck.right) / 2,
        y: (puck.top + puck.bottom) / 2,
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
}
