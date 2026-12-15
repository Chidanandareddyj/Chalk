//! Native layered HWNDs for the corner puck, radial wheel, and drag thumbnail.
//!
//! Created once on the UI thread at startup, hidden/repositioned without activation.
//! See SPEC.md §3, §8.1, and §16.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{D2D1_BITMAP_PROPERTIES, ID2D1Bitmap};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GWLP_USERDATA, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW,
    KillTimer, LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassExW, SM_CXDRAG, SM_CYDRAG,
    SPI_GETCLIENTAREAANIMATION, SPI_SETCLIENTAREAANIMATION, SPI_SETWORKAREA, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, WM_APP, WM_CLOSE,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_INPUT, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::catalog::{self, ActionId, Tile};
use crate::dpi::{dip_to_px, primary_monitor_dpi, px_to_dip, window_dpi};
use crate::geometry::{
    Corner, WHEEL_R0_DIP, WHEEL_R1_DIP, aimed_wheel_start_deg, catch_rect, offset_rect_x,
    primary_work_area, puck_entry_offset_px, puck_rect, puck_sliver_offset_px, puck_window_rect,
    thumb_window_rect, wheel_center_px, wheel_window_rect,
};
use crate::overlay::drop_target::DropTarget;
use crate::overlay::fonts::{PrivateFonts, load_private_fonts};
use crate::overlay::hit::select_tile;
use crate::overlay::motion::PuckMotion;
use crate::overlay::paint::{D2DPainter, PuckState, WheelPaint, WheelText};
use crate::overlay::thumb::{ThumbPixels, decode_thumbnail_pixels};
use crate::ux_timing::{TILE_HYSTERESIS_DEG, WHEEL_COLLAPSE_MS, WHEEL_OPEN_MS};

const PUCK_CLASS_NAME: PCWSTR = w!("ChalkPuckWindow");
const OVERLAY_CLASS_NAME: PCWSTR = w!("ChalkOverlayWindow");
const WM_CHALK_SET_PUCK: u32 = WM_APP + 1;
const WM_CHALK_SET_CORNER: u32 = WM_APP + 2;
const WM_CHALK_THUMB_READY: u32 = WM_APP + 3;
const WM_CHALK_SET_VISIBLE: u32 = WM_APP + 4;
/// Posted by a second Chalk process (or the tray) to ask the running
/// instance to show its idle hint card.
const WM_CHALK_SHOW_HINT: u32 = WM_APP + 5;
/// Posted by the puck's raw-input handler when a drag should arm the catch zone.
const WM_CHALK_CATCH_ARM: u32 = WM_APP + 6;
/// Posted when the mouse button is released; disarms the catch zone.
const WM_CHALK_CATCH_DISARM: u32 = WM_APP + 7;
/// `wparam` = on/off: idle auto-hide of the puck (Fix 3 app hook).
const WM_CHALK_SET_AUTO_HIDE: u32 = WM_APP + 8;
/// `wparam` = hidden/shown by the user (Fix 3 app hook).
const WM_CHALK_SET_USER_HIDDEN: u32 = WM_APP + 9;
/// App hook: play the welcome slide-in + double yellow-ring pulse.
const WM_CHALK_PLAY_WELCOME: u32 = WM_APP + 10;
/// Deferred OLE `DragLeave`: queued so moving between `catch_hwnd`,
/// `wheel_hwnd`, and `puck_hwnd` does not destroy the active wheel session.
const WM_CHALK_DRAG_LEAVE: u32 = WM_APP + 11;
/// Frame tick posted by the `DwmFlush` vsync ticker while the wheel animates.
const WM_CHALK_ANIM_TICK: u32 = WM_APP + 12;
/// Frame tick posted by the `DwmFlush` vsync ticker while the puck slides/pulses.
const WM_CHALK_PUCK_ANIM_TICK: u32 = WM_APP + 13;
/// Syncs whether the wheel/catch layers accept OLE drops (`visible && !user_hidden`).
const WM_CHALK_SET_ACCEPTS_DROPS: u32 = WM_APP + 14;

/// Timer ids. Only the 1 Hz idle countdown uses `SetTimer` (when auto-hide is enabled);
/// visual animations are paced at display refresh via `DwmFlush`.
const PUCK_AUTOHIDE_TIMER: usize = 2;
const PUCK_AUTOHIDE_FRAME_MS: u32 = 1000;
const WM_MOUSELEAVE: u32 = 0x02A3;

// ---------------------------------------------------------------------------
// Raw input (mouse) via user32, declared by hand: the `windows` crate feature
// `Win32_Devices_HumanInterfaceDevice` is not enabled in Cargo.toml and this
// module may not change it. These are the plain Win32 signatures.
// ---------------------------------------------------------------------------

const RID_INPUT: u32 = 0x1000_0003;
const RIDEV_INPUTSINK: u32 = 0x0000_0100;
const RIDEV_REMOVE: u32 = 0x0000_0001;
const RI_MOUSE_LEFT_BUTTON_DOWN: u16 = 0x0001;
const RI_MOUSE_LEFT_BUTTON_UP: u16 = 0x0002;
const RAWINPUT_MOUSE: u32 = 0;

#[repr(C)]
struct RawInputDevice {
    usage_page: u16,
    usage: u16,
    flags: u32,
    target: *mut c_void,
}

#[repr(C)]
struct RawInputHeader {
    r#type: u32,
    size: u32,
    device: *mut c_void,
    wparam: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawMouse {
    us_flags: u16,
    us_button_flags: u16,
    us_button_data: u16,
    _pad: u16,
    ul_raw_buttons: u32,
    l_last_x: i32,
    l_last_y: i32,
    ul_extra_information: usize,
}

unsafe extern "system" {
    fn RegisterRawInputDevices(devices: *const RawInputDevice, count: u32, size: u32) -> i32;
    fn GetRawInputData(
        raw_input: *mut c_void,
        command: u32,
        data: *mut c_void,
        size: *mut u32,
        header_size: u32,
    ) -> u32;
}

/// Registers `hwnd` as a raw-input sink for the mouse. With `RIDEV_INPUTSINK`
/// the window receives `WM_INPUT` for all mouse input even while another app
/// is foreground — event-driven, no `WH_MOUSE_LL`, no idle polling (Fix 2).
fn register_mouse_sink(hwnd: HWND) {
    let device = RawInputDevice {
        usage_page: 0x01, // generic desktop
        usage: 0x02,      // mouse
        flags: RIDEV_INPUTSINK,
        target: hwnd.0,
    };
    let ok = unsafe {
        RegisterRawInputDevices(
            std::ptr::from_ref(&device),
            1,
            std::mem::size_of::<RawInputDevice>() as u32,
        )
    };
    if ok == 0 {
        eprintln!("chalk: RegisterRawInputDevices failed; catch zone disabled");
    }
}

fn unregister_mouse_sink(hwnd: HWND) {
    let device = RawInputDevice {
        usage_page: 0x01,
        usage: 0x02,
        flags: RIDEV_REMOVE,
        target: hwnd.0,
    };
    unsafe {
        let _ = RegisterRawInputDevices(
            std::ptr::from_ref(&device),
            1,
            std::mem::size_of::<RawInputDevice>() as u32,
        );
    }
}

/// Parses a `WM_INPUT` `lparam` (HRAWINPUT). Returns `Some` with the mouse
/// button-transition flags and movement deltas for mouse input.
fn raw_mouse(lparam: LPARAM) -> Option<RawMouse> {
    // RAWINPUT = header (24 bytes on x64) + union; mouse is the first member.
    // The buffer must be 8-byte aligned: RawInputHeader/RawMouse contain
    // pointers and usize, and a u8 array only guarantees align 1.
    let mut buf = [0u64; 16];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let base = buf.as_mut_ptr().cast::<u8>();
    let got = unsafe {
        GetRawInputData(
            lparam.0 as *mut c_void,
            RID_INPUT,
            base.cast::<c_void>(),
            &mut size,
            std::mem::size_of::<RawInputHeader>() as u32,
        )
    };
    if got == u32::MAX || got < std::mem::size_of::<RawInputHeader>() as u32 {
        return None;
    }
    let header = unsafe { &*(base as *const RawInputHeader) };
    if header.r#type != RAWINPUT_MOUSE {
        return None;
    }
    let mouse_ptr = unsafe { base.add(std::mem::size_of::<RawInputHeader>()) };
    Some(unsafe { *(mouse_ptr as *const RawMouse) })
}

/// True while a wheel session is open; auto-hide must not fire mid-drag.
static DRAG_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Query the Windows "Show animations" user setting (`SPI_GETCLIENTAREAANIMATION`).
fn query_windows_animations() -> bool {
    let mut flag = 0i32;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut flag).cast()),
            Default::default(),
        );
    }
    flag != 0
}

/// Paces animations at the display's refresh rate via `DwmFlush()` on a
/// transient worker thread that only runs while an animation is in flight.
#[derive(Default)]
struct VsyncTicker {
    active: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl VsyncTicker {
    fn start(&mut self, hwnd: HWND, msg: u32) {
        if self.active.load(Ordering::Acquire) {
            return;
        }
        if let Some(handle) = self.handle.take()
            && handle.is_finished()
        {
            let _ = handle.join();
        }
        let active = Arc::new(AtomicBool::new(true));
        self.active = Arc::clone(&active);
        let raw_hwnd = hwnd.0 as isize;
        self.handle = Some(std::thread::spawn(move || {
            while active.load(Ordering::Acquire) {
                let flushed = unsafe { DwmFlush() }.is_ok();
                if !flushed {
                    std::thread::sleep(Duration::from_millis(16));
                }
                if !active.load(Ordering::Acquire) {
                    break;
                }
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(raw_hwnd as *mut c_void)),
                        msg,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }));
    }

    fn stop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

impl Drop for VsyncTicker {
    fn drop(&mut self) {
        self.stop();
    }
}

type PuckClickHandler = Box<dyn Fn() + Send + Sync>;

/// Called on the UI thread when the puck is clicked (press and release on the
/// puck, no drag). Set once at startup. The drag path never touches this.
static PUCK_CLICK_HANDLER: OnceLock<PuckClickHandler> = OnceLock::new();

pub fn set_puck_click_handler(handler: impl Fn() + Send + Sync + 'static) {
    let _ = PUCK_CLICK_HANDLER.set(Box::new(handler));
}

fn fire_puck_click() {
    if let Some(handler) = PUCK_CLICK_HANDLER.get() {
        handler();
    }
}

pub type PuckMenuHandler = Box<dyn Fn() + Send + Sync>;

/// Called on the UI thread on puck right-click (Fix 3 app hook; the app
/// layer decides what menu to show, e.g. via the tray). Mutable so
/// `Overlay::set_puck_menu_handler` can install it after startup.
static PUCK_MENU_HANDLER: OnceLock<Mutex<Option<PuckMenuHandler>>> = OnceLock::new();

fn puck_menu_slot() -> &'static Mutex<Option<PuckMenuHandler>> {
    PUCK_MENU_HANDLER.get_or_init(|| Mutex::new(None))
}

#[allow(dead_code)] // app-layer hook, wired when the menu work lands
pub fn set_puck_menu_handler(handler: impl Fn() + Send + Sync + 'static) {
    *puck_menu_slot().lock().expect("puck menu") = Some(Box::new(handler));
}

fn fire_puck_menu() {
    if let Ok(guard) = puck_menu_slot().lock()
        && let Some(handler) = guard.as_ref()
    {
        handler();
    }
}

/// True when a click at client point (`x`, `y`) lands inside a `w` by `h` window.
fn point_in_client(x: i32, y: i32, w: i32, h: i32) -> bool {
    x >= 0 && y >= 0 && x < w && y < h
}

/// Second launch: ask the running instance to show its hint card. Returns
/// true when a running puck window was found.
pub fn request_hint_from_running_instance() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    unsafe {
        match FindWindowW(PUCK_CLASS_NAME, None) {
            Ok(hwnd) if !hwnd.0.is_null() => {
                PostMessageW(Some(hwnd), WM_CHALK_SHOW_HINT, WPARAM(0), LPARAM(0)).is_ok()
            }
            _ => false,
        }
    }
}

