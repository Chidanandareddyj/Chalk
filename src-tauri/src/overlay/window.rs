//! Native layered HWNDs for the corner puck (and wheel in Phase 2).
//!
//! Created once on the UI thread at startup, hidden/repositioned without activation.
//! See SPEC.md §3, §8.1, and §16.

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW, PostMessageW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CREATESTRUCTW, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE, SPI_SETWORKAREA,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_SHOWNOACTIVATE, WM_APP,
    WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCCREATE,
    WM_NCDESTROY, WM_SETTINGCHANGE, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::dpi::{primary_monitor_dpi, window_dpi};
use crate::geometry::{primary_work_area, puck_rect, puck_window_rect, Corner};
use crate::overlay::paint::{D2DPainter, PuckState};

const PUCK_CLASS_NAME: windows::core::PCWSTR = w!("ChalkPuckWindow");
const WM_CHALK_SET_PUCK: u32 = WM_APP + 1;
const WM_CHALK_SET_CORNER: u32 = WM_APP + 2;

static CLASS_REGISTERED: OnceLock<Result<(), windows::core::Error>> = OnceLock::new();

struct PuckInner {
    corner: Corner,
    state: PuckState,
    dpi: u32,
    win_rect: RECT,
    painter: D2DPainter,
}

impl PuckInner {
    fn relayout_and_paint(&mut self, hwnd: HWND, new_dpi: u32) {
        let dpi = if new_dpi == 0 { 96 } else { new_dpi };
        let work = primary_work_area();
        let puck = puck_rect(self.corner, work, dpi);
        let win = puck_window_rect(puck, dpi);

        self.dpi = dpi;
        self.win_rect = win;

        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                win.left,
                win.top,
                win.right - win.left,
                win.bottom - win.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }

        if let Err(err) = self.painter.paint_puck_window(hwnd, win, self.state, dpi) {
            eprintln!("chalk: failed to paint puck: {err}");
        }
    }

    fn repaint(&self, hwnd: HWND) {
        if let Err(err) = self
            .painter
            .paint_puck_window(hwnd, self.win_rect, self.state, self.dpi)
        {
            eprintln!("chalk: failed to repaint puck: {err}");
        }
    }
}

/// Handle to the native overlay windows managed by the UI thread.
pub struct Overlay {
    puck_hwnd: isize,
}

unsafe impl Send for Overlay {}
unsafe impl Sync for Overlay {}

impl Overlay {
    /// Creates the native layered puck window on the UI thread and shows it without activating.
    pub fn create(corner: Corner) -> windows::core::Result<Self> {
        unsafe {
            // Tauri/Tao already initializes OLE on the main thread; ignore RPC_E_CHANGED_MODE.
            let _ = OleInitialize(None);
        }

        register_puck_class()?;

        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let puck = puck_rect(corner, work, dpi);
        let win = puck_window_rect(puck, dpi);

        let painter = D2DPainter::new()?;
        let inner = Box::new(PuckInner {
            corner,
            state: PuckState::Idle,
            dpi,
            win_rect: win,
            painter,
        });
        let raw_inner = Box::into_raw(inner);

        let hinstance = unsafe { GetModuleHandleW(None)? };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                PUCK_CLASS_NAME,
                w!("Chalk Puck"),
                WS_POPUP,
                win.left,
                win.top,
                win.right - win.left,
                win.bottom - win.top,
                None,
                None,
                Some(hinstance.into()),
                Some(raw_inner.cast::<c_void>()),
            )
        };

        let hwnd = match hwnd {
            Ok(h) => h,
            Err(err) => {
                // Reclaim allocation if CreateWindowExW failed before WM_NCCREATE.
                unsafe {
                    drop(Box::from_raw(raw_inner));
                }
                return Err(err);
            }
        };

        // Re-query the actual window DPI once created on the target monitor.
        let actual_dpi = window_dpi(hwnd);
        if actual_dpi != dpi {
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner_ref) = ptr.as_mut() {
                    inner_ref.relayout_and_paint(hwnd, actual_dpi);
                }
            }
        } else {
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PuckInner;
                if let Some(inner_ref) = ptr.as_ref() {
                    inner_ref.painter.paint_puck_window(
                        hwnd,
                        inner_ref.win_rect,
                        inner_ref.state,
                        inner_ref.dpi,
                    )?;
                }
            }
        }

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }

        Ok(Self {
            puck_hwnd: hwnd.0 as isize,
        })
    }

    /// Returns the raw puck HWND.
    pub fn puck_hwnd(&self) -> HWND {
        HWND(self.puck_hwnd as *mut c_void)
    }

    /// Updates the puck visual state (`Idle`, `Live`, `Error`).
    #[allow(dead_code)]
    pub fn set_puck(&self, state: PuckState) {
        let code = match state {
            PuckState::Idle => 0usize,
            PuckState::Live => 1usize,
            PuckState::Error => 2usize,
        };
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd()),
                WM_CHALK_SET_PUCK,
                WPARAM(code),
                LPARAM(0),
            );
        }
    }

    /// Moves the puck to a different corner of the primary monitor work area.
    #[allow(dead_code)]
    pub fn set_corner(&self, corner: Corner) {
        let code = match corner {
            Corner::TopLeft => 0usize,
            Corner::TopRight => 1usize,
            Corner::BottomLeft => 2usize,
            Corner::BottomRight => 3usize,
        };
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd()),
                WM_CHALK_SET_CORNER,
                WPARAM(code),
                LPARAM(0),
            );
        }
    }

    /// Destroys the native overlay windows. Call from the UI thread on shutdown.
    pub fn destroy_all(&self) {
        let hwnd = self.puck_hwnd();
        if !hwnd.is_invalid() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn register_puck_class() -> windows::core::Result<()> {
    let res = CLASS_REGISTERED.get_or_init(|| unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(puck_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance.into(),
            hIcon: Default::default(),
            hCursor: cursor,
            hbrBackground: Default::default(),
            lpszMenuName: windows::core::PCWSTR::null(),
            lpszClassName: PUCK_CLASS_NAME,
            hIconSm: Default::default(),
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(windows::core::Error::from_win32());
        }
        Ok(())
    });
    res.clone()
}

