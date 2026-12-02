//! Private DirectWrite fonts from bundled TTF/OTF.
//!
//! The five OFL files in `src-tauri/assets/fonts/` are compiled into the binary
//! with `include_bytes!` and registered on a private in-memory font collection,
//! so Fraunces, Atkinson Hyperlegible, and Space Mono resolve with no install
//! step. See SPEC.md §4 (fonts), §8.4 (paint), and §16.

// Nothing outside this module (and its tests) calls into it yet: `paint.rs`
// starts consuming `PrivateFonts` in Phase 2.
#![allow(dead_code)]

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE, DWRITE_FONT_WEIGHT,
    DWriteCreateFactory, IDWriteFactory5, IDWriteFontCollection, IDWriteInMemoryFontFileLoader,
    IDWriteTextFormat,
};
use windows::core::{BOOL, Interface, PCWSTR, Result, w};

/// Fraunces Italic (OFL): the `makes photo-100kb.jpg` caption and `Done.` (SPEC.md §4).
const FRAUNCES_ITALIC: &[u8] = include_bytes!("../../assets/fonts/Fraunces-Italic.ttf");
/// Atkinson Hyperlegible Regular (OFL): UI text.
const ATKINSON_REGULAR: &[u8] =
    include_bytes!("../../assets/fonts/AtkinsonHyperlegible-Regular.ttf");
/// Atkinson Hyperlegible Bold (OFL): UI emphasis.
const ATKINSON_BOLD: &[u8] = include_bytes!("../../assets/fonts/AtkinsonHyperlegible-Bold.ttf");
/// Space Mono Regular (OFL): sizes, timers, group labels.
const SPACE_MONO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/SpaceMono-Regular.ttf");
/// Space Mono Bold (OFL): sizes, timers, group labels.
const SPACE_MONO_BOLD: &[u8] = include_bytes!("../../assets/fonts/SpaceMono-Bold.ttf");

/// Every bundled face, in registration order.
const FONT_FILES: [&[u8]; 5] = [
    FRAUNCES_ITALIC,
    ATKINSON_REGULAR,
    ATKINSON_BOLD,
    SPACE_MONO_REGULAR,
    SPACE_MONO_BOLD,
];

/// SPEC.md §4 asks callers to use `Fraunces`, but `Fraunces-Italic.ttf` is a
/// variable font whose name table reports the family as `Fraunces 9pt` (plus
/// `Fraunces 9pt SuperSoft` for the Thin instance). Map the SPEC name onto the
/// name DirectWrite actually reports.
const FAMILY_ALIASES: &[(&str, &str)] = &[("Fraunces", "Fraunces 9pt")];

/// Owns a private DirectWrite font collection built from the bundled files.
///
/// Keep it alive for as long as any `IDWriteTextFormat` created from
/// [`PrivateFonts::text_format`] is in use: dropping it unregisters the
/// in-memory loader that keeps the font data alive.
pub struct PrivateFonts {
    pub factory: IDWriteFactory5,
    pub collection: IDWriteFontCollection,
    loader: IDWriteInMemoryFontFileLoader,
}

impl Drop for PrivateFonts {
    fn drop(&mut self) {
        // Best effort: the shared factory may already be shutting down.
        let _ = unsafe { self.factory.UnregisterFontFileLoader(&self.loader) };
    }
}

/// Loads the five bundled TTFs into a private DirectWrite font collection.
pub fn load_private_fonts() -> Result<PrivateFonts> {
    let factory = unsafe { DWriteCreateFactory::<IDWriteFactory5>(DWRITE_FACTORY_TYPE_SHARED)? };

    let loader = unsafe { factory.CreateInMemoryFontFileLoader()? };
    unsafe { factory.RegisterFontFileLoader(&loader)? };

    let collection = match build_collection(&factory, &loader) {
        Ok(collection) => collection,
        Err(err) => {
            // Never leave the loader registered if the collection failed.
            let _ = unsafe { factory.UnregisterFontFileLoader(&loader) };
            return Err(err);
        }
    };

    Ok(PrivateFonts {
        factory,
        collection,
        loader,
    })
}

impl PrivateFonts {
    /// Creates a text format bound to this private collection, locale `en-US`.
    pub fn text_format(
        &self,
        family: &str,
        weight: DWRITE_FONT_WEIGHT,
        style: DWRITE_FONT_STYLE,
        size_dip: f32,
    ) -> Result<IDWriteTextFormat> {
        let family = self.resolve_family(family);
        let family_wide = wide(family);
        unsafe {
            self.factory.CreateTextFormat(
                PCWSTR(family_wide.as_ptr()),
                Some(&self.collection),
                weight,
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                size_dip,
                w!("en-US"),
            )
        }
    }

    /// True when `family` resolves in the private collection (exactly or via
    /// [`FAMILY_ALIASES`]).
    pub fn has_family(&self, family: &str) -> bool {
        self.find_family(self.resolve_family(family))
    }

