//! Direct2D layered-window painter for the corner puck, radial wheel, and drag ghost.
//!
//! Renders per-pixel premultiplied BGRA via `ID2D1DCRenderTarget` + `UpdateLayeredWindow`.
//! See SPEC.md §4 and §8.4, and `src-ref/d2.py`.

use std::ffi::c_void;

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM,
    D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_GAMMA_2_2,
    D2D1_LINE_JOIN_ROUND, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1Brush, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteTextFormat, IDWriteTextLayout, IDWriteTextLayout1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use crate::catalog::Tile;
use crate::dpi::px_to_dip;
use crate::geometry::{
    PUCK_SIZE_DIP, WHEEL_GAP_DEG, WHEEL_R0_DIP, WHEEL_R1_ACTIVE_DIP, WHEEL_R1_DIP,
};
use crate::overlay::fonts::PrivateFonts;
use crate::ux_timing::{TILE_STAGGER_MS, WHEEL_COLLAPSE_MS, WHEEL_DROP_PULSE_MS, WHEEL_OPEN_MS};

/// Visual state of the corner puck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PuckState {
    Idle,
    Live,
    Error,
    /// Tucked into the screen edge so the 6 px sliver highlights yellow.
    Sliver,
}

const SLATE: D2D1_COLOR_F = rgb(0x1A, 0x24, 0x21, 1.0);
const BOARD: D2D1_COLOR_F = rgb(0x22, 0x30, 0x2C, 1.0);
const LINE: D2D1_COLOR_F = rgb(0x3A, 0x4A, 0x45, 1.0);
const PUCK_BORDER: D2D1_COLOR_F = rgb(0x0F, 0x16, 0x14, 1.0);
const CHALK: D2D1_COLOR_F = rgb(0xEE, 0xE9, 0xDA, 1.0);
const MUTED: D2D1_COLOR_F = rgb(0xAA, 0xB5, 0xAC, 1.0);
const YELLOW: D2D1_COLOR_F = rgb(0xF4, 0xD3, 0x5E, 1.0);
const YELLOW_RING: D2D1_COLOR_F = rgb(0xF4, 0xD3, 0x5E, 0.333);
const PINK_RING: D2D1_COLOR_F = rgb(0xF4, 0xA3, 0xA3, 0.85);

/// The wheel's dash guide on resting tiles: `stroke-dasharray: 7 5` divided by
/// the 1.2 DIP stroke (Direct2D dash lengths are multiples of stroke width).
const TILE_DASH_PATTERN: [f32; 2] = [7.0 / 1.2, 5.0 / 1.2];
/// The hub's inner ring: `stroke-dasharray: 10 4 3 4` at 1.4 DIP stroke.
const HUB_DASH_PATTERN: [f32; 4] = [10.0 / 1.4, 4.0 / 1.4, 3.0 / 1.4, 4.0 / 1.4];

/// Drag-ghost image rect inside the 142x134 DIP thumb window.
const THUMB_IMG_X: f32 = 16.0;
const THUMB_IMG_Y: f32 = 16.0;
const THUMB_IMG_W: f32 = 96.0;
const THUMB_IMG_H: f32 = 72.0;
/// Thumbnail rotation from SPEC.md §4 (`rotate(6deg)`).
const THUMB_ROTATION_DEG: f32 = 6.0;

