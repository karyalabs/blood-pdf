//! The box that says what the document is.

use blood_pdf::FontInfo;
use gpui::AnyElement;

use super::*;

/// The words of the box that says what the document is.
#[derive(Debug, Clone, PartialEq)]
pub struct AboutWords {
    pub title: SharedString,
    pub author: SharedString,
    pub subject: SharedString,
    pub keywords: SharedString,
    pub created: SharedString,
    pub modified: SharedString,
    /// The program it was written in.
    pub creator: SharedString,
    /// The program that made the PDF.
    pub producer: SharedString,
    pub pages: SharedString,
    pub page_size: SharedString,
    pub file_size: SharedString,
    /// The fonts of the page the reader is on, and what to say of one that is not in the file.
    pub fonts: SharedString,
    pub not_embedded: SharedString,
    /// What its author does not allow, and the names for that.
    pub not_allowed: SharedString,
    pub printing: SharedString,
    pub changing: SharedString,
    pub copying: SharedString,
    pub adding_notes: SharedString,
    pub filling_in: SharedString,
    pub close: SharedString,
}

impl Default for AboutWords {
    fn default() -> Self {
        Self {
            title: "Title".into(),
            author: "Author".into(),
            subject: "Subject".into(),
            keywords: "Keywords".into(),
            created: "Created".into(),
            modified: "Modified".into(),
            creator: "Written in".into(),
            producer: "PDF made by".into(),
            pages: "Pages".into(),
            page_size: "Page size".into(),
            file_size: "File size".into(),
            fonts: "Fonts here".into(),
            not_embedded: "not in the file".into(),
            not_allowed: "Not allowed".into(),
            printing: "printing".into(),
            changing: "changing pages".into(),
            copying: "copying".into(),
            adding_notes: "adding notes".into(),
            filling_in: "filling in forms".into(),
            close: "Close".into(),
        }
    }
}

/// A date as `Info` has it, without its seconds and its offset.
fn date(s: &str) -> String { s.get(..16).unwrap_or(s).replace('T', " ") }

fn bytes(n: usize) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{:.0} KB", n as f64 / 1e3),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

/// A page's size in millimeters, with the name of the paper when it has one.
fn paper((w, h): (f64, f64)) -> String {
    const NAMES: [(&str, f64, f64); 7] =
        [("A3", 841.9, 1190.6), ("A4", 595.3, 841.9), ("A5", 419.5, 595.3), ("Letter", 612.0, 792.0), ("Legal", 612.0, 1008.0), ("Tabloid", 792.0, 1224.0), ("B5", 498.9, 708.7)];
    let mm = |v: f64| (v * 25.4 / 72.0).round();
    let named = NAMES.iter().find(|n| (n.1 - w.min(h)).abs() < 1.5 && (n.2 - w.max(h)).abs() < 1.5);
    let size = format!("{} × {} mm", mm(w), mm(h));
    named.map_or(size.clone(), |n| format!("{size} ({})", n.0))
}

impl PdfView {
    /// What there is to say about the document, each thing with its name. For the page the reader is on.
    pub fn properties(&self) -> Vec<(SharedString, String)> {
        if self.document().is_none() { return Vec::new(); }
        let (words, info, rights) = (&self.words.about, &self.info, self.rights);
        let refused = [
            (rights.print, &words.printing), (rights.change, &words.changing), (rights.copy, &words.copying), (rights.annotate, &words.adding_notes),
            (rights.fill_in, &words.filling_in),
        ];
        let refused: Vec<&str> = refused.iter().filter(|r| !r.0).map(|r| r.1.as_ref()).collect();
        let all = [
            (&words.title, info.title.clone()),
            (&words.author, info.author.clone()),
            (&words.subject, info.subject.clone()),
            (&words.keywords, info.keywords.clone()),
            (&words.created, date(&info.created)),
            (&words.modified, date(&info.modified)),
            (&words.creator, info.creator.clone()),
            (&words.producer, info.producer.clone()),
            (&words.pages, self.page_count().to_string()),
            (&words.page_size, if self.page_count() == 0 { String::new() } else { paper(self.layout.size_of(self.current_page())) }),
            (&words.file_size, bytes(self.bytes.len())),
            (&words.fonts, self.font_names()),
            (&words.not_allowed, refused.join(", ")),
        ];
        all.into_iter().filter(|p| !p.1.trim().is_empty()).map(|p| (p.0.clone(), p.1)).collect()
    }

    /// Shows [`PdfView::properties`] in a box over the pages, or takes it away.
    pub fn show_properties(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.about = shown && self.document().is_some();
        if self.about { self.read_fonts(cx); }
        cx.notify();
    }

    /// Asks for the fonts of the page the reader is on.
    fn read_fonts(&mut self, cx: &mut Context<Self>) {
        let page = self.current_page();
        if self.fonts.as_ref().is_some_and(|f| f.0 == page) { return; }
        self.answer(cx, move |doc| doc.fonts(page).unwrap_or_default(), move |view, fonts, cx| {
            view.fonts = Some((page, fonts.unwrap_or_default()));
            cx.notify();
        });
    }

    fn font_names(&self) -> String {
        let Some((_, fonts)) = self.fonts.as_ref().filter(|f| f.0 == self.current_page()) else { return String::new() };
        let name = |f: &FontInfo| {
            let kind = if f.embedded { f.kind.clone() } else { format!("{}, {}", f.kind, self.words.about.not_embedded) };
            format!("{} ({kind})", f.name).trim_start().to_string()
        };
        fonts.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    pub(super) fn about_box(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.about { return None; }
        let rows = self.properties().into_iter().map(|(name, value)| {
            div().flex().gap_2().child(div().w(px(100.0)).flex_none().text_color(self.theme.text.opacity(0.6)).child(name)).child(div().flex_1().min_w_0().child(value))
        });
        let panel = div()
            .w(px(460.0))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(self.theme.panel)
            .border_1()
            .border_color(self.theme.border)
            .child(div().id("properties").flex().flex_col().gap_1().max_h(px(400.0)).overflow_y_scroll().children(rows))
            .child(div().flex().justify_end().child(self.button("close-properties", self.words.about.close.clone(), cx, |v, _, cx| v.show_properties(false, cx))));
        Some(div().absolute().size_full().flex().items_center().justify_center().occlude().child(panel).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_dates_read_well() {
        assert_eq!(paper((595.0, 842.0)), "210 × 297 mm (A4)");
        assert_eq!(paper((792.0, 612.0)), "279 × 216 mm (Letter)");
        assert_eq!(paper((200.0, 200.0)), "71 × 71 mm");
        assert_eq!((bytes(12), bytes(34_567), bytes(5_600_000)), ("12 B".into(), "35 KB".into(), "5.6 MB".into()));
        assert_eq!((date("2024-05-31T09:30:00+02:00"), date("2024")), ("2024-05-31 09:30".into(), "2024".into()));
    }
}