static CLASS_REGISTERED: OnceLock<Result<(), windows::core::Error>> = OnceLock::new();
static OVERLAY_CLASS_REGISTERED: OnceLock<Result<(), windows::core::Error>> = OnceLock::new();

pub fn post_puck_state(puck_hwnd_raw: isize, state: PuckState) {
    if puck_hwnd_raw == 0 {
        return;
    }
    let code = match state {
        PuckState::Idle => 0usize,
        PuckState::Live => 1usize,
        PuckState::Error => 2usize,
        PuckState::Sliver => 3usize,
    };
    unsafe {
        let _ = PostMessageW(
            Some(HWND(puck_hwnd_raw as *mut c_void)),
            WM_CHALK_SET_PUCK,
            WPARAM(code),
            LPARAM(0),
        );
    }
}

struct PuckInner {
    corner: Corner,
    state: PuckState,
    dpi: u32,
    win_rect: RECT,
    painter: D2DPainter,
    /// Left button went down on the puck and has not been released yet.
    pressed: bool,
    /// Cursor is currently tracked via `TrackMouseEvent(TME_LEAVE)`.
    tracking_hover: bool,
    /// Wheel HWND used to forward catch-zone arm/disarm and state sync messages.
    notify_hwnd: HWND,
    /// Cursor position where the left button went down anywhere on screen;
    /// `Some` while the button is held, until release.
    drag_origin: Option<POINT>,
    /// Catch zone currently shown for an in-progress drag.
    catch_armed: bool,
    /// Auto-hide / sliver slide / welcome slide+pulse state machine.
    motion: PuckMotion,
    /// Timestamp of the previous `WM_CHALK_PUCK_ANIM_TICK` frame.
    last_anim_tick: Option<Instant>,
    /// Vsync ticker driving puck slide and welcome pulse frames.
    vsync: VsyncTicker,
    /// Last applied horizontal pixel offset so `SetWindowPos` only runs when changed.
    last_dx_px: i32,
    /// Last effective paint state so repaints only happen on real visual changes.
    last_painted_state: PuckState,
}

impl PuckInner {
    fn effective_paint_state(&self) -> PuckState {
        if self.motion.welcome_ring_lit() {
            PuckState::Live
        } else if self.motion.is_sliver_visual() && self.state == PuckState::Idle {
            PuckState::Sliver
        } else {
            self.state
        }
    }

    fn current_dx_px(&self) -> i32 {
        let entry = self.motion.entry_factor();
        if entry > 0.0 {
            puck_entry_offset_px(self.corner, self.dpi, entry)
        } else {
            puck_sliver_offset_px(self.corner, self.dpi, self.motion.tuck_factor())
        }
    }

    fn relayout_and_paint(&mut self, hwnd: HWND, new_dpi: u32) {
        let dpi = if new_dpi == 0 { 96 } else { new_dpi };
        let work = primary_work_area();
        let puck = puck_rect(self.corner, work, dpi);
        let win = puck_window_rect(puck, dpi);

        self.dpi = dpi;
        self.win_rect = win;

        let dx = self.current_dx_px();
        self.last_dx_px = dx;
        let shifted = offset_rect_x(win, dx);
        let paint_state = self.effective_paint_state();
        self.last_painted_state = paint_state;

        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                shifted.left,
                shifted.top,
                shifted.right - shifted.left,
                shifted.bottom - shifted.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }

