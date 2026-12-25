//! Apple's Vision, which is part of the system and works on the device.

use std::{sync::atomic::{AtomicBool, Ordering}, time::Duration};

use objc2::{rc::autoreleasepool, runtime::{AnyObject, NSObjectProtocol}, sel, AnyThread};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSRange, NSString};
use objc2_vision::{VNImageOption, VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRequest, VNRequestTextRecognitionLevel};

use super::{once_ready, part_paragraphs};
use crate::{Bitmap, Rect, ScanError, ScannedLine, ScannedWord};

pub fn largest() -> u32 { 8000 }

/// On a Mac that never read a picture before, Vision failed until the system had its model ready, which took about 40 seconds.
const WAITS: [Duration; 6] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(10), Duration::from_secs(20), Duration::from_secs(30)];

pub fn read(picture: &Bitmap, languages: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError> {
    static READY: AtomicBool = AtomicBool::new(false);
    once_ready(&READY, stop, &WAITS, || read_now(picture, languages, stop))
}

fn read_now(picture: &Bitmap, languages: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        // Since macOS 13 and iOS 16. Older ones go by the list alone.
        if request.respondsToSelector(sel!(setAutomaticallyDetectsLanguage:)) { request.setAutomaticallyDetectsLanguage(true); }
        // SAFETY: a plain question, answered with a list or an error.
        let known: Vec<String> = unsafe { request.supportedRecognitionLanguagesAndReturnError() }.map(|l| l.to_vec().iter().map(|l| l.to_string()).collect()).unwrap_or_default();
        let wanted = choose(&known, languages);
        if !wanted.is_empty() { request.setRecognitionLanguages(&NSArray::from_retained_slice(&wanted.iter().map(|l| NSString::from_str(l)).collect::<Vec<_>>())); }
        let options: objc2::rc::Retained<NSDictionary<VNImageOption, AnyObject>> = NSDictionary::new();
        let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &NSData::with_bytes(&tiff(picture)), &options);
        let list: &VNRequest = &request;
        handler.performRequests_error(&NSArray::from_slice(&[list])).map_err(|e| ScanError::Failed(e.localizedDescription().to_string()))?;
        if stop.load(Ordering::Relaxed) { return Err(ScanError::Stopped); }
        let found = request.results().map(|all| all.to_vec()).unwrap_or_default();
        let (w, h) = (picture.width as f32, picture.height as f32);
        let mut lines: Vec<ScannedLine> = found.iter().filter_map(|line| line.topCandidates(1).firstObject()).map(|line| ScannedLine { words: words(&line, w, h), begins: false }).collect();
        part_paragraphs(&mut lines);
        Ok(lines)
    })
}

/// The languages of `known` to look for: those asked for, then English.
fn choose(known: &[String], languages: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for want in languages.iter().map(String::as_str).chain(["en-US"]) {
        let want = want.split('.').next().unwrap_or(want).replace('_', "-");
        let first = want.split('-').next().unwrap_or(&want);
        let found = known.iter().find(|k| k.eq_ignore_ascii_case(&want)).or_else(|| known.iter().find(|k| k.split('-').next().is_some_and(|k| k.eq_ignore_ascii_case(first))));
        if let Some(found) = found.filter(|f| !out.contains(f)) { out.push(found.clone()); }
    }
    out
}

fn words(line: &VNRecognizedText, w: f32, h: f32) -> Vec<ScannedWord> {
    let text = line.string().to_string();
    let mut out = Vec::new();
    // Ranges count UTF-16 units.
    let mut at = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let long = word.encode_utf16().count();
        let range = NSRange { location: at, length: long };
        at += piece.encode_utf16().count();
        if long == 0 { continue; }
        // SAFETY: the range lies in the text.
        let Ok(place) = (unsafe { line.boundingBoxForRange_error(range) }) else { continue };
        // SAFETY: a plain value. It counts from the lower left corner, in parts of the picture.
        let b = unsafe { place.boundingBox() };
        let (x, y) = (b.origin.x as f32, b.origin.y as f32);
        let (dx, dy) = (b.size.width as f32, b.size.height as f32);
        out.push(ScannedWord { text: word.into(), area: Rect { x0: x * w, y0: (1.0 - y - dy) * h, x1: (x + dx) * w, y1: (1.0 - y) * h } });
    }
    out
}

/// The picture as a TIFF file, in shades of gray and not packed.
fn tiff(picture: &Bitmap) -> Vec<u8> {
    let (w, h) = (picture.width, picture.height);
    // Width, height, bits, not packed, black is 0, where the pixels begin, samples, rows, bytes.
    let entries: [(u16, u32); 9] = [(256, w), (257, h), (258, 8), (259, 1), (262, 1), (273, 8 + 2 + 9 * 12 + 4), (277, 1), (278, h), (279, w * h)];
    let mut out = Vec::with_capacity((w * h) as usize + 128);
    out.extend(b"II*\0\x08\0\0\0");
    out.extend((entries.len() as u16).to_le_bytes());
    for (tag, value) in entries {
        out.extend(tag.to_le_bytes());
        // One number of 32 bits.
        out.extend(4u16.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(value.to_le_bytes());
    }
    out.extend([0; 4]);
    out.extend(picture.rgba.chunks_exact(4).map(|p| ((u32::from(p[0]) * 77 + u32::from(p[1]) * 151 + u32::from(p[2]) * 28) >> 8) as u8));
    out
}
