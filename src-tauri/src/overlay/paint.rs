//! Direct2D layered-window painter for the corner puck.
//!
//! Renders per-pixel premultiplied BGRA via `ID2D1DCRenderTarget` + `UpdateLayeredWindow`.
//! See SPEC.md §4 and §8.4, and `src-ref/d2.py`.

use std::ffi::c_void;

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget, ID2D1StrokeStyle,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::dpi::px_to_dip;
use crate::geometry::PUCK_SIZE_DIP;

/// Visual state of the corner puck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PuckState {
    Idle,
    Live,
    Error,
}

const SLATE: D2D1_COLOR_F = rgb(0x1A, 0x24, 0x21, 1.0);
const PUCK_BORDER: D2D1_COLOR_F = rgb(0x0F, 0x16, 0x14, 1.0);
const CHALK: D2D1_COLOR_F = rgb(0xEE, 0xE9, 0xDA, 1.0);
const YELLOW: D2D1_COLOR_F = rgb(0xF4, 0xD3, 0x5E, 1.0);
const YELLOW_RING: D2D1_COLOR_F = rgb(0xF4, 0xD3, 0x5E, 0.333);
const PINK_RING: D2D1_COLOR_F = rgb(0xF4, 0xA3, 0xA3, 0.85);

const fn rgb(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

fn vec2(x: f32, y: f32) -> windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
    // Helper unused directly; kept inline via field mutation below to avoid extra crate dep.
    let _ = (x, y);
    D2D1_ELLIPSE::default()
}

macro_rules! pt2 {
    ($x:expr, $y:expr) => {{
        let mut p = D2D1_ELLIPSE::default().point;
        p.X = $x;
        p.Y = $y;
        p
    }};
}

/// Reusable Direct2D resources for painting native overlay windows on the UI thread.
pub struct D2DPainter {
    factory: ID2D1Factory,
    dc_rt: ID2D1DCRenderTarget,
    round_cap: ID2D1StrokeStyle,
}

impl D2DPainter {
    /// Initializes the Direct2D factory, DC render target, and shared stroke styles.
    pub fn new() -> windows::core::Result<Self> {
        let _ = vec2(0.0, 0.0);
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

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 1.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            let round_cap = factory.CreateStrokeStyle(&stroke_props, None)?;

            Ok(Self {
                factory,
                dc_rt,
                round_cap,
            })
        }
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

                let cx = px_to_dip(w_px, dpi) / 2.0;
                let cy = px_to_dip(h_px, dpi) / 2.0;
                paint_puck(&self.dc_rt, &self.factory, &self.round_cap, state, cx, cy)?;

                self.dc_rt.EndDraw(None, None)?;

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
                Ok(())
            })();

            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);

            draw_res
        }
    }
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

        // 2. Optional live/error ring outside the puck circle.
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
        paint_mark(rt, factory, round_cap, cx, cy, 36.0)?;
    }

    Ok(())
}

/// Draws the 8-dash Chalk mark centered at `(cx, cy)` scaled to `size_dip` (36 DIP on the puck).
pub fn paint_mark(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    round_cap: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size_dip: f32,
) -> windows::core::Result<()> {
    let scale = size_dip / 32.0;
    let mark_r = 11.5 * scale;

    unsafe {
        let chalk_brush = rt.CreateSolidColorBrush(&CHALK, None)?;
        let yellow_brush = rt.CreateSolidColorBrush(&YELLOW, None)?;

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
            let brush = if is_yellow { &yellow_brush } else { &chalk_brush };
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