const fn rgb(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

macro_rules! pt2 {
    ($x:expr, $y:expr) => {{
        let mut p = D2D1_ELLIPSE::default().point;
        p.X = $x;
        p.Y = $y;
        p
    }};
}

fn rect_f(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn rounded(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect_f(left, top, right, bottom),
        radiusX: radius,
        radiusY: radius,
    }
}

fn polar(cx: f32, cy: f32, r: f32, deg: f32) -> (f32, f32) {
    let rad = deg.to_radians();
    (cx + r * rad.cos(), cy + r * rad.sin())
}

/// Text formats for the wheel and drag ghost, bound to the private fonts.
pub struct WheelText {
    pub label_atkinson_19: IDWriteTextFormat,
    pub label_atkinson_17: IDWriteTextFormat,
    pub label_mono_20: IDWriteTextFormat,
    pub sub_mono_10: IDWriteTextFormat,
    pub caption_fraunces_21: IDWriteTextFormat,
    pub tag_mono_11: IDWriteTextFormat,
    pub badge_atkinson_16: IDWriteTextFormat,
}

impl WheelText {
    pub fn new(fonts: &PrivateFonts) -> windows::core::Result<Self> {
        let label_atkinson_19 = left_aligned(fonts.text_format(
            "Atkinson Hyperlegible",
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            19.0,
        )?)?;
        let label_atkinson_17 = left_aligned(fonts.text_format(
            "Atkinson Hyperlegible",
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            17.0,
        )?)?;
        let label_mono_20 = left_aligned(fonts.text_format(
            "Space Mono",
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            20.0,
        )?)?;
        let sub_mono_10 = left_aligned(fonts.text_format(
            "Space Mono",
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            10.0,
        )?)?;
        let caption_fraunces_21 = left_aligned(fonts.text_format(
            "Fraunces",
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_ITALIC,
            21.0,
        )?)?;
        let tag_mono_11 = left_aligned(fonts.text_format(
            "Space Mono",
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            11.0,
        )?)?;
        let badge_atkinson_16 = left_aligned(fonts.text_format(
            "Atkinson Hyperlegible",
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            16.0,
        )?)?;

        Ok(Self {
            label_atkinson_19,
            label_atkinson_17,
            label_mono_20,
            sub_mono_10,
            caption_fraunces_21,
            tag_mono_11,
            badge_atkinson_16,
        })
    }
}

fn left_aligned(format: IDWriteTextFormat) -> windows::core::Result<IDWriteTextFormat> {
    unsafe {
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
    }
    Ok(format)
}

/// Everything the wheel layer needs to draw one frame.
pub struct WheelPaint<'a> {
    pub tiles: &'a [Tile],
    pub hover: Option<usize>,
    pub start_deg: f32,
    pub caption: &'a str,
    /// Milliseconds since the open/close animation started; `None` when the
    /// wheel is settled (animations disabled or finished).
    pub anim_ms: Option<f32>,
    /// True while the wheel is collapsing after a drop or cancel.
    pub closing: bool,
    /// Tile index to pulse on Drop before collapsing; `None` on cancel/hover.
    pub drop_pulse: Option<usize>,
}

/// Hub/caption fade-in window on open, in ms.
const CHROME_FADE_MS: f32 = 120.0;

/// `color` with its alpha multiplied by `factor` (clamped to 0..=1).
fn faded(color: D2D1_COLOR_F, factor: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        a: (color.a * factor.clamp(0.0, 1.0)).clamp(0.0, 1.0),
        ..color
    }
}

/// Open-animation progress for tile `i`: 0..=1 with a smoothstep ease.
/// Keeps a smooth per-tile fan-out (~64 ms) while ensuring all `n` tiles reach
/// 1.0 inside `WHEEL_OPEN_MS` (160 ms).
fn tile_open_progress(anim_ms: f32, i: usize, n: usize) -> f32 {
    let total = WHEEL_OPEN_MS as f32;
    let tile_dur = (total * 0.42).max(1.0);
    let max_stagger = if n > 1 {
        ((total - tile_dur) / (n - 1) as f32).clamp(1.0, TILE_STAGGER_MS)
    } else {
        0.0
    };
    let raw = ((anim_ms - i as f32 * max_stagger) / tile_dur).clamp(0.0, 1.0);
    raw * raw * (3.0 - 2.0 * raw)
}

/// `(scale, alpha)` for one tile this frame. Open fans tiles out from 0.85
/// scale / 0 opacity; close pulses `drop_pulse` briefly then collapses over
/// `WHEEL_COLLAPSE_MS`.
fn tile_anim(
    anim_ms: Option<f32>,
    closing: bool,
    drop_pulse: Option<usize>,
    i: usize,
    n: usize,
) -> (f32, f32) {
    match anim_ms {
        None => (1.0, 1.0),
        Some(t) if closing => {
            if drop_pulse == Some(i) && t < WHEEL_DROP_PULSE_MS {
                let pulse = (t / WHEEL_DROP_PULSE_MS * std::f32::consts::PI).sin();
                return (1.0 + 0.06 * pulse, 1.0);
            }
            let collapse_start = if drop_pulse.is_some() {
                WHEEL_DROP_PULSE_MS * 0.45
            } else {
                0.0
            };
            let span = (WHEEL_COLLAPSE_MS as f32 - collapse_start).max(1.0);
            let p = 1.0 - ((t - collapse_start) / span).clamp(0.0, 1.0);
            (0.85 + 0.15 * p, p)
        }
        Some(t) => {
            let p = tile_open_progress(t, i, n);
            (0.85 + 0.15 * p, p)
        }
    }
}

/// Global fade for the hub, caption and shadow during animations.
fn chrome_alpha(anim_ms: Option<f32>, closing: bool) -> f32 {
    match anim_ms {
        None => 1.0,
        Some(t) if closing => 1.0 - (t / WHEEL_COLLAPSE_MS as f32).clamp(0.0, 1.0),
        Some(t) => (t / CHROME_FADE_MS).clamp(0.0, 1.0),
    }
}

/// Reusable Direct2D resources for painting native overlay windows on the UI thread.
pub struct D2DPainter {
    factory: ID2D1Factory,
    dc_rt: ID2D1DCRenderTarget,
    round_cap: ID2D1StrokeStyle,
    tile_dash: ID2D1StrokeStyle,
    hub_dash: ID2D1StrokeStyle,
}

