//! A content stream being written.
use hayro_interpret::kurbo::Rect;

#[derive(Default)]
pub struct Ops(pub Vec<u8>);

/// How far a quarter circle's control points are from its ends, for a radius of 1.
const CIRCLE: f64 = 0.5523;

impl Ops {
    /// Writes numbers, then an operator.
    pub fn put(&mut self, operands: &[f64], name: &str) {
        for &v in operands {
            // Four decimals: content has no exponents.
            let v = (if v.is_finite() { v.clamp(-1e9, 1e9) } else { 0.0 } * 1e4).round() / 1e4;
            self.say(&format!("{} ", if v == 0.0 { 0.0 } else { v }));
        }
        self.say(name);
        self.say("\n");
    }

    pub fn say(&mut self, s: &str) { self.0.extend(s.as_bytes()); }

    pub fn list(&mut self, v: &[f64]) {
        self.say("[");
        self.put(v, "]");
    }

    pub fn rect(&mut self, r: Rect) { self.put(&[r.x0, r.y0, r.width(), r.height()], "re"); }

    pub fn circle(&mut self, r: Rect) {
        let (c, kx, ky) = (r.center(), r.width() / 2.0 * CIRCLE, r.height() / 2.0 * CIRCLE);
        self.put(&[r.x1, c.y], "m");
        self.put(&[r.x1, c.y + ky, c.x + kx, r.y1, c.x, r.y1], "c");
        self.put(&[c.x - kx, r.y1, r.x0, c.y + ky, r.x0, c.y], "c");
        self.put(&[r.x0, c.y - ky, c.x - kx, r.y0, c.x, r.y0], "c");
        self.put(&[c.x + kx, r.y0, r.x1, c.y - ky, r.x1, c.y], "c");
        self.put(&[], "h");
    }

    /// Starts a path through the points of `v`, x before y.
    pub fn line(&mut self, v: &[f64]) {
        for (i, p) in v.chunks_exact(2).enumerate() {
            self.put(p, if i == 0 { "m" } else { "l" });
        }
    }

    /// Sets a color of 1, 3 or 4 components. Tells whether it is one.
    pub fn color(&mut self, v: &[f64], fill: bool) -> bool {
        let name = match v.len() {
            1 => "g",
            3 => "rg",
            4 => "k",
            _ => return false,
        };
        if fill { self.put(v, name) } else { self.put(v, &name.to_uppercase()) }
        true
    }
}

pub fn paint(fill: bool, stroke: bool, close: bool) -> &'static str {
    match (fill, stroke, close) {
        (true, true, true) => "b",
        (true, true, false) => "B",
        (true, false, _) => "f",
        (false, false, _) => "n",
        (false, true, true) => "s",
        (false, true, false) => "S",
    }
}
