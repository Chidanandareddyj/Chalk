//! Drag-ghost thumbnail via the Windows shell, decoded through WIC.
//!
//! `IShellItemImageFactory::GetImage` gives the same cached thumbnail Explorer
//! already shows. No file bytes are read on the drag path beyond what the shell
//! and WIC decode, and nothing is uploaded.
//!
//! The decode runs on a worker thread (`decode_thumbnail_pixels`) so
//! `DragEnter` never waits on the shell; the UI thread turns the returned
//! pixels into a Direct2D bitmap, because the D2D factory is single-threaded
//! and bound to the UI thread.
//!
//! See SPEC.md §4 (drag ghost) and §8.2.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICFormatConverter,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapIgnoreAlpha, WICBitmapPaletteTypeCustom,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
};
use windows::core::PCWSTR;

/// Premultiplied BGRA pixels ready for `ID2D1RenderTarget::CreateBitmap`.
pub struct ThumbPixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Worker-thread thumbnail decode: shell `HBITMAP` -> WIC -> raw PBGRA pixels.
///
/// Runs entirely off the UI/COM drag path and touches no Direct2D objects, so
/// it is safe on any thread. The caller hands the pixels back to the UI
/// thread, which owns the single-threaded D2D factory.
pub fn decode_thumbnail_pixels(path: &Path, pixel_w: i32, pixel_h: i32) -> Option<ThumbPixels> {
    // The worker owns its own STA. S_FALSE / RPC_E_CHANGED_MODE are fine: the
    // shell calls below either work or fail and map to `None`.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    unsafe { decode_thumbnail_pixels_inner(path, pixel_w, pixel_h) }
}

unsafe fn decode_thumbnail_pixels_inner(
    path: &Path,
    pixel_w: i32,
    pixel_h: i32,
) -> Option<ThumbPixels> {
    let hbitmap = unsafe { shell_thumbnail_hbitmap(path, pixel_w, pixel_h) }?;

    let result = (|| -> windows::core::Result<ThumbPixels> {
        let converter = unsafe { wic_pbgra_converter(hbitmap) }?;
        let mut width = 0u32;
        let mut height = 0u32;
        unsafe { converter.GetSize(&mut width, &mut height) }?;
        if width == 0 || height == 0 {
            return Err(windows::core::Error::new(
                windows::core::HRESULT(-1),
                "empty thumbnail",
            ));
        }
        let stride = width * 4;
        let mut bgra = vec![0u8; (stride * height) as usize];
        unsafe { converter.CopyPixels(std::ptr::null(), stride, &mut bgra) }?;
        Ok(ThumbPixels {
            width,
            height,
            bgra,
        })
    })();
    if let Err(err) = &result {
        eprintln!("chalk: shell thumbnail pixel decode failed for {path:?}: {err}");
    }

    unsafe {
        let _ = DeleteObject(hbitmap.into());
    }

    result.ok()
}

/// `IShellItemImageFactory::GetImage` for `path`, or `None` when the shell has
/// no thumbnail. The caller owns the returned `HBITMAP`.
unsafe fn shell_thumbnail_hbitmap(path: &Path, pixel_w: i32, pixel_h: i32) -> Option<HBITMAP> {
    let path_wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let item: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(path_wide.as_ptr()), None) }.ok()?;

    unsafe {
        item.GetImage(
            SIZE {
                cx: pixel_w.max(1),
                cy: pixel_h.max(1),
            },
            SIIGBF_BIGGERSIZEOK,
        )
    }
    .map_err(|err| {
        eprintln!("chalk: shell thumbnail GetImage failed for {path:?}: {err}");
        err
    })
    .ok()
}

/// WIC converter that turns an `HBITMAP` into premultiplied 32bpp PBGRA.
unsafe fn wic_pbgra_converter(hbitmap: HBITMAP) -> windows::core::Result<IWICFormatConverter> {
    let wic: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }?;
    let source =
        unsafe { wic.CreateBitmapFromHBITMAP(hbitmap, HPALETTE::default(), WICBitmapIgnoreAlpha) }?;
    let converter = unsafe { wic.CreateFormatConverter() }?;
    unsafe {
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
    }
    Ok(converter)
}