impl D2DPainter {
    /// Initializes the Direct2D factory, DC render target, and shared stroke styles.
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let dc_rt = factory.CreateDCRenderTarget(&rt_props)?;

            let round_cap = create_dash_style(&factory, None)?;
            let tile_dash = create_dash_style(&factory, Some(&TILE_DASH_PATTERN))?;
            let hub_dash = create_dash_style(&factory, Some(&HUB_DASH_PATTERN))?;

            Ok(Self {
                factory,
                dc_rt,
                round_cap,
                tile_dash,
                hub_dash,
            })
        }
    }

    /// A base render-target interface for creating bitmaps outside a draw pass.
    pub fn render_target(&self) -> ID2D1RenderTarget {
        self.dc_rt
            .cast()
            .expect("ID2D1DCRenderTarget is an ID2D1RenderTarget")
    }

    /// Renders the puck into a premultiplied 32-bit DIB and commits it via `UpdateLayeredWindow`.
    pub fn paint_puck_window(
        &self,
        hwnd: HWND,
        win_rect: RECT,
        state: PuckState,
        dpi: u32,
    ) -> windows::core::Result<()> {
        let w_px = (win_rect.right - win_rect.left).max(1);
        let h_px = (win_rect.bottom - win_rect.top).max(1);
        let cx = px_to_dip(w_px, dpi) / 2.0;
        let cy = px_to_dip(h_px, dpi) / 2.0;

        self.render_layered(hwnd, win_rect, dpi, |rt| {
            paint_puck(rt, &self.factory, &self.round_cap, state, cx, cy)
        })
    }

    /// Renders the radial wheel, caption, hub, and drop shadow.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_wheel_window(
        &self,
        hwnd: HWND,
        win_rect: RECT,
        center_px: POINT,
        dpi: u32,
        text: &WheelText,
        fonts: &PrivateFonts,
        wheel: &WheelPaint<'_>,
    ) -> windows::core::Result<()> {
        let cx = px_to_dip(center_px.x - win_rect.left, dpi);
        let cy = px_to_dip(center_px.y - win_rect.top, dpi);

        self.render_layered(hwnd, win_rect, dpi, |rt| {
            paint_wheel(
                rt,
                &self.factory,
                &self.round_cap,
                &self.tile_dash,
                &self.hub_dash,
                text,
                fonts,
                wheel,
                cx,
                cy,
            )
        })
    }

    /// Renders the drag ghost: rotated thumbnail, filename tag, and yellow `+` badge.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_thumb_window(
        &self,
        hwnd: HWND,
        win_rect: RECT,
        dpi: u32,
        text: &WheelText,
        fonts: &PrivateFonts,
        thumb: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
        label: &str,
    ) -> windows::core::Result<()> {
        self.render_layered(hwnd, win_rect, dpi, |rt| {
            paint_thumb(
                rt,
                &self.factory,
                &self.round_cap,
                text,
                fonts,
                thumb,
                label,
            )
        })
    }

    /// Fills the whole window with a single colour. Used for the invisible
    /// drag catch zone, which must have alpha > 0 to receive OLE drops.
    pub fn paint_flat(
        &self,
        hwnd: HWND,
        win_rect: RECT,
        dpi: u32,
        color: D2D1_COLOR_F,
    ) -> windows::core::Result<()> {
        let w_dip = px_to_dip(win_rect.right - win_rect.left, dpi);
        let h_dip = px_to_dip(win_rect.bottom - win_rect.top, dpi);
        self.render_layered(hwnd, win_rect, dpi, |rt| {
            unsafe {
                let brush = rt.CreateSolidColorBrush(&color, None)?;
                rt.FillRectangle(&rect_f(0.0, 0.0, w_dip, h_dip), &brush);
            }
            Ok(())
        })
    }

    /// Shared DIB + `UpdateLayeredWindow` path for every layered overlay surface.
    fn render_layered<F>(
        &self,
        hwnd: HWND,
        win_rect: RECT,
        dpi: u32,
        draw: F,
    ) -> windows::core::Result<()>
    where
        F: FnOnce(&ID2D1RenderTarget) -> windows::core::Result<()>,
    {
        let w_px = (win_rect.right - win_rect.left).max(1);
        let h_px = (win_rect.bottom - win_rect.top).max(1);

        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return Err(windows::core::Error::from_win32());
            }
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.is_invalid() {
                ReleaseDC(None, screen_dc);
                return Err(windows::core::Error::from_win32());
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w_px,
                    biHeight: -h_px, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old_bmp = SelectObject(mem_dc, hbmp.into());

            let bind_rect = RECT {
                left: 0,
                top: 0,
                right: w_px,
                bottom: h_px,
            };
            let draw_res = (|| -> windows::core::Result<()> {
                self.dc_rt.BindDC(mem_dc, &bind_rect)?;
                self.dc_rt.SetDpi(dpi as f32, dpi as f32);
                self.dc_rt.BeginDraw();
                self.dc_rt.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));
                self.dc_rt
                    .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

                let painted = draw(&self.dc_rt);
                let ended = self.dc_rt.EndDraw(None, None).map(|_| ());
                painted.and(ended)
            })();

            #[cfg(test)]
            if draw_res.is_ok() {
                let len = (w_px * h_px * 4) as usize;
                let bgra = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
                test_frames::store(hwnd, w_px as u32, h_px as u32, bgra);
            }

            if draw_res.is_ok() {
                let pt_dst = POINT {
                    x: win_rect.left,
                    y: win_rect.top,
                };
                let size = SIZE { cx: w_px, cy: h_px };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };

                UpdateLayeredWindow(
                    hwnd,
                    Some(screen_dc),
                    Some(&pt_dst),
                    Some(&size),
                    Some(mem_dc),
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )?;
            }

            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);

            draw_res
        }
    }
}