    /// Exact family lookup in the private collection.
    fn find_family(&self, family: &str) -> bool {
        let family_wide = wide(family);
        let mut index = 0u32;
        let mut exists = BOOL::default();
        // DirectWrite reports "not found" either as E_NOTFOUND or S_OK +
        // `exists == FALSE`, so check both.
        let found = unsafe {
            self.collection
                .FindFamilyName(PCWSTR(family_wide.as_ptr()), &mut index, &mut exists)
        };
        found.is_ok() && exists.as_bool()
    }

    /// The family name to hand to DirectWrite: the exact match when the
    /// collection has it, otherwise the known alias.
    fn resolve_family<'a>(&self, family: &'a str) -> &'a str {
        if self.find_family(family) {
            return family;
        }
        FAMILY_ALIASES
            .iter()
            .find(|(from, _)| *from == family)
            .map_or(family, |(_, to)| *to)
    }
}

/// Builds the private collection from the bundled files (SPEC.md §8.4).
fn build_collection(
    factory: &IDWriteFactory5,
    loader: &IDWriteInMemoryFontFileLoader,
) -> Result<IDWriteFontCollection> {
    let builder = unsafe { factory.CreateFontSetBuilder()? };

    for bytes in FONT_FILES {
        // The slices are `'static` (from `include_bytes!`), so no owner object
        // is needed to keep the font data alive.
        let font_file = unsafe {
            loader.CreateInMemoryFontFileReference(
                factory,
                bytes.as_ptr().cast(),
                bytes.len() as u32,
                None,
            )?
        };
        unsafe { builder.AddFontFile(&font_file)? };
    }

    let font_set = unsafe { builder.CreateFontSet()? };
    let collection = unsafe { factory.CreateFontCollectionFromFontSet(&font_set)? };
    collection.cast()
}

/// UTF-16 with a trailing NUL, for `PCWSTR` parameters.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    };

    #[test]
    fn load_private_fonts_succeeds() {
        let fonts = load_private_fonts().expect("bundled fonts should load");
        let count = unsafe { fonts.collection.GetFontFamilyCount() };
        assert!(count >= 3, "expected at least 3 families, got {count}");
    }

    #[test]
    fn all_three_family_names_resolve() {
        let fonts = load_private_fonts().expect("bundled fonts should load");
        assert!(fonts.has_family("Fraunces"), "Fraunces not found");
        assert!(
            fonts.has_family("Atkinson Hyperlegible"),
            "Atkinson Hyperlegible not found"
        );
        assert!(fonts.has_family("Space Mono"), "Space Mono not found");
    }

    #[test]
    fn creates_required_text_formats() {
        let fonts = load_private_fonts().expect("bundled fonts should load");

        fonts
            .text_format(
                "Fraunces",
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_ITALIC,
                21.0,
            )
            .expect("Fraunces italic 21dip");
        fonts
            .text_format(
                "Atkinson Hyperlegible",
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                19.0,
            )
            .expect("Atkinson bold 19dip");
        fonts
            .text_format(
                "Space Mono",
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                20.0,
            )
            .expect("Space Mono bold 20dip");
        fonts
            .text_format(
                "Space Mono",
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                10.0,
            )
            .expect("Space Mono regular 10dip");
    }

    /// Diagnostic: prints the family name, weights, and styles DirectWrite
    /// actually reports for each bundled file (run with `-- --nocapture`).
    #[test]
    fn reports_directwrite_family_names() {
        let fonts = load_private_fonts().expect("bundled fonts should load");
        let count = unsafe { fonts.collection.GetFontFamilyCount() };
        eprintln!("DirectWrite reports {count} font families:");

        for index in 0..count {
            let family = unsafe { fonts.collection.GetFontFamily(index) }.expect("font family");
            let names = unsafe { family.GetFamilyNames() }.expect("family names");

            let len = unsafe { names.GetStringLength(0) }.expect("name length") as usize;
            let mut buffer = vec![0u16; len + 1];
            unsafe { names.GetString(0, &mut buffer) }.expect("name string");
            let name = String::from_utf16_lossy(&buffer[..len]);

            let face_count = unsafe { family.GetFontCount() };
            let mut faces = Vec::new();
            for face in 0..face_count {
                let font = unsafe { family.GetFont(face) }.expect("font");
                let weight = unsafe { font.GetWeight() }.0;
                let style = unsafe { font.GetStyle() }.0;
                let sims = unsafe { font.GetSimulations() }.0;

                let face_names = unsafe { font.GetFaceNames() }.expect("face names");
                let face_len =
                    unsafe { face_names.GetStringLength(0) }.expect("face length") as usize;
                let mut face_buffer = vec![0u16; face_len + 1];
                unsafe { face_names.GetString(0, &mut face_buffer) }.expect("face name");
                let face_name = String::from_utf16_lossy(&face_buffer[..face_len]);

                faces.push(format!(
                    "weight {weight}, style {style}, sims {sims}, face \"{face_name}\""
                ));
            }
            eprintln!("  [{index}] \"{name}\": {}", faces.join("; "));
        }

        for probe in [
            "Fraunces",
            "Fraunces 9pt",
            "Fraunces Italic",
            "Atkinson Hyperlegible",
            "Space Mono",
        ] {
            eprintln!("  has_family(\"{probe}\") = {}", fonts.has_family(probe));
        }
    }
}
