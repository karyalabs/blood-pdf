//! Measuring on the pages: from click to click, and around an area, in the drawing's own units when its file states its scale.

use blood_pdf::Scale;

use super::{marks::Sketch, *};

/// How near a click has to be to the first point to close the line, in points on the screen.
const NEAR: f64 = 6.0;
const MM: f64 = 25.4 / 72.0;

/// What was measured, in the units of [`Measured::scale`].
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    pub page: usize,
    /// In points from the page's top left corner.
    pub points: Vec<(f32, f32)>,
    /// Along the points, and back to the first when there is an area.
    pub length: f64,
    /// Of a line that was closed.
    pub area: Option<f64>,
    /// The scale of the drawing. `None` measures the paper, in millimeters.
    pub scale: Option<Scale>,
}

#[derive(Default)]
pub(super) struct Measuring {
    page: usize,
    points: Vec<(f32, f32)>,
    /// Where the pointer is, until the last click.
    next: Option<(f32, f32)>,
    closed: bool,
    done: bool,
    /// What the file states, for each page that was asked for.
    scales: HashMap<usize, Vec<Scale>>,
    /// What the host sets, over that.
    own: Option<Scale>,
}

impl Measuring {
    /// Drops what was measured. Returns whether there was anything.
    pub fn forget(&mut self) -> bool {
        (self.next, self.closed, self.done) = (None, false, false);
        !std::mem::take(&mut self.points).is_empty()
    }

    /// The pages lie differently, or are others.
    pub fn turned(&mut self) {
        self.forget();
        self.scales.clear();
    }

    fn all(&self) -> Vec<(f32, f32)> { self.points.iter().copied().chain(self.next).collect() }

    fn scale(&self) -> Option<&Scale> {
        let &(x, y) = self.points.first()?;
        let inside = |a: &Rect| x >= a.x0 && x <= a.x1 && y >= a.y0 && y <= a.y1;
        self.own.as_ref().or_else(|| self.scales.get(&self.page)?.iter().rfind(|s| inside(&s.area)))
    }
}

/// How long the way along `points` is, and the area inside them.
fn way(points: &[(f32, f32)], closed: bool) -> (f64, f64) {
    let (mut length, mut twice) = (0.0, 0.0);
    let last = if closed { points.first() } else { None };
    for (a, b) in points.iter().zip(points.iter().skip(1).chain(last)) {
        let [ax, ay, bx, by] = [a.0, a.1, b.0, b.1].map(f64::from);
        length += (bx - ax).hypot(by - ay);
        twice += ax * by - bx * ay;
    }
    (length, twice.abs() / 2.0)
}

fn number(v: f64) -> String { format!("{v:.*}", if v >= 100.0 { 1 } else { 2 }) }

impl PdfView {
    /// What is being measured, or was last.
    pub fn measurement(&self) -> Option<Measured> {
        let m = &self.measuring;
        let points = m.all();
        if points.len() < 2 { return None; }
        let (length, area) = way(&points, m.closed);
        let scale = m.scale().cloned();
        let (long, wide) = scale.as_ref().map_or((MM, MM * MM), |s| (f64::from(s.length), f64::from(s.surface)));
        Some(Measured { page: m.page, points, length: length * long, area: m.closed.then_some(area * wide), scale })
    }

    /// Measures at this scale everywhere, whatever the file states. Its area has no meaning here. `None` goes back to the file's.
    pub fn set_scale(&mut self, scale: Option<Scale>, cx: &mut Context<Self>) {
        self.measuring.own = scale;
        cx.notify();
    }

    /// A place on the page that is being measured.
    fn on_measured(&self, x: f64, y: f64) -> (f32, f32) {
        let (spot, k) = (self.layout.page_spot(self.measuring.page), self.layout.scale());
        let (w, h) = self.layout.size_of(self.measuring.page);
        (((x - spot.x) / k).clamp(0.0, w) as f32, ((y - spot.y) / k).clamp(0.0, h) as f32)
    }

    pub(super) fn measure_at(&mut self, x: f64, y: f64, clicks: usize, cx: &mut Context<Self>) {
        if clicks > 1 {
            self.measuring.next = None;
            self.measuring.done = self.measuring.points.len() > 1;
            return cx.notify();
        }
        if self.measuring.done { self.measuring.forget(); }
        if self.measuring.points.is_empty() {
            let page = self.layout.mark_at(x, y).page;
            self.measuring.page = page;
            if !self.measuring.scales.contains_key(&page) {
                self.answer(cx, move |doc| doc.scales(page).unwrap_or_default(), move |view, scales, cx| {
                    view.measuring.scales.insert(page, scales.unwrap_or_default());
                    cx.notify();
                });
            }
        }
        let at = self.on_measured(x, y);
        let near = NEAR * self.layout.backing / self.layout.scale();
        let m = &mut self.measuring;
        m.next = None;
        if m.points.len() > 2 && f64::from(m.points[0].0 - at.0).hypot(f64::from(m.points[0].1 - at.1)) <= near {
            (m.closed, m.done) = (true, true);
        } else {
            m.points.push(at);
        }
        cx.notify();
    }

    /// The pointer moves on. Returns whether something is being measured.
    pub(super) fn measure_to(&mut self, x: f64, y: f64, cx: &mut Context<Self>) -> bool {
        if self.tool != Tool::Measure || self.measuring.done || self.measuring.points.is_empty() { return false; }
        self.measuring.next = Some(self.on_measured(x, y));
        cx.notify();
        true
    }

    /// What was measured, in words.
    pub(super) fn measured(&self) -> Option<SharedString> {
        let m = self.measurement()?;
        let words = &self.words;
        let (long, wide) = match &m.scale {
            Some(s) => (s.length_unit.clone(), s.surface_unit.clone()),
            None => (words.millimeters.to_string(), words.square_millimeters.to_string()),
        };
        let mut out = match m.area {
            Some(area) => format!("{}: {} {wide}   {}: {} {long}", words.area, number(area), words.perimeter, number(m.length)),
            None => format!("{}: {} {long}", words.distance, number(m.length)),
        };
        if let Some(name) = m.scale.map(|s| s.name).filter(|n| !n.is_empty()) { out += &format!("   ({name})"); }
        Some(out.into())
    }

    pub(super) fn measured_line(&self) -> Option<Sketch> {
        let mut points = self.measuring.all();
        if points.len() < 2 { return None; }
        if self.measuring.closed { points.push(points[0]); }
        Some(Sketch::Path { page: self.measuring.page, points, color: self.theme.selection.alpha(1.0) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_and_areas() {
        let l = [(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 3.0), (0.0, 3.0)];
        assert_eq!(way(&l, true), (14.0, 6.0));
        assert_eq!(way(&l[..3], false).0, 5.0);
        assert_eq!((number(0.125), number(1234.56)), ("0.12".into(), "1234.6".into()));
    }
}