fn create_dash_style(
    factory: &ID2D1Factory,
    dashes: Option<&[f32]>,
) -> windows::core::Result<ID2D1StrokeStyle> {
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 1.0,
        dashStyle: if dashes.is_some() {
            D2D1_DASH_STYLE_CUSTOM
        } else {
            D2D1_DASH_STYLE_SOLID
        },
        dashOffset: 0.0,
    };
    unsafe { factory.CreateStrokeStyle(&props, dashes) }
}

/// Draws the 66 DIP puck and its 8-dash Chalk mark centered at `(cx, cy)` in DIPs.
pub fn paint_puck(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    state: PuckState,
    cx: f32,
    cy: f32,
) -> windows::core::Result<()> {
    let radius = PUCK_SIZE_DIP / 2.0; // 33.0 DIP

    unsafe {
        // 1. Soft drop shadow (`0 8px 18px rgba(0,0,0,.45)` in d2.py, kept within padding).
        let shadow_cy = cy + 4.5;
        let shadow_r = radius + 13.0; // 46.0 DIP; 4.5 + 46.0 = 50.5 < 53.0
        let shadow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: rgb(0, 0, 0, 0.45),
            },
            D2D1_GRADIENT_STOP {
                position: 0.62,
                color: rgb(0, 0, 0, 0.34),
            },
            D2D1_GRADIENT_STOP {
                position: 0.78,
                color: rgb(0, 0, 0, 0.14),
            },
            D2D1_GRADIENT_STOP {
                position: 0.90,
                color: rgb(0, 0, 0, 0.04),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: rgb(0, 0, 0, 0.0),
            },
        ];
        let shadow_coll =
            rt.CreateGradientStopCollection(&shadow_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let shadow_brush = rt.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: pt2!(cx, shadow_cy),
                gradientOriginOffset: pt2!(0.0, 0.0),
                radiusX: shadow_r,
                radiusY: shadow_r,
            },
            None,
            &shadow_coll,
        )?;
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt2!(cx, shadow_cy),
                radiusX: shadow_r,
                radiusY: shadow_r,
            },
            &shadow_brush,
        );

        // 2. Optional live/error/sliver ring outside the puck circle.
        match state {
            PuckState::Idle => {}
            PuckState::Live => {
                let ring_brush = rt.CreateSolidColorBrush(&YELLOW_RING, None)?;
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: pt2!(cx, cy),
                        radiusX: radius + 1.5,
                        radiusY: radius + 1.5,
                    },
                    &ring_brush,
                    3.0,
                    None,
                );
            }
            PuckState::Sliver => {
                let ring_brush = rt.CreateSolidColorBrush(&YELLOW, None)?;
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: pt2!(cx, cy),
                        radiusX: radius + 0.5,
                        radiusY: radius + 0.5,
                    },
                    &ring_brush,
                    2.5,
                    None,
                );
            }
            PuckState::Error => {
                let ring_brush = rt.CreateSolidColorBrush(&PINK_RING, None)?;
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: pt2!(cx, cy),
                        radiusX: radius + 1.5,
                        radiusY: radius + 1.5,
                    },
                    &ring_brush,
                    3.0,
                    None,
                );
            }
        }

        // 3. Puck body fill (#1A2421).
        let slate_brush = rt.CreateSolidColorBrush(&SLATE, None)?;
        let body_ellipse = D2D1_ELLIPSE {
            point: pt2!(cx, cy),
            radiusX: radius - 0.5,
            radiusY: radius - 0.5,
        };
        rt.FillEllipse(&body_ellipse, &slate_brush);

        // 4. Inner top highlight + bottom inner shade.
        let inner_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: rgb(255, 255, 255, 0.08),
            },
            D2D1_GRADIENT_STOP {
                position: 0.07,
                color: rgb(255, 255, 255, 0.0),
            },
            D2D1_GRADIENT_STOP {
                position: 0.80,
                color: rgb(0, 0, 0, 0.0),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: rgb(0, 0, 0, 0.36),
            },
        ];
        let inner_coll =
            rt.CreateGradientStopCollection(&inner_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let inner_brush = rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: pt2!(cx, cy - radius + 0.5),
                endPoint: pt2!(cx, cy + radius - 0.5),
            },
            None,
            &inner_coll,
        )?;
        rt.FillEllipse(&body_ellipse, &inner_brush);

        // 5. 1px #0F1614 border.
        let border_brush = rt.CreateSolidColorBrush(&PUCK_BORDER, None)?;
        rt.DrawEllipse(&body_ellipse, &border_brush, 1.0, None);

        // 6. 8-dash Chalk mark (viewBox 32x32 scaled to 36x36 DIP, from src-ref/d2.py).
        paint_mark(rt, factory, round_cap, cx, cy, 36.0, 1.0)?;
    }

    Ok(())
}