        if let Err(err) = self
            .painter
            .paint_puck_window(hwnd, shifted, paint_state, dpi)
        {
            eprintln!("chalk: failed to paint puck: {err}");
        }
    }

    fn repaint(&mut self, hwnd: HWND) {
        let shifted = offset_rect_x(self.win_rect, self.last_dx_px);
        let paint_state = self.effective_paint_state();
        self.last_painted_state = paint_state;
        if let Err(err) = self
            .painter
            .paint_puck_window(hwnd, shifted, paint_state, self.dpi)
        {
            eprintln!("chalk: failed to repaint puck: {err}");
        }
    }

    /// Applies any position/ring changes from `self.motion` and starts or stops
    /// the puck's `DwmFlush` vsync ticker accordingly.
    fn sync_motion_ui(&mut self, hwnd: HWND) {
        if !self.motion.is_shown_to_user() {
            self.vsync.stop();
            self.last_anim_tick = None;
            return;
        }

        let dx = self.current_dx_px();
        if dx != self.last_dx_px {
            self.last_dx_px = dx;
            let shifted = offset_rect_x(self.win_rect, dx);
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    shifted.left,
                    shifted.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }

        let desired_paint = self.effective_paint_state();
        if desired_paint != self.last_painted_state {
            self.repaint(hwnd);
        }

        if self.motion.is_animating() {
            if self.last_anim_tick.is_none() {
                self.last_anim_tick = Some(Instant::now());
            }
            self.vsync.start(hwnd, WM_CHALK_PUCK_ANIM_TICK);
        } else {
            self.vsync.stop();
            self.last_anim_tick = None;
        }
    }

    /// Applies the effective visibility (`visible && !user_hidden`) and informs
    /// `wheel_hwnd` whether OLE drops may be accepted.
    fn sync_visibility(&mut self, hwnd: HWND) {
        let show = self.motion.is_shown_to_user();
        if !self.notify_hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(
                    Some(self.notify_hwnd),
                    WM_CHALK_SET_ACCEPTS_DROPS,
                    WPARAM(usize::from(self.motion.accepts_drops())),
                    LPARAM(0),
                );
            }
        }
        unsafe {
            let _ = ShowWindow(hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if show {
                let dx = self.current_dx_px();
                self.last_dx_px = dx;
                let shifted = offset_rect_x(self.win_rect, dx);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    shifted.left,
                    shifted.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
                self.repaint(hwnd);
            }
        }
        self.sync_motion_ui(hwnd);
    }

    /// 1 Hz auto-hide check. The timer exists only while auto-hide is enabled.
    fn pump_auto_hide(&mut self, hwnd: HWND) {
        self.motion
            .set_dragging(DRAG_ACTIVE.load(Ordering::Relaxed) || self.catch_armed);
        if self.motion.tick_idle(u64::from(PUCK_AUTOHIDE_FRAME_MS)) {
            self.sync_motion_ui(hwnd);
        }
    }

    fn pump_puck_anim(&mut self, hwnd: HWND) {
        let now = Instant::now();
        let dt_ms = self
            .last_anim_tick
            .replace(now)
            .map(|prev| now.saturating_duration_since(prev).as_millis().min(200) as u32)
            .unwrap_or(16);
        let _ = self.motion.tick_anim(dt_ms);
        self.sync_motion_ui(hwnd);
    }

    fn disarm_catch_now(&mut self) {
        self.drag_origin = None;
        if self.catch_armed {
            self.catch_armed = false;
            if !self.notify_hwnd.0.is_null() {
                unsafe {
                    let _ = PostMessageW(
                        Some(self.notify_hwnd),
                        WM_CHALK_CATCH_DISARM,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }

    /// `WM_INPUT` handler: detects the start of a drag anywhere on screen (past
    /// `SM_CXDRAG`/`SM_CYDRAG`) to arm the corner catch zone and wake a tucked
    /// sliver. Ignored when paused or user-hidden.
    fn handle_raw_input(&mut self, hwnd: HWND, lparam: LPARAM) {
        if !self.motion.accepts_drops() {
            self.disarm_catch_now();
            return;
        }

        let Some(mouse) = raw_mouse(lparam) else {
            return;
        };
        let buttons = mouse.us_button_flags;

        if buttons & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
            if !self.pressed {
                let mut pos = POINT::default();
                if unsafe { GetCursorPos(&mut pos) }.is_ok() {
                    self.drag_origin = Some(pos);
                }
            }
        } else if buttons & RI_MOUSE_LEFT_BUTTON_UP != 0 {
            self.motion
                .set_dragging(DRAG_ACTIVE.load(Ordering::Relaxed));
            self.disarm_catch_now();
            self.sync_motion_ui(hwnd);
        } else if self.drag_origin.is_some() && !self.catch_armed && !self.pressed {
            // Button still held and the cursor moved: arm once the movement
            // passes the system drag threshold (SM_CXDRAG/SM_CYDRAG).
            let mut pos = POINT::default();
            if unsafe { GetCursorPos(&mut pos) }.is_ok()
                && let Some(origin) = self.drag_origin
            {
                let threshold_x = unsafe { GetSystemMetrics(SM_CXDRAG) };
                let threshold_y = unsafe { GetSystemMetrics(SM_CYDRAG) };
                if (pos.x - origin.x).abs() > threshold_x || (pos.y - origin.y).abs() > threshold_y
                {
                    self.catch_armed = true;
                    self.motion.set_dragging(true);
                    self.sync_motion_ui(hwnd);
                    if !self.notify_hwnd.0.is_null() {
                        unsafe {
                            let _ = PostMessageW(
                                Some(self.notify_hwnd),
                                WM_CHALK_CATCH_ARM,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            }
        }
    }
}

/// One open drag: the file list, its wheel, and the current hover.
struct WheelSession {
    paths: Vec<PathBuf>,
    tiles: Vec<Tile>,
    hover: Option<usize>,
    /// A muted tile (Merge/Join with one file) under the cursor.
    muted: Option<usize>,
    start_deg: f32,
    dpi: u32,
    /// Wheel centre in screen pixels.
    center: POINT,
    /// Wheel layered-window rect in screen pixels.
    win_rect: RECT,
    /// Drag-thumb layered-window rect in screen pixels.
    thumb_rect: RECT,
    source_label: String,
    thumb: Option<ID2D1Bitmap>,
    /// Last drag point in screen pixels; display/DPI changes re-aim the thumb
    /// and re-hit-test from it.
    cursor: POINT,
    /// Identifies this drag so a late thumbnail cannot land on a newer one.
    serial: u64,
    /// Bumped per thumbnail request; only the newest decode is applied.
    thumb_gen: u64,
    /// Tile last picked by angle selection; feeds the 8° hysteresis.
    selected: Option<usize>,
}

/// A decoded drag thumbnail handed back from the worker thread. `serial` and
/// `rev` match `WheelSession`; stale results are dropped on receipt.
struct ThumbResult {
    serial: u64,
    rev: u64,
    pixels: Option<ThumbPixels>,
}

impl WheelSession {
    fn caption(&self) -> String {
        match self.hover.or(self.muted) {
            Some(index) => catalog::caption(self.tiles[index].id, &self.paths),
            None => String::new(),
        }
    }
}

/// The result of a successful drop on an enabled tile.
pub struct DropOutcome {
    pub action: ActionId,
    pub paths: Vec<PathBuf>,
}
pub type DropHandler = Arc<dyn Fn(DropOutcome) + Send + Sync>;

/// Native overlay windows plus the shared drag/drop state.
///
/// All methods run on the UI thread: OLE delivers `IDropTarget` callbacks on the
/// thread that registered the target, which is the thread that created these
/// HWNDs.
pub struct WheelUi {
    corner: Corner,
    puck_hwnd: HWND,
    wheel_hwnd: HWND,
    thumb_hwnd: HWND,
    /// Invisible OLE drop window shown only while a drag may be starting.
    catch_hwnd: HWND,
    /// Last rect the catch zone was shown at (for tests/diagnostics).
    catch_rect: RECT,
    painter: D2DPainter,
    fonts: PrivateFonts,
    text: WheelText,
    session: Option<WheelSession>,
    /// Session kept alive while the collapse animation finishes.
    closing: Option<WheelSession>,
    next_serial: u64,
    /// Decode results posted back by worker threads; drained on the UI thread
    /// when `WM_CHALK_THUMB_READY` arrives. `Arc<Mutex>` because the worker is
    /// `Send` while `WheelUi` itself stays on the UI thread.
    thumb_results: Arc<Mutex<Vec<ThumbResult>>>,
    /// False when Windows "show animations" is off (SPI_GETCLIENTAREAANIMATION).
    animations: bool,
    /// Start of the open/close animation; `None` when settled.
    anim_start: Option<Instant>,
    /// HWND (`puck`, `wheel`, or `catch`) currently holding OLE `DragEnter`.
    active_drop_hwnd: isize,
    /// Tile index pulsing briefly on Drop before collapsing.
    drop_pulse: Option<usize>,
    /// False while paused or user-hidden (`hide_puck`).
    accepts_drops: bool,
    /// Display-refresh vsync ticker (`DwmFlush`) while the wheel animates.
    vsync: VsyncTicker,
}

impl WheelUi {
    fn set_puck(&self, state: PuckState) {
        let code = match state {
            PuckState::Idle => 0usize,
            PuckState::Live => 1usize,
            PuckState::Error => 2usize,
            PuckState::Sliver => 3usize,
        };
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd),
                WM_CHALK_SET_PUCK,
                WPARAM(code),
                LPARAM(0),
            );
        }
    }

    fn hide_layers(&self) {
        unsafe {
            let _ = ShowWindow(self.thumb_hwnd, SW_HIDE);
            let _ = ShowWindow(self.wheel_hwnd, SW_HIDE);
        }
    }

    /// Shows the invisible catch zone and registers it for OLE drops. Called
    /// from the puck's raw-input handler once a drag passes the system
    /// drag threshold inside the zone. No-op while already armed.
    fn arm_catch(&mut self) {
        if self.catch_rect.right > self.catch_rect.left {
            return; // already armed
        }
        let dpi = window_dpi(self.puck_hwnd);
        let work = primary_work_area();
        let rect = catch_rect(self.corner, work, dpi);
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return;
        }
        // Alpha 1/255: effectively invisible but still hit-testable, so OLE
        // delivers DragEnter/Over/Drop (Fix 2).
        let color = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0 / 255.0,
        };
        if let Err(err) = self.painter.paint_flat(self.catch_hwnd, rect, dpi, color) {
            eprintln!("chalk: failed to paint catch zone: {err}");
            return;
        }
        unsafe {
            // Insert directly below the puck: wheel and thumb stay above the
            // catch zone for the whole drag.
            let _ = SetWindowPos(
                self.catch_hwnd,
                Some(self.puck_hwnd),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            let _ = ShowWindow(self.catch_hwnd, SW_SHOWNOACTIVATE);
        }
        self.catch_rect = rect;
    }

    /// Hides the catch zone. Called when a drag fully ends; `arm_catch`
    /// re-arms it for the next drag.
    fn disarm_catch(&mut self) {
        self.catch_rect = RECT::default();
        unsafe {
            let _ = ShowWindow(self.catch_hwnd, SW_HIDE);
        }
    }

    /// `WM_CHALK_CATCH_DISARM` from the puck's raw-input button-up handler.
    /// Deferred while a wheel session is open or collapsing: the OLE Drop for
    /// that same button release may still be in flight, and hiding the catch
    /// window first would steal it. `finish_close`/`drag_leave` disarm once
    /// the session is truly done.
    fn maybe_disarm_catch(&mut self) {
        if self.session.is_none() && self.closing.is_none() {
            self.disarm_catch();
        }
    }

    /// Starts the wheel if drops are accepted and the drag is a single known kind.
    /// Returns `false` for paused/hidden or unknown/mixed drags.
    pub fn drag_enter_from(&mut self, from_hwnd: isize, paths: Vec<PathBuf>, pt: POINT) -> bool {
        if !self.accepts_drops || paths.is_empty() {
            return false;
        }
        let Some(kind) = catalog::kind_of(&paths) else {
            return false;
        };

        self.active_drop_hwnd = from_hwnd;

        // A new drag supersedes any collapse still finishing.
        self.cancel_close();

        // The drag can move between the puck, wheel, catch zone, and thumb
        // HWNDs; they all share this session. Only rebuild when the file list
        // actually changes.
        if self.session.as_ref().is_some_and(|s| s.paths == paths) {
            let session = self.session.as_mut().expect("session");
            let before = (session.hover, session.muted);
            let (hover, muted) = update_selection(session, pt);
            let changed = before != (hover, muted);
            let dpi = session.dpi;
            let thumb_rect = thumb_window_rect(pt, dpi);
            session.thumb_rect = thumb_rect;
            session.cursor = pt;
            unsafe {
                let _ = SetWindowPos(
                    self.thumb_hwnd,
                    None,
                    thumb_rect.left,
                    thumb_rect.top,
                    thumb_rect.right - thumb_rect.left,
                    thumb_rect.bottom - thumb_rect.top,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
                );
            }
            if changed {
                self.repaint_wheel();
            }
            return true;
        }

        let dpi = window_dpi(self.wheel_hwnd);
        let work = primary_work_area();
        let puck = puck_rect(self.corner, work, dpi);
        let center = wheel_center_px(self.corner, work, dpi);
        let win_rect = wheel_window_rect(center, puck, dpi);
        let tiles = catalog::wheel(kind, &paths);
        // Aim the wheel at the entry point so the nearest tile sits ~70 DIPs
        // from where the drag came in (Fix 3).
        let entry_dx = px_to_dip(pt.x - center.x, dpi);
        let entry_dy = px_to_dip(pt.y - center.y, dpi);
        let start_deg = aimed_wheel_start_deg(
            tiles.len(),
            entry_dx,
            entry_dy,
            catalog::wheel_start_deg(kind),
        );
        let source_label = paths
            .first()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut session = WheelSession {
            paths,
            tiles,
            hover: None,
            muted: None,
            start_deg,
            dpi,
            center,
            win_rect,
            thumb_rect: thumb_window_rect(pt, dpi),
            source_label,
            thumb: None,
            cursor: pt,
            serial: self.next_serial,
            thumb_gen: 0,
            selected: None,
        };
        self.next_serial += 1;
        update_selection(&mut session, pt);

        self.session = Some(session);
        DRAG_ACTIVE.store(true, Ordering::Relaxed);
        // Decode the shell thumbnail off the drag path; the painter shows the
        // slate placeholder until `WM_CHALK_THUMB_READY` lands.
        self.queue_thumb_decode();

        unsafe {
            let _ = SetWindowPos(
                self.wheel_hwnd,
                Some(HWND_TOPMOST),
                win_rect.left,
                win_rect.top,
                win_rect.right - win_rect.left,
                win_rect.bottom - win_rect.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            let thumb = &self.session.as_ref().expect("session").thumb_rect;
            let _ = SetWindowPos(
                self.thumb_hwnd,
                None,
                thumb.left,
                thumb.top,
                thumb.right - thumb.left,
                thumb.bottom - thumb.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }

        self.start_open_animation();
        self.repaint_wheel();
        self.repaint_thumb();

        unsafe {
            // Raise the hidden thumb above the wheel before showing it, so the
            // first composited frame already has the drag ghost on top.
            let _ = ShowWindow(self.wheel_hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                self.thumb_hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.thumb_hwnd, SW_SHOWNOACTIVATE);
        }

        self.set_puck(PuckState::Live);
        true
    }

    /// Updates the hover and thumb position. Returns whether the cursor is over
    /// an enabled tile (the drop effect should be COPY).
    pub fn drag_over(&mut self, pt: POINT) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };

        let before = (session.hover, session.muted);
        let (hover, muted) = update_selection(session, pt);
        let dpi = session.dpi;
        let thumb_rect = thumb_window_rect(pt, dpi);
        session.thumb_rect = thumb_rect;
        session.cursor = pt;

        unsafe {
            let _ = SetWindowPos(
                self.thumb_hwnd,
                None,
                thumb_rect.left,
                thumb_rect.top,
                thumb_rect.right - thumb_rect.left,
                thumb_rect.bottom - thumb_rect.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
            );
        }

        if before != (hover, muted) {
            self.repaint_wheel();
        }

        hover.is_some()
    }

    /// Records OLE `DragLeave` from `from_hwnd` and defers collapse to the
    /// message queue so transitions between `catch_hwnd`, `wheel_hwnd`, and
    /// `puck_hwnd` preserve the live session.
    pub fn drag_leave_from(&mut self, from_hwnd: isize) {
        if self.active_drop_hwnd != 0 && self.active_drop_hwnd != from_hwnd {
            return;
        }
        self.active_drop_hwnd = 0;
        unsafe {
            let _ = PostMessageW(
                Some(self.wheel_hwnd),
                WM_CHALK_DRAG_LEAVE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }

    fn handle_deferred_drag_leave(&mut self) {
        if self.active_drop_hwnd == 0 {
            self.commit_drag_leave();
        }
    }

    /// Hides everything and returns the puck to idle. With animations on the
    /// wheel collapses first (~120 ms); the session is kept in `closing`.
    pub fn commit_drag_leave(&mut self) {
        self.active_drop_hwnd = 0;
        if self.session.is_none() && self.closing.is_none() {
            self.hide_layers();
            self.set_puck(PuckState::Idle);
            self.disarm_catch();
            DRAG_ACTIVE.store(false, Ordering::Relaxed);
            return;
        }
        if self.closing.is_some() {
            return; // already collapsing
        }
        let Some(session) = self.session.take() else {
            self.hide_layers();
            self.set_puck(PuckState::Idle);
            self.disarm_catch();
            DRAG_ACTIVE.store(false, Ordering::Relaxed);
            return;
        };
        self.begin_close(session, None);
    }

    /// Resolves the drop against the fresh path list and hides the wheel.
    pub fn finish_drop(&mut self, paths: Vec<PathBuf>, pt: POINT) -> Option<DropOutcome> {
        self.active_drop_hwnd = 0;
        let mut session = self.session.take()?;
        let (hover, _) = update_selection(&mut session, pt);

        let outcome = hover
            .and_then(|index| session.tiles.get(index))
            .map(|tile| DropOutcome {
                action: tile.id,
                paths: if paths.is_empty() {
                    std::mem::take(&mut session.paths)
                } else {
                    paths
                },
            });

        let pulse = if outcome.is_some() { hover } else { None };
        self.begin_close(session, pulse);
        outcome
    }

    /// Moves a finished session into the collapse animation, or hides at once
    /// when animations are off.
    fn begin_close(&mut self, session: WheelSession, drop_pulse: Option<usize>) {
        if !self.animations {
            self.vsync.stop();
            self.drop_pulse = None;
            self.hide_layers();
            self.set_puck(PuckState::Idle);
            self.disarm_catch();
            DRAG_ACTIVE.store(false, Ordering::Relaxed);
            return;
        }
        self.drop_pulse = drop_pulse;
        self.anim_start = Some(Instant::now());
        self.closing = Some(session);
        self.vsync.start(self.wheel_hwnd, WM_CHALK_ANIM_TICK);
        self.repaint_closing();
    }

    /// Drops a pending collapse (new drag arrived mid-animation).
    fn cancel_close(&mut self) {
        if self.closing.take().is_some() {
            self.vsync.stop();
            self.drop_pulse = None;
            self.anim_start = None;
            self.hide_layers();
        }
    }

    /// Final hide after the collapse animation completes.
    fn finish_close(&mut self) {
        self.vsync.stop();
        self.closing = None;
        self.drop_pulse = None;
        self.anim_start = None;
        self.hide_layers();
        self.set_puck(PuckState::Idle);
        self.disarm_catch();
        DRAG_ACTIVE.store(false, Ordering::Relaxed);
    }

    /// Starts the open fan-out animation when enabled.
    fn start_open_animation(&mut self) {
        if !self.animations {
            return;
        }
        self.drop_pulse = None;
        self.anim_start = Some(Instant::now());
        self.vsync.start(self.wheel_hwnd, WM_CHALK_ANIM_TICK);
    }

    /// `WM_CHALK_ANIM_TICK` on the wheel HWND: advances the open/close animation
    /// at the display's refresh rate via `DwmFlush`. Never runs at idle.
    fn pump_anim(&mut self) {
        let Some(start) = self.anim_start else {
            self.vsync.stop();
            return;
        };
        let t = start.elapsed().as_secs_f32() * 1000.0;

        if self.session.is_some() {
            // Opening.
            if t >= WHEEL_OPEN_MS as f32 {
                self.anim_start = None;
                self.vsync.stop();
                self.repaint_wheel();
            } else {
                self.repaint_wheel();
            }
        } else if self.closing.is_some() {
            if t >= WHEEL_COLLAPSE_MS as f32 {
                self.finish_close();
            } else {
                self.repaint_closing();
            }
        } else {
            self.vsync.stop();
            self.anim_start = None;
        }
    }

    fn anim_ms(&self) -> Option<f32> {
        self.anim_start
            .map(|start| start.elapsed().as_secs_f32() * 1000.0)
    }

    fn paint_session(
        &self,
        session: &WheelSession,
        anim_ms: Option<f32>,
        closing: bool,
        drop_pulse: Option<usize>,
    ) {
        let caption = session.caption();
        let paint = WheelPaint {
            tiles: &session.tiles,
            hover: session.hover,
            start_deg: session.start_deg,
            caption: &caption,
            anim_ms,
            closing,
            drop_pulse,
        };

        if let Err(err) = self.painter.paint_wheel_window(
            self.wheel_hwnd,
            session.win_rect,
            session.center,
            session.dpi,
            &self.text,
            &self.fonts,
            &paint,
        ) {
            eprintln!("chalk: failed to paint wheel: {err}");
        }
    }

    fn repaint_wheel(&self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        self.paint_session(session, self.anim_ms(), false, None);
    }

    fn repaint_closing(&self) {
        let Some(session) = self.closing.as_ref() else {
            return;
        };
        self.paint_session(session, self.anim_ms(), true, self.drop_pulse);
    }

    fn repaint_thumb(&self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };

        if let Err(err) = self.painter.paint_thumb_window(
            self.thumb_hwnd,
            session.thumb_rect,
            session.dpi,
            &self.text,
            &self.fonts,
            session.thumb.as_ref(),
            &session.source_label,
        ) {
            eprintln!("chalk: failed to paint drag thumb: {err}");
        }
    }

    /// Spawns the shell-thumbnail decode on a worker thread. `DragEnter` must
    /// not wait on `SHCreateItemFromParsingName`/`GetImage`; the result comes
    /// back through `thumb_results` and `WM_CHALK_THUMB_READY`.
    fn queue_thumb_decode(&mut self) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        session.thumb_gen += 1;
        let rev = session.thumb_gen;
        let serial = session.serial;
        let dpi = session.dpi;
        let Some(path) = session.paths.first().cloned() else {
            return;
        };
        let (width, height) = thumb_bitmap_px(dpi);
        let results = Arc::clone(&self.thumb_results);
        // HWND is a raw pointer; carry it as isize so the closure is Send.
        let wheel_hwnd = self.wheel_hwnd.0 as isize;

        std::thread::spawn(move || {
            let pixels = decode_thumbnail_pixels(&path, width, height);
            if let Ok(mut queue) = results.lock() {
                queue.push(ThumbResult {
                    serial,
                    rev,
                    pixels,
                });
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(wheel_hwnd as *mut c_void)),
                    WM_CHALK_THUMB_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    /// Applies queued thumbnail decodes. Runs on the UI thread (from the wheel
    /// wnd proc or tests); only the newest decode for the live session wins,
    /// and the D2D bitmap is created here because the factory is
    /// single-threaded.
    fn pump_thumb_results(&mut self) {
        let results = match self.thumb_results.lock() {
            Ok(mut queue) => std::mem::take(&mut *queue),
            Err(_) => return,
        };
        if results.is_empty() {
            return;
        }

        let Some(session) = self.session.as_ref() else {
            return;
        };
        let serial = session.serial;
        let rev = session.thumb_gen;
        let pixels = results
            .into_iter()
            .filter(|r| r.serial == serial && r.rev == rev)
            .filter_map(|r| r.pixels)
            .next_back();

        let Some(pixels) = pixels else {
            return;
        };

        let rt = self.painter.render_target();
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let size = D2D_SIZE_U {
            width: pixels.width,
            height: pixels.height,
        };
        let bitmap = unsafe {
            rt.CreateBitmap(
                size,
                Some(pixels.bgra.as_ptr().cast::<c_void>()),
                pixels.width * 4,
                std::ptr::from_ref(&props),
            )
        };

        match bitmap {
            Ok(bitmap) => {
                if let Some(session) = self.session.as_mut() {
                    session.thumb = Some(bitmap);
                }
                self.repaint_thumb();
            }
            Err(err) => eprintln!("chalk: failed to create drag thumbnail bitmap: {err}"),
        }
    }

    /// Re-lays out the open wheel for a new work area / DPI. Called for
    /// `WM_DPICHANGED` (`dpi_hint` = suggested DPI) and `WM_DISPLAYCHANGE`
    /// (`dpi_hint` = 0, re-read from the window). The wheel centre is derived
    /// from the corner and work area, so it only moves when the work area or
    /// DPI actually requires it; the drag session and hover geometry are kept.
    fn on_display_metrics(&mut self, hwnd: HWND, dpi_hint: u32) {
        if hwnd != self.wheel_hwnd || self.session.is_none() {
            return;
        }
        let dpi = if dpi_hint != 0 {
            dpi_hint
        } else {
            window_dpi(self.wheel_hwnd)
        };
        if dpi == 0 {
            return;
        }
        self.relayout_session(dpi);
    }

    fn relayout_session(&mut self, dpi: u32) {
        let Some(old) = self.session.as_ref() else {
            return;
        };
        let old_dpi = old.dpi;
        let cursor = old.cursor;

        let work = primary_work_area();
        let puck = puck_rect(self.corner, work, dpi);
        let center = wheel_center_px(self.corner, work, dpi);
        let win_rect = wheel_window_rect(center, puck, dpi);
        let thumb_rect = thumb_window_rect(cursor, dpi);

        if let Some(session) = self.session.as_mut() {
            session.dpi = dpi;
            session.center = center;
            session.win_rect = win_rect;
            session.thumb_rect = thumb_rect;
        }

        // The cursor did not move but the wheel did: re-hit-test from the last
        // drag point so hover/caption stay truthful.
        if let Some(session) = self.session.as_mut() {
            update_selection(session, cursor);
        }

        // The bitmap was decoded at the old DPI's pixel size; re-decode.
        if dpi != old_dpi
            && let Some(session) = self.session.as_mut()
        {
            session.thumb = None;
        }
        if dpi != old_dpi {
            self.queue_thumb_decode();
        }

        unsafe {
            let _ = SetWindowPos(
                self.wheel_hwnd,
                None,
                win_rect.left,
                win_rect.top,
                win_rect.right - win_rect.left,
                win_rect.bottom - win_rect.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
            );
            let _ = SetWindowPos(
                self.thumb_hwnd,
                None,
                thumb_rect.left,
                thumb_rect.top,
                thumb_rect.right - thumb_rect.left,
                thumb_rect.bottom - thumb_rect.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
            );
        }

        self.repaint_wheel();
        self.repaint_thumb();
    }
}

/// Angle-based hover/muted selection for `pt` (Fix 3). Updates the session's
/// `selected`/`hover`/`muted` fields and returns `(hover, muted)`.
///
/// `hover` is `Some` only over an enabled tile; a disabled tile (Merge/Join
/// with one file) lands in `muted` so the caption can explain it, but it can
/// never produce a drop. The hub and outside-the-ring select nothing.
fn update_selection(session: &mut WheelSession, pt: POINT) -> (Option<usize>, Option<usize>) {
    let dx = px_to_dip(pt.x - session.center.x, session.dpi);
    let dy = px_to_dip(pt.y - session.center.y, session.dpi);

    let selected = select_tile(
        dx,
        dy,
        session.tiles.len(),
        session.start_deg,
        session.selected,
        TILE_HYSTERESIS_DEG,
        WHEEL_R0_DIP,
        WHEEL_R1_DIP,
    );
    session.selected = selected;

    let (hover, muted) = match selected {
        Some(index) if session.tiles.get(index).is_some_and(|tile| tile.enabled) => {
            (Some(index), None)
        }
        Some(index) if session.tiles.get(index).is_some() => (None, Some(index)),
        _ => (None, None),
    };
    session.hover = hover;
    session.muted = muted;
    (hover, muted)
}

fn thumb_bitmap_px(dpi: u32) -> (i32, i32) {
    (dip_to_px(96.0, dpi).max(1), dip_to_px(72.0, dpi).max(1))
}

/// Handle to the native overlay windows managed by the UI thread.
pub struct Overlay {
    puck_hwnd: isize,
    wheel_hwnd: isize,
    thumb_hwnd: isize,
    catch_hwnd: isize,
    /// Owns the wheel session for the lifetime of the overlay and backs the
    /// test/demo hooks. Only read from the UI thread.
    #[allow(dead_code)]
    ui: Rc<RefCell<WheelUi>>,
    _drop_puck: IDropTarget,
    _drop_wheel: IDropTarget,
    _drop_catch: IDropTarget,
}

// `Overlay` is created on, and only touched from, Tauri's UI thread. These
// marker impls satisfy `AppState`'s `Send + Sync` bound; no method may be
// called from another thread.
unsafe impl Send for Overlay {}
unsafe impl Sync for Overlay {}

impl Overlay {
    /// Creates the native layered puck, wheel, and thumb windows on the UI thread.
    #[allow(dead_code)]
    pub fn create(corner: Corner) -> windows::core::Result<Self> {
        Self::create_with_handler(corner, None)
    }
    pub fn create_with_handler(
        corner: Corner,
        handler: Option<DropHandler>,
    ) -> windows::core::Result<Self> {
        unsafe {
            // Tauri/Tao already initializes OLE on the main thread; ignore RPC_E_CHANGED_MODE.
            let _ = OleInitialize(None);
        }

        register_puck_class()?;
        register_overlay_class()?;

        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let puck = puck_rect(corner, work, dpi);
        let win = puck_window_rect(puck, dpi);

        let animations = query_windows_animations();
        let painter = D2DPainter::new()?;
        let inner = Box::new(PuckInner {
            corner,
            state: PuckState::Idle,
            dpi,
            win_rect: win,
            painter,
            pressed: false,
            tracking_hover: false,
            notify_hwnd: HWND::default(),
            drag_origin: None,
            catch_armed: false,
            motion: PuckMotion::new(animations),
            last_anim_tick: None,
            vsync: VsyncTicker::default(),
            last_dx_px: 0,
            last_painted_state: PuckState::Idle,
        });
        let raw_inner = Box::into_raw(inner);

        let hinstance = unsafe { GetModuleHandleW(None)? };
        let puck_hwnd = unsafe {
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

        let puck_hwnd = match puck_hwnd {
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
        let actual_dpi = window_dpi(puck_hwnd);
        if actual_dpi != dpi {
            unsafe {
                let ptr = GetWindowLongPtrW(puck_hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner_ref) = ptr.as_mut() {
                    inner_ref.relayout_and_paint(puck_hwnd, actual_dpi);
                }
            }
        } else {
            unsafe {
                let ptr = GetWindowLongPtrW(puck_hwnd, GWLP_USERDATA) as *const PuckInner;
                if let Some(inner_ref) = ptr.as_ref() {
                    inner_ref.painter.paint_puck_window(
                        puck_hwnd,
                        inner_ref.win_rect,
                        inner_ref.state,
                        inner_ref.dpi,
                    )?;
                }
            }
        }

        unsafe {
            let _ = ShowWindow(puck_hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                puck_hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }

        // Catch zone first so the wheel and thumb stay above it: the zone is
        // only visible while a drag is arming, and the wheel window covers it
        // for the rest of the drag (Fix 2).
        let catch_hwnd = create_layered_hwnd(
            OVERLAY_CLASS_NAME,
            w!("Chalk Drag Catch"),
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            &hinstance,
        )?;
        // Thumb first, wheel second: the wheel is above the click-through thumb.
        let thumb_hwnd = create_layered_hwnd(
            OVERLAY_CLASS_NAME,
            w!("Chalk Drag Thumb"),
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            &hinstance,
        )?;
        let wheel_hwnd = create_layered_hwnd(
            OVERLAY_CLASS_NAME,
            w!("Chalk Wheel"),
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            &hinstance,
        )?;

        // Keep the catch zone below the puck so it can never steal a click or
        // a drop that belongs to the puck itself.
        unsafe {
            let _ = SetWindowPos(
                catch_hwnd,
                Some(puck_hwnd),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            // The puck forwards catch-zone arm/disarm requests to the wheel UI.
            let ptr = GetWindowLongPtrW(puck_hwnd, GWLP_USERDATA) as *mut PuckInner;
            if let Some(inner) = ptr.as_mut() {
                inner.notify_hwnd = wheel_hwnd;
            }
        }

        // Detect drag starts without a mouse hook or idle polling: raw input
        // with RIDEV_INPUTSINK posts WM_INPUT to the puck for every mouse
        // event, foreground or not. See Fix 2 notes in `raw_mouse`.
        register_mouse_sink(puck_hwnd);

        let fonts = load_private_fonts()?;
        let text = WheelText::new(&fonts)?;
        let ui = Rc::new(RefCell::new(WheelUi {
            corner,
            puck_hwnd,
            wheel_hwnd,
            thumb_hwnd,
            catch_hwnd,
            catch_rect: RECT::default(),
            painter: D2DPainter::new()?,
            fonts,
            text,
            session: None,
            closing: None,
            next_serial: 0,
            thumb_results: Arc::new(Mutex::new(Vec::new())),
            animations,
            anim_start: None,
            active_drop_hwnd: 0,
            drop_pulse: None,
            accepts_drops: true,
            vsync: VsyncTicker::default(),
        }));

        // The wheel wnd proc reaches the shared UI through GWLP_USERDATA. The
        // Rc is kept alive by `Overlay::ui` and both `IDropTarget`s, which
        // outlive the HWNDs (`destroy_all` runs before they drop).
        unsafe {
            SetWindowLongPtrW(wheel_hwnd, GWLP_USERDATA, Rc::as_ptr(&ui) as isize);
        }

        let drop_puck = DropTarget::create(puck_hwnd.0 as isize, Rc::clone(&ui), handler.clone());
        let drop_wheel = DropTarget::create(wheel_hwnd.0 as isize, Rc::clone(&ui), handler.clone());
        let drop_catch = DropTarget::create(catch_hwnd.0 as isize, Rc::clone(&ui), handler);

        unsafe {
            if let Err(err) = RegisterDragDrop(puck_hwnd, &drop_puck) {
                eprintln!("chalk: RegisterDragDrop(puck) failed: {err}");
            }
            if let Err(err) = RegisterDragDrop(wheel_hwnd, &drop_wheel) {
                eprintln!("chalk: RegisterDragDrop(wheel) failed: {err}");
            }
            if let Err(err) = RegisterDragDrop(catch_hwnd, &drop_catch) {
                eprintln!("chalk: RegisterDragDrop(catch) failed: {err}");
            }
        }

        Ok(Self {
            puck_hwnd: puck_hwnd.0 as isize,
            wheel_hwnd: wheel_hwnd.0 as isize,
            thumb_hwnd: thumb_hwnd.0 as isize,
            catch_hwnd: catch_hwnd.0 as isize,
            ui,
            _drop_puck: drop_puck,
            _drop_wheel: drop_wheel,
            _drop_catch: drop_catch,
        })
    }

    /// Returns the raw puck HWND.
    pub fn puck_hwnd(&self) -> HWND {
        HWND(self.puck_hwnd as *mut c_void)
    }
    pub fn puck_hwnd_raw(&self) -> isize {
        self.puck_hwnd
    }

    /// Returns the raw wheel HWND.
    #[allow(dead_code)]
    pub fn wheel_hwnd(&self) -> HWND {
        HWND(self.wheel_hwnd as *mut c_void)
    }

    /// Returns the raw drag-thumb HWND.
    #[allow(dead_code)]
    pub fn thumb_hwnd(&self) -> HWND {
        HWND(self.thumb_hwnd as *mut c_void)
    }

    /// Updates the puck visual state (`Idle`, `Live`, `Error`).
    #[allow(dead_code)]
    pub fn set_puck(&self, state: PuckState) {
        let code = match state {
            PuckState::Idle => 0usize,
            PuckState::Live => 1usize,
            PuckState::Error => 2usize,
            PuckState::Sliver => 3usize,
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

    /// Shows or hides the puck (Pause / Resume). Safe from any thread.
    pub fn set_visible(&self, visible: bool) {
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd()),
                WM_CHALK_SET_VISIBLE,
                WPARAM(usize::from(visible)),
                LPARAM(0),
            );
        }
    }

    /// Enables/disables auto-hide: after `AUTO_HIDE_IDLE_MS` without activity
    /// the puck slides away; any input wakes it. Safe from any thread.
    #[allow(dead_code)] // Fix 3 app hook; app.rs wiring is a separate task
    pub fn set_auto_hide(&self, enabled: bool) {
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd()),
                WM_CHALK_SET_AUTO_HIDE,
                WPARAM(usize::from(enabled)),
                LPARAM(0),
            );
        }
    }

    /// Hides/shows the puck on request (user-hidden state for the app's
    /// "hide puck" settings). Independent of `set_visible`.
    #[allow(dead_code)] // Fix 3 app hook; app.rs wiring is a separate task
    pub fn set_user_hidden(&self, hidden: bool) {
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd()),
                WM_CHALK_SET_USER_HIDDEN,
                WPARAM(usize::from(hidden)),
                LPARAM(0),
            );
        }
    }

    /// Replays the welcome entrance (the puck's idle entry animation).
    /// Safe to call anytime; ignored while a wheel session is open.
    #[allow(dead_code)] // Fix 3 app hook; app.rs wiring is a separate task
    pub fn play_welcome(&self) {
        unsafe {
            let _ = PostMessageW(
                Some(self.puck_hwnd()),
                WM_CHALK_PLAY_WELCOME,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }

    /// Installs (or clears, with `None`) the puck right-click menu callback.
    /// `WM_RBUTTONUP` on the puck invokes it once per click.
    #[allow(dead_code)] // Fix 3 app hook; app.rs wiring is a separate task
    pub fn set_puck_menu_handler(&self, handler: Option<PuckMenuHandler>) {
        *puck_menu_slot().lock().expect("puck menu") = handler;
    }

    /// Returns the raw drag-catch HWND (for tests that verify it stays hidden
    /// at idle).
    #[allow(dead_code)]
    pub fn catch_hwnd(&self) -> HWND {
        HWND(self.catch_hwnd as *mut c_void)
    }

    /// Destroys the native overlay windows. Call from the UI thread on shutdown.
    pub fn destroy_all(&self) {
        unsafe {
            let _ = RevokeDragDrop(self.puck_hwnd());
            let _ = RevokeDragDrop(self.wheel_hwnd());
            let _ = RevokeDragDrop(self.catch_hwnd());
            let _ = DestroyWindow(self.thumb_hwnd());
            let _ = DestroyWindow(self.wheel_hwnd());
            let _ = DestroyWindow(self.catch_hwnd());
            let _ = PostMessageW(Some(self.puck_hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Test/demo hook: opens the image wheel for `paths` with `cursor` as the drag point.
    #[cfg(test)]
    pub fn show_demo_wheel(&self, paths: Vec<PathBuf>, cursor: POINT) {
        if let Ok(mut ui) = self.ui.try_borrow_mut() {
            // Tests have no message pump for the vsync ticker; paint the
            // settled wheel immediately.
            ui.animations = false;
            let wheel_hwnd = ui.wheel_hwnd.0 as isize;
            let _ = ui.drag_enter_from(wheel_hwnd, paths, cursor);
            let _ = ui.drag_over(cursor);
        }
    }

    /// Test hook: hit-test without dropping.
    #[cfg(test)]
    pub fn demo_drag_over(&self, pt: POINT) -> bool {
        self.ui
            .try_borrow_mut()
            .map(|mut ui| ui.drag_over(pt))
            .unwrap_or(false)
    }

    /// Test hook: resolve a drop at `pt` using the last `DragEnter` paths.
    #[cfg(test)]
    pub fn demo_drop_at(&self, pt: POINT) -> Option<DropOutcome> {
        self.ui.try_borrow_mut().ok()?.finish_drop(Vec::new(), pt)
    }

    /// Test hook: cancel the drag synchronously (tests have no message loop).
    #[cfg(test)]
    pub fn demo_drag_leave(&self) {
        if let Ok(mut ui) = self.ui.try_borrow_mut() {
            ui.commit_drag_leave();
        }
    }
}

fn create_layered_hwnd(
    class_name: PCWSTR,
    title: PCWSTR,
    ex_style: windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE,
    hinstance: &windows::Win32::Foundation::HMODULE,
) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            ex_style,
            class_name,
            title,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some((*hinstance).into()),
            None,
        )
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

fn register_overlay_class() -> windows::core::Result<()> {
    let res = OVERLAY_CLASS_REGISTERED.get_or_init(|| unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance.into(),
            hIcon: Default::default(),
            hCursor: cursor,
            hbrBackground: Default::default(),
            lpszMenuName: windows::core::PCWSTR::null(),
            lpszClassName: OVERLAY_CLASS_NAME,
            hIconSm: Default::default(),
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(windows::core::Error::from_win32());
        }
        Ok(())
    });
    res.clone()
}

/// `GWLP_USERDATA` on the wheel HWND holds `*const RefCell<WheelUi>` (see
/// `Overlay::create_with_handler`). Returns `None` for the thumb HWND and any
/// window that never got one.
unsafe fn wheel_ui(hwnd: HWND) -> Option<*const RefCell<WheelUi>> {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<WheelUi>;
    if ptr.is_null() { None } else { Some(ptr) }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                // Reflow the open wheel ourselves; the suggested rect in
                // lparam is for normal windows, ours is work-area derived.
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.on_display_metrics(hwnd, new_dpi);
                }
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.on_display_metrics(hwnd, 0);
                }
                LRESULT(0)
            }
            WM_CHALK_THUMB_READY => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.pump_thumb_results();
                }
                LRESULT(0)
            }
            WM_CHALK_CATCH_ARM => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                    && ui.accepts_drops
                {
                    ui.arm_catch();
                }
                LRESULT(0)
            }
            WM_CHALK_CATCH_DISARM => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.maybe_disarm_catch();
                }
                LRESULT(0)
            }
            WM_CHALK_DRAG_LEAVE => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.handle_deferred_drag_leave();
                }
                LRESULT(0)
            }
            WM_CHALK_SET_ACCEPTS_DROPS => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.accepts_drops = wparam.0 != 0;
                    if !ui.accepts_drops {
                        ui.commit_drag_leave();
                    }
                }
                LRESULT(0)
            }
            WM_CHALK_SET_CORNER => {
                let next = match wparam.0 {
                    0 => Corner::TopLeft,
                    1 => Corner::TopRight,
                    2 => Corner::BottomLeft,
                    _ => Corner::BottomRight,
                };
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.corner = next;
                    ui.disarm_catch();
                    if ui.session.is_some() {
                        let dpi = window_dpi(ui.wheel_hwnd);
                        ui.relayout_session(dpi);
                    }
                }
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                if wparam.0 == SPI_SETCLIENTAREAANIMATION.0 as usize || wparam.0 == 0 {
                    let enabled = query_windows_animations();
                    if let Some(ui) = wheel_ui(hwnd)
                        && let Ok(mut ui) = (*ui).try_borrow_mut()
                    {
                        ui.animations = enabled;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CHALK_ANIM_TICK => {
                if let Some(ui) = wheel_ui(hwnd)
                    && let Ok(mut ui) = (*ui).try_borrow_mut()
                {
                    ui.pump_anim();
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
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
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if wparam.0 == SPI_SETWORKAREA.0 as usize {
                    if let Some(inner) = ptr.as_mut() {
                        let dpi = primary_monitor_dpi();
                        inner.relayout_and_paint(hwnd, dpi);
                    }
                    return LRESULT(0);
                }
                if (wparam.0 == SPI_SETCLIENTAREAANIMATION.0 as usize || wparam.0 == 0)
                    && let Some(inner) = ptr.as_mut()
                {
                    inner
                        .motion
                        .set_animations_enabled(query_windows_animations());
                    inner.sync_motion_ui(hwnd);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CHALK_SET_PUCK => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    let next = match wparam.0 {
                        1 => PuckState::Live,
                        2 => PuckState::Error,
                        3 => PuckState::Sliver,
                        _ => PuckState::Idle,
                    };
                    if inner.state != next {
                        inner.state = next;
                        inner.repaint(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    if !inner.tracking_hover {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        if TrackMouseEvent(&mut tme).is_ok() {
                            inner.tracking_hover = true;
                        }
                    }
                    inner.motion.set_hovering(true);
                    inner.sync_motion_ui(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.tracking_hover = false;
                    inner.motion.set_hovering(false);
                    inner.sync_motion_ui(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.pressed = true;
                    SetCapture(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    let was_pressed = std::mem::take(&mut inner.pressed);
                    let _ = ReleaseCapture();
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let w = inner.win_rect.right - inner.win_rect.left;
                    let h = inner.win_rect.bottom - inner.win_rect.top;
                    if was_pressed && point_in_client(x, y, w, h) {
                        fire_puck_click();
                    }
                }
                LRESULT(0)
            }
            WM_CHALK_SHOW_HINT => {
                // Second launch: wake a puck tucked into the idle sliver so
                // the running copy visibly responds instead of the new
                // process appearing to do nothing.
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.motion.wake();
                    inner.sync_motion_ui(hwnd);
                }
                fire_puck_click();
                LRESULT(0)
            }
            WM_INPUT => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.handle_raw_input(hwnd, lparam);
                }
                LRESULT(0)
            }
            WM_CHALK_PUCK_ANIM_TICK => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.pump_puck_anim(hwnd);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == PUCK_AUTOHIDE_TIMER {
                    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                    if let Some(inner) = ptr.as_mut() {
                        inner.pump_auto_hide(hwnd);
                    }
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_RBUTTONUP => {
                fire_puck_menu();
                LRESULT(0)
            }
            WM_CHALK_PLAY_WELCOME => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut()
                    && !DRAG_ACTIVE.load(Ordering::Relaxed)
                {
                    inner.motion.start_welcome();
                    inner.sync_motion_ui(hwnd);
                }
                LRESULT(0)
            }
            WM_CHALK_SET_AUTO_HIDE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    let enabled = wparam.0 != 0;
                    inner.motion.set_auto_hide(enabled);
                    if enabled {
                        let _ = SetTimer(
                            Some(hwnd),
                            PUCK_AUTOHIDE_TIMER,
                            PUCK_AUTOHIDE_FRAME_MS,
                            None,
                        );
                    } else {
                        let _ = KillTimer(Some(hwnd), PUCK_AUTOHIDE_TIMER);
                    }
                    inner.sync_motion_ui(hwnd);
                }
                LRESULT(0)
            }
            WM_CHALK_SET_USER_HIDDEN => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.motion.set_user_hidden(wparam.0 != 0);
                    if !inner.motion.accepts_drops() {
                        inner.disarm_catch_now();
                    }
                    inner.sync_visibility(hwnd);
                }
                LRESULT(0)
            }
            WM_CHALK_SET_VISIBLE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PuckInner;
                if let Some(inner) = ptr.as_mut() {
                    inner.motion.set_visible(wparam.0 != 0);
                    if !inner.motion.accepts_drops() {
                        inner.disarm_catch_now();
                    }
                    inner.sync_visibility(hwnd);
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
                    if !inner.notify_hwnd.0.is_null() {
                        let _ = PostMessageW(
                            Some(inner.notify_hwnd),
                            WM_CHALK_SET_CORNER,
                            wparam,
                            LPARAM(0),
                        );
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                unregister_mouse_sink(hwnd);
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
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY,
        SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible, SendMessageW};

    #[test]
    fn client_hit_test_is_inclusive_of_origin_exclusive_of_far_edge() {
        assert!(point_in_client(0, 0, 10, 10));
        assert!(point_in_client(9, 9, 10, 10));
        assert!(!point_in_client(10, 5, 10, 10));
        assert!(!point_in_client(-1, 5, 10, 10));
    }

    #[test]
    fn puck_click_fires_once_and_pause_hides_puck() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};
        static CLICKS: AtomicUsize = AtomicUsize::new(0);
        set_puck_click_handler(|| {
            CLICKS.fetch_add(1, Ordering::SeqCst);
        });

        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let puck = overlay.puck_hwnd();
        let centre = LPARAM(20 | (20 << 16));
        unsafe {
            // Release without a press on the puck: not a click.
            SendMessageW(puck, WM_LBUTTONUP, Some(WPARAM(0)), Some(centre));
            assert_eq!(CLICKS.load(Ordering::SeqCst), 0);
            // Press and release on the puck: one click.
            SendMessageW(puck, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(centre));
            SendMessageW(puck, WM_LBUTTONUP, Some(WPARAM(0)), Some(centre));
            assert_eq!(CLICKS.load(Ordering::SeqCst), 1);
            // Press on the puck, release outside it: no click.
            SendMessageW(puck, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(centre));
            SendMessageW(
                puck,
                WM_LBUTTONUP,
                Some(WPARAM(0)),
                Some(LPARAM(-5 & 0xFFFF)),
            );
            assert_eq!(CLICKS.load(Ordering::SeqCst), 1);
            // A second launch asks for the same card.
            SendMessageW(puck, WM_CHALK_SHOW_HINT, Some(WPARAM(0)), Some(LPARAM(0)));
            assert_eq!(CLICKS.load(Ordering::SeqCst), 2);

            assert!(IsWindowVisible(puck).as_bool());
            SendMessageW(puck, WM_CHALK_SET_VISIBLE, Some(WPARAM(0)), Some(LPARAM(0)));
            assert!(!IsWindowVisible(puck).as_bool());
            SendMessageW(puck, WM_CHALK_SET_VISIBLE, Some(WPARAM(1)), Some(LPARAM(0)));
            assert!(IsWindowVisible(puck).as_bool());
        }
        overlay.destroy_all();
    }

    unsafe extern "system" fn backdrop_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// Puts an opaque, desktop-coloured window behind the overlay so the saved
    /// screenshot is readable instead of picking up whatever happens to be on
    /// screen. Test-only; production never creates this window.
    fn create_screenshot_backdrop(rect: RECT) -> Option<HWND> {
        use windows::Win32::Foundation::COLORREF;

        unsafe {
            let hinstance = GetModuleHandleW(None).ok()?;
            let brush = CreateSolidBrush(COLORREF(0x00181A14));
            let class_name = w!("ChalkScreenshotBackdrop");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(backdrop_wnd_proc),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: brush,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!(""),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .ok()?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Some(hwnd)
        }
    }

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

    fn capture_screen_rect(rect: RECT) -> Option<(u32, u32, Vec<u8>)> {
        let width = (rect.right - rect.left).max(1);
        let height = (rect.bottom - rect.top).max(1);

        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return None;
            }
            let mem = CreateCompatibleDC(Some(screen));
            if mem.is_invalid() {
                ReleaseDC(None, screen);
                return None;
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp =
                CreateDIBSection(Some(screen), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let old = SelectObject(mem, hbmp.into());

            let copied = BitBlt(
                mem,
                0,
                0,
                width,
                height,
                Some(screen),
                rect.left,
                rect.top,
                SRCCOPY,
            )
            .is_ok();
            if !copied {
                SelectObject(mem, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(mem);
                ReleaseDC(None, screen);
                return None;
            }

            let mut rgba = vec![0u8; (width * height * 4) as usize];
            let src = std::slice::from_raw_parts(bits as *const u8, rgba.len());
            for i in (0..rgba.len()).step_by(4) {
                rgba[i] = src[i + 2];
                rgba[i + 1] = src[i + 1];
                rgba[i + 2] = src[i];
                rgba[i + 3] = 255;
            }

            SelectObject(mem, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);

            Some((width as u32, height as u32, rgba))
        }
    }

    #[test]
    fn saves_phase_2_wheel_screenshot() {
        let dir = std::env::temp_dir().join(format!("chalk-wheel-shot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // A small landscape sample so the drag ghost reads like a photo.
        let photo = dir.join("photo.png");
        {
            const W: u32 = 160;
            const H: u32 = 120;
            let mut pixels = Vec::with_capacity((W * H * 3) as usize);
            for y in 0..H {
                for x in 0..W {
                    let px = if y < 72 {
                        let t = y as f32 / 72.0;
                        let mut sky = [
                            (52.0 + (228.0 - 52.0) * t) as u8,
                            (72.0 + (174.0 - 72.0) * t) as u8,
                            (104.0 + (142.0 - 104.0) * t) as u8,
                        ];
                        let dx = x as f32 - 118.0;
                        let dy = y as f32 - 34.0;
                        if dx * dx + dy * dy < 13.0 * 13.0 {
                            sky = [250, 226, 150];
                        } else if (34..=72).contains(&y)
                            && (x as f32 - 58.0).abs() < (y - 34) as f32 * 0.85
                        {
                            sky = if y < 44 {
                                [232, 232, 220]
                            } else {
                                [55, 72, 80]
                            };
                        } else if (46..=72).contains(&y)
                            && (x as f32 - 116.0).abs() < (y - 46) as f32 * 1.05
                        {
                            sky = [44, 60, 66];
                        }
                        sky
                    } else if y < 96 {
                        let t = (y - 72) as f32 / 24.0;
                        [
                            (48.0 - 18.0 * t) as u8,
                            (74.0 - 26.0 * t) as u8,
                            (92.0 - 30.0 * t) as u8,
                        ]
                    } else {
                        [36, 48, 42]
                    };
                    pixels.extend_from_slice(&px);
                }
            }

            let file = std::fs::File::create(&photo).unwrap();
            let mut encoder = png::Encoder::new(file, W, H);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&pixels).unwrap();
        }

        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let center = wheel_center_px(Corner::BottomRight, work, dpi);
        // The mockup drops near the outer edge of 100 KB (about 195°, r≈190),
        // which keeps the drag thumb clear of the label.
        let cursor = ring_point(center, 195.0, 190.0, dpi);

        let backdrop_rect = {
            let wheel = wheel_window_rect(center, puck_rect(Corner::BottomRight, work, dpi), dpi);
            let thumb = thumb_window_rect(cursor, dpi);
            RECT {
                left: wheel.left.min(thumb.left),
                top: wheel.top.min(thumb.top),
                right: wheel.right.max(thumb.right),
                bottom: wheel.bottom.max(thumb.bottom),
            }
        };
        let backdrop = create_screenshot_backdrop(backdrop_rect);

        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        overlay.show_demo_wheel(vec![photo.clone()], cursor);
        // Let DWM composite the freshly raised thumb before capturing the screen.
        std::thread::sleep(std::time::Duration::from_millis(120));

        let mut wheel_rect = RECT::default();
        let mut thumb_rect = RECT::default();
        unsafe {
            GetWindowRect(overlay.wheel_hwnd(), &mut wheel_rect).expect("wheel rect");
            GetWindowRect(overlay.thumb_hwnd(), &mut thumb_rect).expect("thumb rect");
        }
        let rect = RECT {
            left: wheel_rect.left.min(thumb_rect.left),
            top: wheel_rect.top.min(thumb_rect.top),
            right: wheel_rect.right.max(thumb_rect.right),
            bottom: wheel_rect.bottom.max(thumb_rect.bottom),
        };

        let (width, height, rgba) = capture_screen_rect(rect).expect("capture screen region");
        let out_dir = std::env::var_os("CHALK_SHOT_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.clone());
        std::fs::create_dir_all(&out_dir).unwrap();
        let out = out_dir.join("phase-2-wheel.png");
        {
            let file = std::fs::File::create(&out).unwrap();
            let mut encoder = png::Encoder::new(file, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgba).unwrap();
        }
        eprintln!("chalk: wrote {}", out.display());

        overlay.destroy_all();
        if let Some(hwnd) = backdrop {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Phase 5 wheels. Writes to `CHALK_SHOT_DIR` when set (never into the
    /// repo from a test run), otherwise only checks that each wheel shows.
    #[test]
    fn shows_every_kind_of_wheel() {
        let dir = std::env::temp_dir().join(format!("chalk-wheels-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shot_dir = std::env::var_os("CHALK_SHOT_DIR").map(std::path::PathBuf::from);

        for (name, files) in [
            ("video", vec!["intro.mp4"]),
            ("pdf", vec!["resume.pdf"]),
            ("word", vec!["notes.docx"]),
            ("audio", vec!["talk.m4a"]),
            ("pdf-two", vec!["a.pdf", "b.pdf"]),
        ] {
            let paths: Vec<_> = files.iter().map(|f| dir.join(f)).collect();
            for p in &paths {
                std::fs::write(p, b"sample").unwrap();
            }
            let dpi = primary_monitor_dpi();
            let work = primary_work_area();
            let center = wheel_center_px(Corner::BottomRight, work, dpi);
            let cursor = ring_point(center, 195.0, 190.0, dpi);
            let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
            overlay.show_demo_wheel(paths, cursor);
            std::thread::sleep(std::time::Duration::from_millis(120));
            let frame = crate::overlay::paint::test_frames::take_rgba(overlay.wheel_hwnd());
            let (width, height, rgba) = frame.expect("wheel painted");
            assert!(
                rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 200),
                "{name} wheel painted something"
            );
            if let Some(out_dir) = &shot_dir {
                // Composite on a mid slate so the PNG reads like the mockups.
                let rgba: Vec<u8> = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| {
                        let a = p[3] as u32;
                        let mix = |c: u8, bg: u32| ((c as u32 * a + bg * (255 - a)) / 255) as u8;
                        [mix(p[0], 92), mix(p[1], 84), mix(p[2], 78), 255]
                    })
                    .collect();
                std::fs::create_dir_all(out_dir).unwrap();
                let file =
                    std::fs::File::create(out_dir.join(format!("{name}-wheel.png"))).unwrap();
                let mut encoder = png::Encoder::new(file, width, height);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&rgba)
                    .unwrap();
            }
            overlay.destroy_all();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn ring_point(center: POINT, deg: f32, r_dip: f32, dpi: u32) -> POINT {
        let radians = deg.to_radians();
        POINT {
            x: center.x + dip_to_px(r_dip * radians.cos(), dpi),
            y: center.y + dip_to_px(r_dip * radians.sin(), dpi),
        }
    }

    /// Screen point at the centre of the tile with `action` in the live
    /// session. The wheel may be rotated toward the drag entry (Fix 3), so
    /// tests must read `start_deg` back rather than assume the mockup angle.
    fn tile_point(overlay: &Overlay, action: ActionId, center: POINT, dpi: u32) -> POINT {
        let (n, start_deg, index) = {
            let ui = overlay.ui.borrow();
            let session = ui.session.as_ref().expect("session");
            let index = session
                .tiles
                .iter()
                .position(|tile| tile.id == action)
                .expect("tile for action");
            (session.tiles.len(), session.start_deg, index)
        };
        let angle = crate::overlay::hit::tile_center_deg(n, start_deg, index);
        ring_point(center, angle, 150.0, dpi)
    }

    #[test]
    fn drop_effects_follow_enabled_tiles_and_hub() {
        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let center = wheel_center_px(Corner::BottomRight, work, dpi);
        let photo = vec![PathBuf::from("photo.png")];

        // 100 KB must resolve to ImageFit100Kb wherever the aimed wheel put it.
        overlay.show_demo_wheel(photo.clone(), ring_point(center, 180.0, 190.0, dpi));
        let hundred_kb = tile_point(&overlay, ActionId::ImageFit100Kb, center, dpi);
        assert!(overlay.demo_drag_over(hundred_kb));
        let outcome = overlay.demo_drop_at(hundred_kb).expect("drop on 100 KB");
        assert_eq!(outcome.action, ActionId::ImageFit100Kb);
        assert_eq!(outcome.paths, photo);

        // The hub is inert: no effect and no action.
        overlay.show_demo_wheel(photo.clone(), center);
        assert!(!overlay.demo_drag_over(center));
        assert!(overlay.demo_drop_at(center).is_none());

        // Outside the ring there is no tile: no effect and no action.
        let outside = ring_point(center, -67.5, 260.0, dpi);
        overlay.show_demo_wheel(photo, outside);
        assert!(!overlay.demo_drag_over(outside));
        assert!(overlay.demo_drop_at(outside).is_none());

        overlay.destroy_all();
    }

    #[test]
    fn disabled_merge_is_muted_and_cancels_drop() {
        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let center = wheel_center_px(Corner::BottomRight, work, dpi);

        // Merge is disabled for a single PDF; find its (rotated) tile centre.
        overlay.show_demo_wheel(
            vec![PathBuf::from("resume.pdf")],
            ring_point(center, 180.0, 190.0, dpi),
        );
        let merge = {
            let ui = overlay.ui.borrow();
            let session = ui.session.as_ref().expect("session");
            let index = session
                .tiles
                .iter()
                .position(|tile| !tile.enabled)
                .expect("disabled tile");
            let angle =
                crate::overlay::hit::tile_center_deg(session.tiles.len(), session.start_deg, index);
            drop(ui);
            ring_point(center, angle, 150.0, dpi)
        };
        assert!(!overlay.demo_drag_over(merge));
        assert!(overlay.demo_drop_at(merge).is_none());

        // Cancel via DragLeave clears the session.
        overlay.show_demo_wheel(vec![PathBuf::from("resume.pdf")], merge);
        overlay.demo_drag_leave();
        assert!(overlay.demo_drop_at(merge).is_none());

        overlay.destroy_all();
    }

    fn fake_thumb_pixels() -> ThumbPixels {
        // 2x2 opaque blue, premultiplied BGRA.
        ThumbPixels {
            width: 2,
            height: 2,
            bgra: vec![
                255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
            ],
        }
    }

    #[test]
    fn thumb_decodes_async_and_only_live_session_results_apply() {
        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let center = wheel_center_px(Corner::BottomRight, work, dpi);
        let cursor = ring_point(center, 195.0, 190.0, dpi);
        overlay.show_demo_wheel(vec![PathBuf::from("photo.png")], cursor);

        // DragEnter returned without waiting on the shell decode.
        let (serial, rev) = {
            let ui = overlay.ui.borrow();
            let session = ui.session.as_ref().expect("session");
            assert!(session.thumb.is_none());
            assert!(session.thumb_gen >= 1);
            (session.serial, session.thumb_gen)
        };

        {
            let mut ui = overlay.ui.borrow_mut();
            let mut queue = ui.thumb_results.lock().unwrap();
            // A result for a different drag must be ignored.
            queue.push(ThumbResult {
                serial: serial + 999,
                rev,
                pixels: Some(fake_thumb_pixels()),
            });
            queue.push(ThumbResult {
                serial,
                rev,
                pixels: Some(fake_thumb_pixels()),
            });
            drop(queue);
            ui.pump_thumb_results();
        }

        assert!(
            overlay
                .ui
                .borrow()
                .session
                .as_ref()
                .expect("session")
                .thumb
                .is_some(),
            "thumbnail bitmap installed on the UI thread"
        );
        assert!(
            overlay.ui.borrow().thumb_results.lock().unwrap().is_empty(),
            "stale results drained"
        );

        overlay.demo_drag_leave();
        overlay.destroy_all();
    }

    #[test]
    fn wheel_reflows_on_dpi_and_display_change() {
        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let center = wheel_center_px(Corner::BottomRight, work, dpi);
        let cursor = ring_point(center, 180.0, 150.0, dpi);
        overlay.show_demo_wheel(vec![PathBuf::from("photo.png")], cursor);

        // Install a fake thumbnail so the DPI-change re-decode is observable.
        {
            let mut ui = overlay.ui.borrow_mut();
            let (serial, rev) = {
                let session = ui.session.as_ref().expect("session");
                (session.serial, session.thumb_gen)
            };
            ui.thumb_results.lock().unwrap().push(ThumbResult {
                serial,
                rev,
                pixels: Some(fake_thumb_pixels()),
            });
            ui.pump_thumb_results();
        }
        assert!(
            overlay
                .ui
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .thumb
                .is_some()
        );

        let wheel = overlay.wheel_hwnd();

        // 150% DPI: the wheel, thumb and hit geometry move to the 144-DPI
        // work-area layout; the session survives.
        let gen_before = overlay.ui.borrow().session.as_ref().unwrap().thumb_gen;
        unsafe {
            SendMessageW(
                wheel,
                WM_DPICHANGED,
                Some(WPARAM((144 << 16) | 144)),
                Some(LPARAM(0)),
            );
        }
        {
            let ui = overlay.ui.borrow();
            let session = ui.session.as_ref().expect("session after DPI change");
            assert_eq!(session.dpi, 144);
            let work = primary_work_area();
            let puck = puck_rect(Corner::BottomRight, work, 144);
            assert_eq!(
                session.center,
                wheel_center_px(Corner::BottomRight, work, 144)
            );
            assert_eq!(
                session.win_rect,
                wheel_window_rect(session.center, puck, 144)
            );
            assert_eq!(session.thumb_rect, thumb_window_rect(session.cursor, 144));
            assert!(session.thumb.is_none(), "stale-DPI bitmap dropped");
            assert_eq!(
                session.thumb_gen,
                gen_before + 1,
                "thumbnail re-decode queued"
            );
        }
        let mut actual = RECT::default();
        unsafe {
            GetWindowRect(wheel, &mut actual).expect("wheel rect after DPI change");
        }
        assert_eq!(
            actual,
            overlay.ui.borrow().session.as_ref().unwrap().win_rect
        );

        // A display change re-reads the real window DPI and work area.
        unsafe {
            SendMessageW(wheel, WM_DISPLAYCHANGE, Some(WPARAM(32)), Some(LPARAM(0)));
        }
        {
            let ui = overlay.ui.borrow();
            let session = ui.session.as_ref().expect("session after display change");
            let dpi = window_dpi(wheel);
            assert_eq!(session.dpi, dpi);
            let work = primary_work_area();
            let puck = puck_rect(Corner::BottomRight, work, dpi);
            assert_eq!(
                session.win_rect,
                wheel_window_rect(session.center, puck, dpi)
            );
        }

        overlay.demo_drag_leave();
        overlay.destroy_all();
    }

    #[test]
    fn drop_handoff_between_catch_and_wheel_preserves_session_and_honors_hide() {
        let overlay = Overlay::create(Corner::BottomRight).expect("create overlay");
        let dpi = primary_monitor_dpi();
        let work = primary_work_area();
        let center = wheel_center_px(Corner::BottomRight, work, dpi);
        let cursor = ring_point(center, 180.0, 160.0, dpi);
        let photo = vec![PathBuf::from("photo.png")];
        let catch_hwnd = overlay.catch_hwnd().0 as isize;
        let wheel_hwnd = overlay.wheel_hwnd().0 as isize;

        let (initial_serial, initial_start) = {
            let mut ui = overlay.ui.borrow_mut();
            ui.animations = false;
            assert!(ui.drag_enter_from(catch_hwnd, photo.clone(), cursor));
            let s = ui.session.as_ref().expect("session after catch enter");
            (s.serial, s.start_deg)
        };

        // OLE moves from catch_hwnd to wheel_hwnd: Leave(catch) then Enter(wheel).
        {
            let mut ui = overlay.ui.borrow_mut();
            ui.drag_leave_from(catch_hwnd);
            assert!(ui.drag_enter_from(wheel_hwnd, photo.clone(), cursor));
            // Deferred WM_CHALK_DRAG_LEAVE arrives after wheel already took ownership.
            ui.handle_deferred_drag_leave();
            let s = ui
                .session
                .as_ref()
                .expect("session preserved across handoff");
            assert_eq!(s.serial, initial_serial);
            assert_eq!(s.start_deg, initial_start);
        }

        // Hidden/paused drops must be rejected and any live session closed.
        unsafe {
            SendMessageW(
                overlay.wheel_hwnd(),
                WM_CHALK_SET_ACCEPTS_DROPS,
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            );
        }
        {
            let mut ui = overlay.ui.borrow_mut();
            assert!(ui.session.is_none());
            assert!(!ui.drag_enter_from(catch_hwnd, photo, cursor));
        }

        // Corner changes propagate to WheelUi too.
        unsafe {
            SendMessageW(
                overlay.wheel_hwnd(),
                WM_CHALK_SET_CORNER,
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            );
        }
        assert_eq!(overlay.ui.borrow().corner, Corner::TopLeft);

        overlay.destroy_all();
    }
}