unsafe extern "system" fn puck_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_NCCREATE => {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.relayout_and_paint(hwnd, new_dpi);
                }
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    let dpi = primary_monitor_dpi();
                    inner.relayout_and_paint(hwnd, dpi);
                }
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                if wparam.0 == SPI_SETWORKAREA.0 as usize {
                    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                    if let Some(inner) = ptr.as_mut() {
                        let dpi = primary_monitor_dpi();
                        inner.relayout_and_paint(hwnd, dpi);
                    }
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CHALK_SET_PUCK => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    let next = match wparam.0 {
                        1 => PuckState::Live,
                        2 => PuckState::Error,
                        _ => PuckState::Idle,
                    };
                    if inner.state != next {
                        inner.state = next;
                        inner.repaint(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_CHALK_SET_CORNER => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    let next = match wparam.0 {
                        0 => Corner::TopLeft,
                        1 => Corner::TopRight,
                        2 => Corner::BottomLeft,
                        _ => Corner::BottomRight,
                    };
                    if inner.corner != next {
                        inner.corner = next;
                        let dpi = primary_monitor_dpi();
                        inner.relayout_and_paint(hwnd, dpi);
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut PuckInner;
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SendMessageW};

    #[test]
    fn puck_repositions_and_resizes_on_dpi_and_display_change() {
        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let hwnd = overlay.puck_hwnd();

        // Simulate 150% DPI (144 DPI) via in-process WM_DPICHANGED.
        let suggested = RECT {
            left: 0,
            top: 0,
            right: 159,
            bottom: 159,
        };
        unsafe {
            SendMessageW(
                hwnd,
                WM_DPICHANGED,
                Some(WPARAM((144 << 16) | 144)),
                Some(LPARAM(std::ptr::from_ref(&suggested) as isize)),
            );
        }

        let work = primary_work_area();
        let expected_144 = puck_window_rect(puck_rect(Corner::BottomRight, work, 144), 144);
        let mut actual_144 = RECT::default();
        unsafe {
            GetWindowRect(hwnd, &mut actual_144).expect("GetWindowRect 144");
        }
        assert_eq!(actual_144, expected_144);
        assert_eq!(actual_144.right - actual_144.left, 159);
        assert_eq!(actual_144.bottom - actual_144.top, 159);

        // Simulate display change back to the primary monitor's current DPI.
        unsafe {
            SendMessageW(hwnd, WM_DISPLAYCHANGE, Some(WPARAM(32)), Some(LPARAM(0)));
        }
        let dpi = primary_monitor_dpi();
        let expected_cur = puck_window_rect(puck_rect(Corner::BottomRight, work, dpi), dpi);
        let mut actual_cur = RECT::default();
        unsafe {
            GetWindowRect(hwnd, &mut actual_cur).expect("GetWindowRect current");
        }
        assert_eq!(actual_cur, expected_cur);

        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