/// Draws the 8-dash Chalk mark centered at `(cx, cy)` scaled to `size_dip` (36 DIP on the puck).
/// `opacity` multiplies every dash alpha (used by the wheel fan-in).
pub fn paint_mark(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size_dip: f32,
    opacity: f32,
) -> windows::core::Result<()> {
    let scale = size_dip / 32.0;
    let mark_r = 11.5 * scale;

    unsafe {
        let chalk_brush = rt.CreateSolidColorBrush(&faded(CHALK, opacity), None)?;
        let yellow_brush = rt.CreateSolidColorBrush(&faded(YELLOW, opacity), None)?;

        for k in 0..8 {
            let center_deg = -90.0 + 45.0 * (k as f32);
            let is_yellow = (center_deg - 180.0).abs() < 0.1;

            let a0 = (center_deg - 15.0).to_radians();
            let a1 = (center_deg + 15.0).to_radians();

            let x0 = cx + mark_r * a0.cos();
            let y0 = cy + mark_r * a0.sin();
            let x1 = cx + mark_r * a1.cos();
            let y1 = cy + mark_r * a1.sin();

            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(pt2!(x0, y0), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: pt2!(x1, y1),
                size: D2D_SIZE_F {
                    width: mark_r,
                    height: mark_r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;

            let stroke_w = if is_yellow { 3.6 * scale } else { 2.6 * scale };
            let brush = if is_yellow {
                &yellow_brush
            } else {
                &chalk_brush
            };
            rt.DrawGeometry(&path, brush, stroke_w, round_cap);
        }

        let dot_r = 2.4 * scale;
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt2!(cx, cy),
                radiusX: dot_r,
                radiusY: dot_r,
            },
            &chalk_brush,
        );
    }

    Ok(())
}

