//! Mimi's own fonts for Direct2D text: a private DirectWrite collection from the program's bytes. Nothing is
//! installed and no system font is asked for. The strip and the loupe share it.

use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{Interface, PCWSTR, Result, w};

pub struct Fonts {
    pub factory: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
    collection: IDWriteFontCollection1,
}

impl Fonts {
    pub fn new(fonts: &[&'static [u8]]) -> Result<Self> {
        // SAFETY: the font bytes are static; the loader is unregistered in Drop, or here when the rest fails.
        unsafe {
            let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader = factory.CreateInMemoryFontFileLoader()?;
            factory.RegisterFontFileLoader(&loader)?;
            let made = (|| {
                let builder: IDWriteFontSetBuilder1 = factory.CreateFontSetBuilder()?.cast()?;
                for font in fonts {
                    let file = loader.CreateInMemoryFontFileReference(&factory, font.as_ptr().cast(), font.len() as u32, None)?;
                    builder.AddFontFile(&file)?;
                }
                factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)
            })();
            match made {
                Ok(collection) => Ok(Self { factory, loader, collection }),
                Err(e) => {
                    let _ = factory.UnregisterFontFileLoader(&loader);
                    Err(e)
                }
            }
        }
    }

    /// A family of these fonts at a weight and size, on one line.
    pub fn format(&self, family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32) -> Result<IDWriteTextFormat> {
        // SAFETY: plain DirectWrite calls; the caller's family name is a literal.
        unsafe {
            let f = self.factory.CreateTextFormat(family, &self.collection, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            Ok(f)
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: registered in `new`, unregistered once.
        let _ = unsafe { self.factory.UnregisterFontFileLoader(&self.loader) };
    }
}
