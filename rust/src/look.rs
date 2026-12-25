//! How a reader looks at a document without changing it, and the way the file asks to be opened.

use crate::{navigate::Reader, Target};

/// A change that every open handle has to make for itself.
#[derive(Clone, Copy)]
pub(crate) enum Look {
    Layer(usize, bool),
    Turn(i32),
}

/// A part of the pages that can be switched off. See [`crate::Document::show_layer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub shown: bool,
}

/// How pages lie next to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageLayout {
    /// The file does not say.
    Any,
    OnePage,
    Column,
    /// Two pages side by side, in a column. In a book, odd pages are on the right, so the first is alone.
    TwoColumns,
    BookColumns,
    TwoPages,
    BookPages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidePanel { Any, Closed, Outline, Thumbnails, Layers, Attachments }

/// The way a document asks to be opened. A host is free to do otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    pub layout: PageLayout,
    pub panel: SidePanel,
    pub full_screen: bool,
    /// Show the title in the window, not the name of the file.
    pub show_title: bool,
    /// Pages of a pair run from right to left.
    pub right_to_left: bool,
    /// Where to start; [`Target::Nothing`] when the file does not say.
    pub start: Target,
}

impl Reader<'_> {
    pub fn layers(&mut self) -> Option<Vec<Layer>> { self.list(|r| Some(Layer { shown: r.u8()? != 0, name: r.string()? })) }

    pub fn opening(&mut self) -> Option<Opening> {
        use PageLayout::*;
        let layout = *[Any, OnePage, Column, TwoColumns, BookColumns, TwoPages, BookPages].get(self.u8()? as usize)?;
        let panel = match self.u8()? {
            0 => SidePanel::Any,
            1 => SidePanel::Closed,
            2 => SidePanel::Outline,
            3 => SidePanel::Thumbnails,
            4 => SidePanel::Layers,
            5 => SidePanel::Attachments,
            _ => return None,
        };
        let flags = self.u8()?;
        let start = self.target()?;
        Some(Opening { layout, panel, full_screen: flags & 1 != 0, show_title: flags & 2 != 0, right_to_left: flags & 4 != 0, start })
    }
}
