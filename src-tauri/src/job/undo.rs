#![allow(dead_code)]
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FileOperation, IFileOperation, IShellItem,
    SHCreateItemFromParsingName,
};
use windows::core::{HRESULT, PCWSTR};

pub fn recycle(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uninit = init.is_ok();
        if init.is_err() && init != HRESULT(0x80010106u32 as i32) {
            return Err(format!("COM initialization: {init}"));
        }
        struct ComUninit(bool);
        impl Drop for ComUninit {
            fn drop(&mut self) {
                if self.0 {
                    unsafe {
                        CoUninitialize();
                    }
                }
            }
        }
        let _guard = ComUninit(uninit);
        let op: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT)
            .map_err(|e| e.to_string())?;
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).map_err(|e| e.to_string())?;
        op.DeleteItem(&item, None).map_err(|e| e.to_string())?;
        op.PerformOperations().map_err(|e| e.to_string())?;
        let aborted = op
            .GetAnyOperationsAborted()
            .map_err(|e| e.to_string())?
            .as_bool();
        if aborted {
            return Err("Recycle operation was aborted".into());
        }
    }
    Ok(())
}
pub fn undo_outputs(outputs: &[PathBuf]) -> Result<(), String> {
    for path in outputs {
        if path.exists() {
            recycle(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}
