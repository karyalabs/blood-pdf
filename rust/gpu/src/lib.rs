//! Draws the pages of `blood-pdf` on the graphics card.
//!
//! The processor reads a page once and notes its shapes ([`Page`]). From then on the page can be drawn at any size and place without
//! reading it again, which is what zooming and scrolling need: each frame, the processor sorts the shapes into tiles and the
//! graphics card fills the pixels. Pictures, patterns, shadings and soft masks are still made by the processor, once, when the
//! page is noted.
//!
//! It is optional all the way: without a graphics card, or for a page it cannot take, [`Gpu::draw`] answers with what
//! `blood-pdf` draws itself.

mod draw;
mod recording;
mod tiles;

pub use draw::{Frame, Gpu, Page, Spent};
pub use recording::Recording;
pub use tiles::View;