/// Draws the wheel, tiles, caption, underline and hub centered at `(cx, cy)` DIPs.
#[allow(clippy::too_many_arguments)]
fn paint_wheel(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    tile_dash: &ID2D1StrokeStyle,
    hub_dash: &ID2D1StrokeStyle,
    text: &WheelText,
    fonts: &PrivateFonts,
    wheel: &WheelPaint<'_>,
    cx: f32,
    cy: f32,
) -> windows::core::Result<()> {
    let n = wheel.tiles.len().max(1);
    let sweep = 360.0 / n as f32;
    let chrome = chrome_alpha(wheel.anim_ms, wheel.closing);

    unsafe {
        // Soft shadow disk behind the ring (d2.py `feDropShadow dy=10 stdDeviation=12`).
        paint_wheel_shadow(rt, cx, cy, chrome)?;

        for (i, tile) in wheel.tiles.iter().enumerate() {
            let active = wheel.hover == Some(i);
            let center_deg = wheel.start_deg + i as f32 * sweep;
            let half = sweep / 2.0 - WHEEL_GAP_DEG;
            let r1 = if active {
                WHEEL_R1_ACTIVE_DIP
            } else {
                WHEEL_R1_DIP
            };

            let geo = sector_geometry(
                factory,
                cx,
                cy,
                WHEEL_R0_DIP,
                r1,
                center_deg - half,
                center_deg + half,
            )?;

            let (scale, alpha) = tile_anim(wheel.anim_ms, wheel.closing, wheel.drop_pulse, i, n);
            // Scale each tile about its own radial midpoint while it fans out.
            if (scale - 1.0).abs() > 0.001 {
                let (tx, ty) = polar(cx, cy, (WHEEL_R0_DIP + WHEEL_R1_DIP) / 2.0, center_deg);
                rt.SetTransform(&Matrix3x2::scale_around(
                    scale,
                    scale,
                    Vector2 { X: tx, Y: ty },
                ));
            }

            let fill = solid(rt, faded(if active { YELLOW } else { BOARD }, alpha))?;
            rt.FillGeometry(&geo, &fill, None);

            let stroke = solid(rt, faded(if active { YELLOW } else { LINE }, alpha))?;
            rt.DrawGeometry(&geo, &stroke, 1.5, None);

            // Dashed chalk guide near the outer edge on resting tiles.
            if !active && tile.enabled {
                let arc = arc_geometry(
                    factory,
                    cx,
                    cy,
                    WHEEL_R1_DIP - 10.0,
                    center_deg - (sweep / 2.0 - 5.0),
                    center_deg + (sweep / 2.0 - 5.0),
                )?;
                let dash_brush =
                    rt.CreateSolidColorBrush(&faded(rgb(0xEE, 0xE9, 0xDA, 0.28), alpha), None)?;
                rt.DrawGeometry(&arc, &dash_brush, 1.2, tile_dash);
            }

            // Label + sublabel at the tile's radial midpoint.
            let label_r = (WHEEL_R0_DIP + WHEEL_R1_DIP) / 2.0 + if active { 4.0 } else { 0.0 };
            let (lx, ly) = polar(cx, cy, label_r, center_deg);

            let is_number = tile
                .label
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit());
            let label_format = if is_number {
                &text.label_mono_20
            } else if tile.label == "Compress" {
                &text.label_atkinson_17
            } else {
                &text.label_atkinson_19
            };
            // Muted tiles (Merge / Join with one file) fade their text.
            let fade = |c: D2D1_COLOR_F| {
                if tile.enabled {
                    c
                } else {
                    D2D1_COLOR_F { a: 0.32, ..c }
                }
            };
            let label_color = faded(fade(if active { SLATE } else { CHALK }), alpha);
            let sub_color = faded(fade(if active { SLATE } else { MUTED }), alpha);

            draw_text_rect(
                rt,
                fonts,
                tile.label,
                label_format,
                rect_f(lx - 75.0, ly - 13.0, lx + 75.0, ly + 11.0),
                label_color,
                0.0,
            )?;

            let sub_upper = tile.sub.to_uppercase();
            draw_text_rect(
                rt,
                fonts,
                &sub_upper,
                &text.sub_mono_10,
                rect_f(lx - 70.0, ly + 7.0, lx + 70.0, ly + 23.0),
                sub_color,
                1.0,
            )?;

            if (scale - 1.0).abs() > 0.001 {
                rt.SetTransform(&Matrix3x2::identity());
            }
        }

        // Hub: slate disc, 1px border, dashed inner ring, 8-dash mark.
        let hub_r = WHEEL_R0_DIP - 14.0;
        let hub = D2D1_ELLIPSE {
            point: pt2!(cx, cy),
            radiusX: hub_r,
            radiusY: hub_r,
        };
        let hub_brush = solid(rt, faded(SLATE, chrome))?;
        rt.FillEllipse(&hub, &hub_brush);
        let border = solid(rt, faded(PUCK_BORDER, chrome))?;
        rt.DrawEllipse(&hub, &border, 1.0, None);

        let ring_r = WHEEL_R0_DIP - 26.0;
        let ring_brush =
            rt.CreateSolidColorBrush(&faded(rgb(0xEE, 0xE9, 0xDA, 0.45), chrome), None)?;
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: pt2!(cx, cy),
                radiusX: ring_r,
                radiusY: ring_r,
            },
            &ring_brush,
            1.4,
            hub_dash,
        );

        paint_mark(rt, factory, round_cap, cx, cy, 60.0, chrome)?;

        // Caption: Fraunces italic 21 yellow + hand-drawn underline.
        let caption_top = cy - WHEEL_R1_DIP - 64.0;
        draw_text_rect(
            rt,
            fonts,
            wheel.caption,
            &text.caption_fraunces_21,
            rect_f(cx - 240.0, caption_top, cx + 240.0, caption_top + 28.0),
            faded(YELLOW, chrome),
            0.0,
        )?;

        paint_underline(rt, factory, round_cap, cx, cy, chrome)?;
    }

    Ok(())
}

fn paint_wheel_shadow(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    alpha: f32,
) -> windows::core::Result<()> {
    unsafe {
        let radius = WHEEL_R1_DIP + 30.0;
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: faded(rgb(0, 0, 0, 0.5), alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 0.72,
                color: faded(rgb(0, 0, 0, 0.46), alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 0.86,
                color: faded(rgb(0, 0, 0, 0.22), alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 0.95,
                color: faded(rgb(0, 0, 0, 0.06), alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: faded(rgb(0, 0, 0, 0.0), alpha),
            },
        ];
        let coll =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = rt.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: pt2!(cx, cy + 10.0),
                gradientOriginOffset: pt2!(0.0, 0.0),
                radiusX: radius,
                radiusY: radius,
            },
            None,
            &coll,
        )?;
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt2!(cx, cy + 10.0),
                radiusX: radius,
                radiusY: radius,
            },
            &brush,
        );
    }
    Ok(())
}

