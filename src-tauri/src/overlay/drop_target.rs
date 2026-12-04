//! `IDropTarget` on the puck and the wheel. See SPEC.md §8.2.
//!
//! No WebView, JS, or IPC runs on the drag path. `DragEnter` reads only the
//! `CF_HDROP` file-name list (or `FileNameW` as a fallback) and lets the
//! catalog pick a wheel; file bytes are never read here.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{HGLOBAL, POINT, POINTL};
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Ref, implement, w};

use crate::overlay::window::{DropHandler, WheelUi};

/// `IDropTarget` implementation shared by the puck and wheel HWNDs.
#[implement(IDropTarget)]
pub struct DropTarget {
    /// Native window this `IDropTarget` is registered on (`puck`, `wheel`, or `catch`).
    hwnd: isize,
    /// Shared wheel UI. `Rc<RefCell>` is sound because OLE delivers every
    /// `IDropTarget` callback on the STA thread that called `RegisterDragDrop`.
    ui: Rc<RefCell<WheelUi>>,
    handler: Option<DropHandler>,
}

impl DropTarget {
    /// Creates a COM drop target bound to `hwnd` that drives the shared wheel UI.
    pub fn create(
        hwnd: isize,
        ui: Rc<RefCell<WheelUi>>,
        handler: Option<DropHandler>,
    ) -> IDropTarget {
        let target: DropTarget = DropTarget { hwnd, ui, handler };
        target.into()
    }
}

fn point_from(pointl: &POINTL) -> POINT {
    POINT {
        x: pointl.x,
        y: pointl.y,
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<'_, IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let paths = pdataobj.as_ref().map(hdrop_paths).unwrap_or_default();
        let mut ui = match self.ui.try_borrow_mut() {
            Ok(ui) => ui,
            Err(_) => {
                unsafe { *pdweffect = DROPEFFECT_NONE };
                return Ok(());
            }
        };

        if ui.drag_enter_from(self.hwnd, paths, point_from(pt)) {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        } else {
            unsafe { *pdweffect = DROPEFFECT_NONE };
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let mut ui = match self.ui.try_borrow_mut() {
            Ok(ui) => ui,
            Err(_) => {
                unsafe { *pdweffect = DROPEFFECT_NONE };
                return Ok(());
            }
        };

        if ui.drag_over(point_from(pt)) {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        } else {
            unsafe { *pdweffect = DROPEFFECT_NONE };
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if let Ok(mut ui) = self.ui.try_borrow_mut() {
            ui.drag_leave_from(self.hwnd);
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<'_, IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let paths = pdataobj.as_ref().map(hdrop_paths).unwrap_or_default();
        let mut ui = match self.ui.try_borrow_mut() {
            Ok(ui) => ui,
            Err(_) => {
                unsafe { *pdweffect = DROPEFFECT_NONE };
                return Ok(());
            }
        };

        match ui.finish_drop(paths, point_from(pt)) {
            Some(outcome) => {
                // Phase 2 stops here: log the action, do not convert yet.
                eprintln!(
                    "chalk: drop action {:?} on {} file(s): {}",
                    outcome.action,
                    outcome.paths.len(),
                    outcome
                        .paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                drop(ui);
                if let Some(handler) = &self.handler {
                    handler(outcome);
                }
                unsafe { *pdweffect = DROPEFFECT_COPY };
            }
            None => unsafe { *pdweffect = DROPEFFECT_NONE },
        }
        Ok(())
    }
}

/// Reads the dragged file paths from `CF_HDROP`, falling back to `FileNameW`.
pub fn hdrop_paths(data: &IDataObject) -> Vec<PathBuf> {
    if let Some(paths) = unsafe { hdrop_from_medium(data) } {
        return paths;
    }
    unsafe { filename_w_path(data) }.unwrap_or_default()
}

unsafe fn hdrop_from_medium(data: &IDataObject) -> Option<Vec<PathBuf>> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };

    let mut medium: STGMEDIUM = unsafe { data.GetData(&format) }.ok()?;
    let hdrop = unsafe { HDROP(medium.u.hGlobal.0) };

    let mut paths = Vec::new();
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    for index in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, index, None) };
        if len == 0 {
            continue;
        }
        let mut buffer = vec![0u16; len as usize + 1];
        let written = unsafe { DragQueryFileW(hdrop, index, Some(&mut buffer)) };
        if written == 0 {
            continue;
        }
        paths.push(PathBuf::from(String::from_utf16_lossy(
            &buffer[..written as usize],
        )));
    }

    unsafe { ReleaseStgMedium(&mut medium) };
    Some(paths)
}

unsafe fn filename_w_path(data: &IDataObject) -> Option<Vec<PathBuf>> {
    let cf = unsafe { RegisterClipboardFormatW(w!("FileNameW")) };
    if cf == 0 {
        return None;
    }

    let format = FORMATETC {
        cfFormat: cf as u16,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };

    let mut medium: STGMEDIUM = unsafe { data.GetData(&format) }.ok()?;
    let hglobal: HGLOBAL = unsafe { medium.u.hGlobal };
    let lock = unsafe { GlobalLock(hglobal) };
    let paths = if lock.is_null() {
        None
    } else {
        let size = unsafe { GlobalSize(hglobal) } as usize / 2;
        let wide = unsafe { std::slice::from_raw_parts(lock as *const u16, size) };
        let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        unsafe {
            let _ = GlobalUnlock(hglobal);
        }
        let text = String::from_utf16_lossy(&wide[..end]);
        if text.is_empty() {
            None
        } else {
            Some(vec![PathBuf::from(text)])
        }
    };

    unsafe { ReleaseStgMedium(&mut medium) };
    paths
}

#[cfg(test)]
mod tests {
    use super::DropTarget;

    #[test]
    fn drop_target_constructor_has_the_com_interface_shape() {
        // A wheel UI cannot exist without HWNDs, so just check the constructor
        // signature that `Overlay` uses.
        fn assert_ctor(
            _: fn(
                isize,
                std::rc::Rc<std::cell::RefCell<crate::overlay::window::WheelUi>>,
                Option<crate::overlay::window::DropHandler>,
            ) -> windows::Win32::System::Ole::IDropTarget,
        ) {
        }
        assert_ctor(DropTarget::create);
    }
}
