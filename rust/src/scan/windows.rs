//! The reader that is part of Windows 10 and 11. It reads the languages that are installed with text recognition, and works on the computer.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

use super::part_paragraphs;
use crate::{Bitmap, Rect, ScanError, ScannedLine, ScannedWord};

pub fn largest() -> u32 { OcrEngine::MaxImageDimension().unwrap_or(2600) }

/// For the first of `languages` that it reads, or else for one that the user of the computer reads.
fn engine(languages: &[String]) -> Option<OcrEngine> {
    let of = |name: &String| {
        let language = Language::CreateLanguage(&HSTRING::from(name.split('.').next()?.replace('_', "-"))).ok()?;
        if !OcrEngine::IsLanguageSupported(&language).ok()? { return None; }
        OcrEngine::TryCreateFromLanguage(&language).ok()
    };
    languages.iter().find_map(of).or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
}

pub fn read(picture: &Bitmap, languages: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError> {
    let engine = engine(languages).ok_or(ScanError::NoReader)?;
    let mut lines = lines(&engine, picture).map_err(|e| ScanError::Failed(e.message()))?;
    if stop.load(Ordering::Relaxed) { return Err(ScanError::Stopped); }
    part_paragraphs(&mut lines);
    Ok(lines)
}

fn lines(engine: &OcrEngine, picture: &Bitmap) -> windows::core::Result<Vec<ScannedLine>> {
    let mut pixels = picture.rgba.clone();
    for p in pixels.chunks_exact_mut(4) { p.swap(0, 2); }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&pixels)?;
    let (w, h) = (picture.width as i32, picture.height as i32);
    let picture = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w, h, BitmapAlphaMode::Premultiplied)?;
    let found = engine.RecognizeAsync(&picture)?.join()?;
    // When the text is not level, places are those in the picture turned back around its middle.
    let angle = found.TextAngle().and_then(|a| a.Value()).unwrap_or(0.0).to_radians() as f32;
    let mut out = Vec::new();
    for line in found.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            let (dx, dy) = (r.X + r.Width / 2.0 - w as f32 / 2.0, r.Y + r.Height / 2.0 - h as f32 / 2.0);
            let (x, y) = (w as f32 / 2.0 + dx * angle.cos() - dy * angle.sin(), h as f32 / 2.0 + dx * angle.sin() + dy * angle.cos());
            let area = Rect { x0: x - r.Width / 2.0, y0: y - r.Height / 2.0, x1: x + r.Width / 2.0, y1: y + r.Height / 2.0 };
            words.push(ScannedWord { text: word.Text()?.to_string_lossy(), area });
        }
        out.push(ScannedLine { words, begins: false });
    }
    Ok(out)
}