fn paint_underline(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    alpha: f32,
) -> windows::core::Result<()> {
    unsafe {
        let top = cy - WHEEL_R1_DIP - 30.0;
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(pt2!(cx - 94.0, top + 6.0), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt2!(cx - 58.0, top + 1.0),
            point2: pt2!(cx - 6.0, top + 7.0),
            point3: pt2!(cx + 22.0, top + 5.0),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt2!(cx + 50.0, top + 4.0),
            point2: pt2!(cx + 74.0, top + 2.5),
            point3: pt2!(cx + 94.0, top + 4.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;

        let brush = rt.CreateSolidColorBrush(&faded(rgb(0xF4, 0xD3, 0x5E, 0.8), alpha), None)?;
        rt.DrawGeometry(&path, &brush, 2.0, round_cap);
    }
    Ok(())
}

fn sector_geometry(
    factory: &ID2D1Factory,
    cx: f32,
    cy: f32,
    r0: f32,
    r1: f32,
    a0: f32,
    a1: f32,
) -> windows::core::Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
    let (x0, y0) = polar(cx, cy, r1, a0);
    let (x1, y1) = polar(cx, cy, r1, a1);
    let (x2, y2) = polar(cx, cy, r0, a1);
    let (x3, y3) = polar(cx, cy, r0, a0);

    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(pt2!(x0, y0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt2!(x1, y1),
            size: D2D_SIZE_F {
                width: r1,
                height: r1,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddLine(Vector2 { X: x2, Y: y2 });
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt2!(x3, y3),
            size: D2D_SIZE_F {
                width: r0,
                height: r0,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(path)
    }
}

fn arc_geometry(
    factory: &ID2D1Factory,
    cx: f32,
    cy: f32,
    r: f32,
    a0: f32,
    a1: f32,
) -> windows::core::Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
    let (x0, y0) = polar(cx, cy, r, a0);
    let (x1, y1) = polar(cx, cy, r, a1);

    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(pt2!(x0, y0), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt2!(x1, y1),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        Ok(path)
    }
}

fn solid(rt: &ID2D1RenderTarget, color: D2D1_COLOR_F) -> windows::core::Result<ID2D1Brush> {
    unsafe { rt.CreateSolidColorBrush(&color, None)?.cast() }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_rect(
    rt: &ID2D1RenderTarget,
    fonts: &PrivateFonts,
    value: &str,
    format: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    color: D2D1_COLOR_F,
    tracking: f32,
) -> windows::core::Result<()> {
    if value.is_empty() {
        return Ok(());
    }

    let utf16: Vec<u16> = value.encode_utf16().collect();
    unsafe {
        let layout: IDWriteTextLayout = fonts.factory.CreateTextLayout(
            &utf16,
            format,
            (rect.right - rect.left).max(1.0),
            (rect.bottom - rect.top).max(1.0),
        )?;
        if tracking > 0.0
            && let Ok(layout1) = layout.cast::<IDWriteTextLayout1>()
        {
            let _ = layout1.SetCharacterSpacing(
                0.0,
                tracking,
                0.0,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: u32::MAX,
                },
            );
        }
        let brush = rt.CreateSolidColorBrush(&color, None)?;
        rt.DrawTextLayout(
            Vector2 {
                X: rect.left,
                Y: rect.top,
            },
            &layout,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
    }
    Ok(())
}

fn layout_width(layout: &IDWriteTextLayout) -> f32 {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    unsafe {
        let _ = layout.GetMetrics(&mut metrics);
    }
    metrics.width
}

fn draw_thumb(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    text: &WheelText,
    fonts: &PrivateFonts,
    thumb: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
    label: &str,
) -> windows::core::Result<()> {
    let img_left = THUMB_IMG_X;
    let img_top = THUMB_IMG_Y;
    let img_right = img_left + THUMB_IMG_W;
    let img_bottom = img_top + THUMB_IMG_H;
    let center = Vector2 {
        X: (img_left + img_right) / 2.0,
        Y: (img_top + img_bottom) / 2.0,
    };

    unsafe {
        rt.SetTransform(&Matrix3x2::rotation_around(
            THUMB_ROTATION_DEG.to_radians(),
            center,
        ));

        // Drop shadow behind the tilted card.
        let shadow = solid(rt, rgb(0, 0, 0, 0.45))?;
        let shadow_rr = rounded(img_left, img_top + 10.0, img_right, img_bottom + 10.0, 8.0);
        rt.FillRoundedRectangle(&shadow_rr, &shadow);

        let card = rounded(img_left, img_top, img_right, img_bottom, 8.0);
        if let Some(bitmap) = thumb {
            let brush: ID2D1Brush = rt.CreateBitmapBrush(bitmap, None, None)?.cast()?;
            let size = bitmap.GetSize();
            let sx = THUMB_IMG_W / size.width.max(1.0);
            let sy = THUMB_IMG_H / size.height.max(1.0);
            brush.SetTransform(
                &(Matrix3x2::scale(sx, sy) * Matrix3x2::translation(img_left, img_top)),
            );
            rt.FillRoundedRectangle(&card, &brush);
        } else {
            let fill = solid(rt, BOARD)?;
            rt.FillRoundedRectangle(&card, &fill);
            let icon = solid(rt, LINE)?;
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt2!(img_left + 30.0, img_top + 26.0),
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                &icon,
                2.0,
                None,
            );
        }

        let border = solid(rt, CHALK)?;
        rt.DrawRoundedRectangle(&card, &border, 3.0, None);

        rt.SetTransform(&Matrix3x2::identity());

        // Yellow `+` badge overlapping the top-right corner.
        let badge_brush = solid(rt, YELLOW)?;
        let badge = D2D1_ELLIPSE {
            point: pt2!(111.0, 17.0),
            radiusX: 11.0,
            radiusY: 11.0,
        };
        rt.FillEllipse(&badge, &badge_brush);
        let badge_ring = solid(rt, PUCK_BORDER)?;
        rt.DrawEllipse(&badge, &badge_ring, 1.5, None);
        draw_text_rect(
            rt,
            fonts,
            "+",
            &text.badge_atkinson_16,
            rect_f(100.0, 5.0, 122.0, 29.0),
            SLATE,
            0.0,
        )?;

        // Filename tag (axis-aligned, below the tilted card).
        let tag_top = img_bottom + 8.0; // 96 DIP
        let tag_text = truncate_label(label);
        let utf16: Vec<u16> = tag_text.encode_utf16().collect();
        let layout: IDWriteTextLayout =
            fonts
                .factory
                .CreateTextLayout(&utf16, &text.tag_mono_11, 118.0, 17.0)?;
        let tag_w = (layout_width(&layout) + 14.0).clamp(36.0, 132.0);
        let tag = rounded(12.0, tag_top, 12.0 + tag_w, tag_top + 19.0, 5.0);
        let tag_fill = solid(rt, SLATE)?;
        rt.FillRoundedRectangle(&tag, &tag_fill);
        let tag_line = solid(rt, LINE)?;
        rt.DrawRoundedRectangle(&tag, &tag_line, 1.0, None);

        draw_text_rect(
            rt,
            fonts,
            &tag_text,
            &text.tag_mono_11,
            rect_f(12.0, tag_top + 1.0, 12.0 + tag_w, tag_top + 19.0),
            CHALK,
            0.0,
        )?;

        let _ = (factory, round_cap);
    }

    Ok(())
}

fn truncate_label(label: &str) -> String {
    const MAX_CHARS: usize = 22;
    if label.chars().count() <= MAX_CHARS {
        return label.to_string();
    }
    let mut out: String = label.chars().take(MAX_CHARS - 1).collect();
    out.push('…');
    out
}

#[allow(clippy::too_many_arguments)]
fn paint_thumb(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    text: &WheelText,
    fonts: &PrivateFonts,
    thumb: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
    label: &str,
) -> windows::core::Result<()> {
    draw_thumb(rt, factory, round_cap, text, fonts, thumb, label)
}

/// Test hook: the last frame painted for each window, so screenshots of
/// layered windows work where the screen can't be captured (Wine).
#[cfg(test)]
pub mod test_frames {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use windows::Win32::Foundation::HWND;

    type Frame = (u32, u32, Vec<u8>);
    static FRAMES: Mutex<Option<HashMap<isize, Frame>>> = Mutex::new(None);

    pub fn store(hwnd: HWND, w: u32, h: u32, bgra: Vec<u8>) {
        if let Ok(mut f) = FRAMES.lock() {
            f.get_or_insert_with(HashMap::new)
                .insert(hwnd.0 as isize, (w, h, bgra));
        }
    }

    /// Premultiplied BGRA of the last paint of `hwnd`, as straight RGBA.
    pub fn take_rgba(hwnd: HWND) -> Option<Frame> {
        let (w, h, bgra) = FRAMES.lock().ok()?.as_mut()?.remove(&(hwnd.0 as isize))?;
        let mut rgba = Vec::with_capacity(bgra.len());
        for px in bgra.as_chunks::<4>().0 {
            let a = px[3];
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                }
            };
            rgba.extend_from_slice(&[un(px[2]), un(px[1]), un(px[0]), a]);
        }
        Some((w, h, rgba))
    }
}
