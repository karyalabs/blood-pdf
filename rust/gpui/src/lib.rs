//! A GPUI view that shows a PDF: scrolling, zooming, selecting and copying text, search, links, passwords,
//! filling in forms and annotating.
//!
//! Call [`init`] once for the keys, then put a [`PdfView`] in a window:
//!
//! ```no_run
//! # fn f(bytes: Vec<u8>, window: &mut gpui::Window, cx: &mut gpui::App) {
//! use gpui::AppContext as _;
//! blood_pdf_gpui::init(cx);
//! let view = cx.new(|cx| blood_pdf_gpui::PdfView::new(bytes, window, cx));
//! # }
//! ```
//!
//! The view fills the element it is in. It has a search bar and asks for a password itself; a toolbar is up to the
//! host, and so is where to put a [`PdfSidebar`], which lists pages, bookmarks, layers, comments and hits. [`PdfTabs`] holds several documents. The host which calls the view's methods or dispatches its [`actions`], and hears of changes through [`PdfEvent`].

/// A key held down with Command on macOS and Control elsewhere.
macro_rules! command {
    ($key:literal) => { if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) } };
}

/// A key with what the system holds down to move by words.
macro_rules! word {
    ($key:literal) => { if cfg!(target_os = "macos") { concat!("alt-", $key) } else { concat!("ctrl-", $key) } };
}

mod access;
mod compare;
mod finder;
mod form;
mod input;
mod layout;
mod paint;
pub mod printer;
mod reading;
mod sentences;
mod sidebar;
#[cfg(feature = "signatures")]
mod signed;
mod stops;
mod tabs;
mod view;
pub mod voices;
mod words;
mod workers;

pub use blood_pdf;
pub use compare::{CompareWords, PdfCompare};
pub use layout::{Across, Fit, Flow};
pub use sidebar::{Panel, PdfSidebar};
#[cfg(feature = "signatures")]
pub use signed::PdfSignatures;
pub use tabs::{PdfTabs, TabWords, TabsEvent};
pub use view::{actions, Choose, AboutWords, AloudWords, FoundText, HandwritingWords, LineWords, MarkTool, MarkWords, Measured, PageLineWords, Paper, PdfEvent, PdfPlace, PdfTheme, PdfView, PdfWords, PictureWords, PrintWords, RedactWords, ScanWords, Tool};

/// Binds the keys. They only work while a view, or something in it, has the focus. Bind the same keys to other
/// [`actions`] afterwards to change them, in the contexts `PdfView` (the whole view) and `PdfPages` (its pages).
pub fn init(cx: &mut gpui::App) {
    cx.bind_keys(text_keys());
    cx.bind_keys(view::key_bindings());
}

/// The keys of the view's text boxes: the fields of a form, and the pages in the print box. For a host that binds the view's other keys
/// itself instead of calling [`init`]; without these nothing typed there can be deleted.
pub fn text_keys() -> Vec<gpui::KeyBinding> { input::key_bindings() }
