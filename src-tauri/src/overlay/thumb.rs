//! Drag-ghost thumbnail via the Windows shell, decoded through WIC.
//!
//! `IShellItemImageFactory::GetImage` gives the same cached thumbnail Explorer
//! already shows. No file bytes are read on the drag path beyond what the shell
//! and WIC decode, and nothing is uploaded.
//!
//! See SPEC.md §4 (drag ghost) and §8.2.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1RenderTarget, D2D1_BITMAP_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    IWICImagingFactory, CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA,
    WICBitmapDitherTypeNone, WICBitmapIgnoreAlpha, WICBitmapPaletteTypeCustom,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK};

/// Loads a shell thumbnail for `path` and wraps it in a Direct2D bitmap.
///
/// `pixel_w`/`pixel_h` are the requested thumbnail size in physical pixels.
/// Returns `None` when the shell has no image (the painter then draws a plain
/// slate placeholder) or COM is unavailable.
pub fn load_thumbnail(
    rt: &ID2D1RenderTarget,
    path: &Path,
    pixel_w: i32,
    pixel_h: i32,
) -> Option<ID2D1Bitmap> {
    unsafe { load_thumbnail_inner(rt, path, pixel_w, pixel_h) }
}

unsafe fn load_thumbnail_inner(
    rt: &ID2D1RenderTarget,
    path: &Path,
    pixel_w: i32,
    pixel_h: i32,
) -> Option<ID2D1Bitmap> {
    let path_wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let item: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(path_wide.as_ptr()), None) }.ok()?;

    let hbitmap = unsafe {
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
    .ok()?;

    let result = (|| -> windows::core::Result<ID2D1Bitmap> {
        let wic: IWICImagingFactory = unsafe {
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
        }?;
        let source = unsafe {
            wic.CreateBitmapFromHBITMAP(hbitmap, HPALETTE::default(), WICBitmapIgnoreAlpha)
        }?;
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
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            rt.CreateBitmapFromWicBitmap(&converter, Some(std::ptr::from_ref(&props)))
        }
    })();
    if let Err(err) = &result {
        eprintln!("chalk: shell thumbnail decode failed for {path:?}: {err}");
    }

    unsafe {
        let _ = DeleteObject(hbitmap.into());
    }

    result.ok()
}
