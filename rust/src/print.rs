//! What a document's author allows, and the copy of it that goes to a printer.

use crate::{ffi, Document, Error};

/// What the reader may do with a document. Everything, when it has no password or was opened with its owner's. The crate itself holds
/// nobody to it: a program asks, and decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions {
    pub print: bool,
    /// Print so well that the paper is as good as the file. Without it, `print` is meant for drafts.
    pub print_well: bool,
    pub change: bool,
    /// Take text and pictures out.
    pub copy: bool,
    /// Add notes.
    pub annotate: bool,
    pub fill_in: bool,
    /// Insert, delete and turn pages.
    pub assemble: bool,
}

impl Permissions {
    pub const ALL: Self = Self::of(u32::MAX);
    pub const NONE: Self = Self::of(0);

    const fn of(bits: u32) -> Self {
        let has = [bits & 4 != 0, bits & 2048 != 0, bits & 8 != 0, bits & 16 != 0, bits & 32 != 0, bits & 256 != 0, bits & 1024 != 0];
        Self { print: has[0], print_well: has[1], change: has[2], copy: has[3], annotate: has[4], fill_in: has[5], assemble: has[6] }
    }

    pub(crate) fn bits(self) -> u32 {
        let given = [
            (self.print, 4), (self.print_well, 2048), (self.change, 8), (self.copy, 16), (self.annotate, 32), (self.fill_in, 256), (self.assemble, 1024),
        ];
        given.iter().filter(|(on, _)| *on).map(|(_, bits)| bits).sum()
    }
}

impl Document {
    pub fn permissions(&self) -> Result<Permissions, Error> {
        let (p, n) = (self.0.bytes.as_ptr(), self.0.bytes.len());
        let mut bits = 0;
        self.0.with_handle(|h| {
            // SAFETY: the bytes are those the handle was opened with.
            let answer = unsafe { ffi::pdfr_permissions(h, p, n) };
            bits = answer as u32;
            answer.min(0)
        })?;
        Ok(Permissions::of(bits))
    }

    /// The document as it is now, for a program that prints: with what was filled in, and without encryption, which printing systems do
    /// not open. Ask [`Document::permissions`] first, and do not keep the copy.
    pub fn print_copy(&self) -> Result<Vec<u8>, Error> {
        // SAFETY: as in `permissions`.
        self.record(|h, p, n| unsafe { ffi::pdfr_print_copy(h, p, n) })
    }
}
