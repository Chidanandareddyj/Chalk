use crate::engine::commit::{Committed, file_identity};
use std::path::Path;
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
pub(crate) fn undo_outputs(outputs: &[Committed]) -> Result<(), String> {
    if outputs.is_empty() {
        return Err("No output to undo.".into());
    }
    // Check the entire batch before recycling any of it. Check each path
    // again just before calling the Shell in case an earlier item took time.
    let verify = |output: &Committed| {
        if output.identity.is_none() || file_identity(&output.path) != output.identity {
            return Err("An output was moved or replaced.".to_string());
        }
        Ok(())
    };
    outputs.iter().try_for_each(verify)?;
    for output in outputs {
        verify(output)?;
        recycle(&output.path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::commit::JobCancellation;
    use std::fs;

    #[test]
    fn undo_refuses_a_replacement_before_touching_any_of_the_batch() {
        let dir = std::env::temp_dir().join(format!("chalk-undo-swap-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let job = JobCancellation::new();
        let part = dir.join("new.part");
        for name in ["one.jpg", "two.jpg"] {
            fs::write(&part, b"created").unwrap();
            job.commit_part_file(&part, &dir.join(name)).unwrap();
        }
        let second = dir.join("two.jpg");
        fs::rename(&second, dir.join("moved.jpg")).unwrap();
        fs::write(&second, b"replacement").unwrap();
        assert!(undo_outputs(&job.committed_outputs()).is_err());
        assert_eq!(fs::read(dir.join("one.jpg")).unwrap(), b"created");
        assert_eq!(fs::read(&second).unwrap(), b"replacement");
        fs::remove_dir_all(dir).unwrap();
    }
}
