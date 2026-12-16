use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

#[repr(C)]
struct ItemIdList {
    _private: [u8; 0],
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHParseDisplayName(
        name: PCWSTR,
        bind_ctx: *mut std::ffi::c_void,
        pidl: *mut *mut ItemIdList,
        attrs: u32,
        out_attrs: *mut u32,
    ) -> i32;
    fn SHOpenFolderAndSelectItems(
        folder: *const ItemIdList,
        count: u32,
        children: *const *const ItemIdList,
        flags: u32,
    ) -> i32;
    fn ILFindLastID(pidl: *const ItemIdList) -> *mut ItemIdList;
    fn ILFree(pidl: *mut ItemIdList);
}

pub fn open(path: &Path) -> Result<(), String> {
    let path = wide(path.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            Some(HWND::default()),
            w!("open"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(format!("ShellExecuteW failed: {}", result.0 as isize))
    } else {
        Ok(())
    }
}
pub fn show_in_explorer(path: &Path) -> Result<(), String> {
    show_multiple_in_explorer(&[path.to_path_buf()])
}
pub fn show_multiple_in_explorer(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No files to show".into());
    }
    if try_select_with_shell(paths) {
        return Ok(());
    }
    let mut cmd = String::from("/select,");
    cmd.push_str(
        &paths
            .iter()
            .map(|p| format!("\"{}\"", p.display()))
            .collect::<Vec<_>>()
            .join(" "),
    );
    let exe = wide(std::ffi::OsStr::new("explorer.exe"));
    let args = wide(std::ffi::OsStr::new(&cmd));
    let result = unsafe {
        ShellExecuteW(
            Some(HWND::default()),
            w!("open"),
            PCWSTR(exe.as_ptr()),
            PCWSTR(args.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(format!("Explorer launch failed: {}", result.0 as isize))
    } else {
        Ok(())
    }
}
fn try_select_with_shell(paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let Some(parent) = paths[0].parent() else {
        return false;
    };
    if paths.iter().any(|p| p.parent() != Some(parent)) {
        return false;
    }
    let parent_wide = wide(parent.as_os_str());
    unsafe {
        let mut folder = std::ptr::null_mut();
        if SHParseDisplayName(
            PCWSTR(parent_wide.as_ptr()),
            std::ptr::null_mut(),
            &mut folder,
            0,
            std::ptr::null_mut(),
        ) < 0
            || folder.is_null()
        {
            return false;
        }
        let mut full_pidls = Vec::with_capacity(paths.len());
        let mut children = Vec::with_capacity(paths.len());
        let mut parsed = true;
        for path in paths {
            let path_wide = wide(path.as_os_str());
            let mut full = std::ptr::null_mut();
            if SHParseDisplayName(
                PCWSTR(path_wide.as_ptr()),
                std::ptr::null_mut(),
                &mut full,
                0,
                std::ptr::null_mut(),
            ) < 0
                || full.is_null()
            {
                parsed = false;
                break;
            }
            let child = ILFindLastID(full);
            if child.is_null() {
                ILFree(full);
                parsed = false;
                break;
            }
            full_pidls.push(full);
            children.push(child.cast_const());
        }
        let result = parsed
            && SHOpenFolderAndSelectItems(folder, children.len() as u32, children.as_ptr(), 0) >= 0;
        for pidl in full_pidls {
            ILFree(pidl);
        }
        ILFree(folder);
        result
    }
}
pub fn copy_files(owner: HWND, paths: &[PathBuf]) -> Result<(), String> {
    if paths.iter().any(|p| !p.is_file()) {
        return Err("A file is no longer available.".into());
    }
    let bytes = build_hdrop_bytes(paths)?;
    unsafe {
        // EmptyClipboard with a null owner can make SetClipboardData fail.
        OpenClipboard(Some(owner)).map_err(|e| format!("OpenClipboard: {e}"))?;
        struct Close;
        impl Drop for Close {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseClipboard();
                }
            }
        }
        let _close = Close;
        let mem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())
            .map_err(|e| format!("GlobalAlloc: {e}"))?;
        let ptr = GlobalLock(mem);
        if ptr.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err("GlobalLock failed".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(mem);
        // Prepare all data before clearing the clipboard. Ownership of
        // the allocation transfers to Windows only on success.
        if let Err(e) =
            EmptyClipboard().and_then(|_| SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(mem.0))))
        {
            let _ = GlobalFree(Some(mem));
            return Err(e.to_string());
        }
    }
    Ok(())
}
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(Some(0)).collect()
}
fn build_hdrop_bytes(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    if paths.is_empty() {
        return Err("No files to copy".into());
    }
    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }
    let mut list = Vec::<u16>::new();
    for path in paths {
        list.extend(wide(path.as_os_str()));
    }
    list.push(0);
    let header = std::mem::size_of::<DropFiles>();
    let mut bytes = vec![0; header + list.len() * 2];
    let drop = DropFiles {
        p_files: header as u32,
        pt_x: 0,
        pt_y: 0,
        f_nc: 0,
        f_wide: 1,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(
            (&drop as *const DropFiles).cast::<u8>(),
            bytes.as_mut_ptr(),
            header,
        );
        std::ptr::copy_nonoverlapping(
            list.as_ptr().cast::<u8>(),
            bytes.as_mut_ptr().add(header),
            list.len() * 2,
        );
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::build_hdrop_bytes;
    use std::path::PathBuf;
    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }
    #[test]
    fn hdrop_header_and_utf16_paths_are_well_formed() {
        let bytes =
            build_hdrop_bytes(&[PathBuf::from(r"C:\a.txt"), PathBuf::from(r"D:\b.txt")]).unwrap();
        let h = std::mem::size_of::<DropFiles>();
        let d = unsafe { &*(bytes.as_ptr().cast::<DropFiles>()) };
        assert_eq!(d.p_files as usize, h);
        assert_eq!(d.f_wide, 1);
        assert_eq!(d.f_nc, 0);
        let u: Vec<u16> = bytes[h..]
            .chunks(2)
            .map(|b| u16::from_ne_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(String::from_utf16(&u[..8]).unwrap(), r"C:\a.txt");
        assert_eq!(u[8], 0);
        assert_eq!(String::from_utf16(&u[9..17]).unwrap(), r"D:\b.txt");
        assert_eq!(&u[17..], &[0, 0]);
    }
}
