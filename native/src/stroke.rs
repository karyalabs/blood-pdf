//! The outline of a stroke with few edges: `render/stroke.blood` in Rust. Where a line hardly turns, its two sides just meet in a
//! point. What comes out goes to a sink of closed contours instead of a path.
use crate::raster::{curve, steps};
use hayro_interpret::kurbo::{Affine, BezPath, Cap, Join, PathEl, Point};

type P = [f64; 2];

pub struct Style {
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter: f64,
}

/// Room to work in, reused from stroke to stroke.
#[derive(Default)]
pub struct Pen {
    pts: Vec<P>,
    left: Vec<P>,
    right: Vec<P>,
}

/// A stretch of the line: the direction across it, and how long it is.
#[derive(Clone, Copy)]
struct Stretch {
    n: P,
    long: f64,
}

fn stretch(a: P, b: P) -> Stretch {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let r = (dx * dx + dy * dy).sqrt();
    if r < 1e-12 { Stretch { n: [0.0, 1.0], long: 0.0 } } else { Stretch { n: [-dy / r, dx / r], long: r } }
}

/// `p` moved by `k` along `n`.
#[inline(always)]
fn go(p: P, n: P, k: f64) -> P { [p[0] + n[0] * k, p[1] + n[1] * k] }
fn neg(n: P) -> P { [-n[0], -n[1]] }

/// Puts the points between the ends of an arc in `dst`. It starts at `n`, as seen from `c`.
fn arc(dst: &mut Vec<P>, c: P, hw: f64, n: P, sweep: f64, step: f64) {
    let segs = (sweep.abs() / step).ceil().clamp(1.0, 256.0);
    let (sin, cos) = (sweep / segs).sin_cos();
    let (mut x, mut y) = (hw * n[0], hw * n[1]);
    for _ in 1..segs as usize {
        (x, y) = (x * cos - y * sin, x * sin + y * cos);
        dst.push([c[0] + x, c[1] + y]);
    }
}

/// How far, in shares of the tolerance, a point may stand in for a round or a cut corner.
const CORNER: f64 = 0.2;

struct Stroke<'a, F: FnMut(&[P])> {
    pen: &'a mut Pen,
    st: &'a Style,
    hw: f64,
    tol: f64,
    /// The widest turn between two points of a round corner or end.
    step: f64,
    out: F,
}

impl<F: FnMut(&[P])> Stroke<'_, F> {
    fn outer(st: &Style, step: f64, dst: &mut Vec<P>, p: P, hw: f64, n0: P, n1: P, cw: bool) {
        dst.push(go(p, n0, hw));
        match st.join {
            Join::Bevel => {}
            Join::Round => {
                let mut sweep = (n0[0] * n1[1] - n0[1] * n1[0]).atan2(n0[0] * n1[0] + n0[1] * n1[1]);
                if cw && sweep < 0.0 {
                    sweep += std::f64::consts::TAU;
                } else if !cw && sweep > 0.0 {
                    sweep -= std::f64::consts::TAU;
                }
                arc(dst, p, hw, n0, sweep, step);
            }
            Join::Miter => {
                let denom = 1.0 + n0[0] * n1[0] + n0[1] * n1[1];
                if denom > 1e-8 && st.miter >= 1.0 && 2.0 / denom <= st.miter * st.miter {
                    dst.push(go(p, [n0[0] + n1[0], n0[1] + n1[1]], hw / denom));
                }
            }
        }
        dst.push(go(p, n1, hw));
    }

    fn join(&mut self, p: P, from: Stretch, to: Stretch) {
        let (n0, n1, hw, st) = (from.n, to.n, self.hw, self.st);
        let cross = n0[0] * n1[1] - n0[1] * n1[0];
        let dot = n0[0] * n1[0] + n0[1] * n1[1];
        let (left, right) = (&mut self.pen.left, &mut self.pen.right);
        if cross.abs() < 1e-4 && dot > 0.999 {
            left.push(go(p, n1, hw));
            right.push(go(p, n1, -hw));
            return;
        }
        let k = hw / (1.0 + dot);
        let m = [n0[0] + n1[0], n0[1] + n1[1]];
        // The inner sides meet if both stretches reach that far. The next corners may need as much of them again.
        let meet = dot > 0.0 && cross.abs() * k * 2.0 <= from.long.min(to.long);
        let tip = dot > 0.0
            && match st.join {
                Join::Miter => st.miter >= 1.0 && 2.0 <= st.miter * st.miter * (1.0 + dot),
                Join::Round | Join::Bevel => hw * (1.0 - dot) <= self.tol * CORNER,
            };
        let inner = |dst: &mut Vec<P>, n0: P, n1: P| dst.extend([go(p, n0, hw), p, go(p, n1, hw)]);
        let cw = cross > 0.0;
        if if cw { meet } else { tip } {
            left.push(go(p, m, k));
        } else if cw {
            inner(left, n0, n1);
        } else {
            Self::outer(st, self.step, left, p, hw, n0, n1, false);
        }
        if if cw { tip } else { meet } {
            right.push(go(p, m, -k));
        } else if cw {
            Self::outer(st, self.step, right, p, hw, neg(n0), neg(n1), true);
        } else {
            inner(right, neg(n0), neg(n1));
        }
    }

    fn cap(&mut self, p: P, n: P) {
        let hw = self.hw;
        match self.st.cap {
            Cap::Butt => {}
            Cap::Square => self.pen.left.extend([go(p, [n[0] + n[1], n[1] - n[0]], hw), go(p, [n[1] - n[0], -n[1] - n[0]], hw)]),
            Cap::Round => arc(&mut self.pen.left, p, hw, n, -std::f64::consts::PI, self.step),
        }
    }

    fn finish(&mut self, closed: bool) {
        let eps = self.tol * 0.05;
        if closed && self.pen.pts.len() > 1 {
            let (f, l) = (self.pen.pts[0], self.pen.pts[self.pen.pts.len() - 1]);
            if (f[0] - l[0]).abs() <= eps && (f[1] - l[1]).abs() <= eps {
                self.pen.pts.pop();
            }
        }
        let pts = std::mem::take(&mut self.pen.pts);
        self.pen.left.clear();
        self.pen.right.clear();
        let n = pts.len();
        if n == 1 {
            let across = [0.0, 1.0];
            if self.st.cap != Cap::Butt {
                self.pen.left.push(go(pts[0], across, self.hw));
                self.cap(pts[0], across);
                self.pen.left.push(go(pts[0], across, -self.hw));
                self.cap(pts[0], neg(across));
                (self.out)(&self.pen.left);
            }
        } else if n > 1 && closed {
            let mut before = stretch(pts[n - 1], pts[0]);
            for i in 0..n {
                let next = stretch(pts[i], pts[if i + 1 == n { 0 } else { i + 1 }]);
                self.join(pts[i], before, next);
                before = next;
            }
            self.pen.right.reverse();
            (self.out)(&self.pen.left);
            (self.out)(&self.pen.right);
        } else if n > 1 {
            let first = stretch(pts[0], pts[1]);
            self.pen.left.push(go(pts[0], first.n, self.hw));
            self.pen.right.push(go(pts[0], first.n, -self.hw));
            let mut before = first;
            for i in 1..n - 1 {
                let next = stretch(pts[i], pts[i + 1]);
                self.join(pts[i], before, next);
                before = next;
            }
            self.pen.left.push(go(pts[n - 1], before.n, self.hw));
            self.pen.right.push(go(pts[n - 1], before.n, -self.hw));
            self.cap(pts[n - 1], before.n);
            let Pen { left, right, .. } = &mut *self.pen;
            left.extend(right.iter().rev());
            self.cap(pts[0], neg(first.n));
            (self.out)(&self.pen.left);
        }
        self.pen.pts = pts;
    }
}

/// Hands the contours of `path`, moved by `tf` and then stroked, to `out`. `tol` is how far a curve may be off.
pub fn stroke(path: impl Iterator<Item = PathEl>, tf: Affine, st: &Style, tol: f64, pen: &mut Pen, out: impl FnMut(&[P])) {
    let hw = st.width * 0.5;
    if !(hw > 0.0 && hw < 1e9) {
        return;
    }
    let turn = if hw > tol { 2.0 * (1.0 - tol / hw).acos() } else { 0.5 };
    let mut s = Stroke { pen, st, hw, tol, step: turn.clamp(0.08, 0.7), out };
    s.pen.pts.clear();
    let eps = tol * 0.05;
    let at = |p: Point| -> P {
        let q = tf * p;
        [q.x, q.y]
    };
    fn push(pts: &mut Vec<P>, p: P, eps: f64) {
        if pts.last().is_none_or(|q| (p[0] - q[0]).abs() > eps || (p[1] - q[1]).abs() > eps) && p[0].is_finite() && p[1].is_finite() {
            pts.push(p);
        }
    }
    let mut start = [0.0; 2];
    let mut drawn = false;
    for el in path {
        if !matches!(el, PathEl::MoveTo(_)) && s.pen.pts.is_empty() {
            s.pen.pts.push(start);
        }
        match el {
            PathEl::MoveTo(p) => {
                if drawn {
                    s.finish(false);
                }
                start = at(p);
                s.pen.pts.clear();
                s.pen.pts.push(start);
                drawn = false;
            }
            PathEl::LineTo(p) => {
                push(&mut s.pen.pts, at(p), eps);
                drawn = true;
            }
            PathEl::QuadTo(..) | PathEl::CurveTo(..) => {
                let p0 = s.pen.pts[s.pen.pts.len() - 1];
                let c = control(el, p0, at);
                curve(c, steps(c, tol), |x, y| push(&mut s.pen.pts, [x, y], eps));
                drawn = true;
            }
            PathEl::ClosePath => {
                s.finish(true);
                s.pen.pts.clear();
                drawn = false;
            }
        }
    }
    if drawn {
        s.finish(false);
    }
}

/// The eight numbers of a curve that starts at `p0`.
#[inline(always)]
pub fn control(el: PathEl, p0: P, at: impl Fn(Point) -> P) -> [f64; 8] {
    match el {
        PathEl::CurveTo(a, b, c) => {
            let (a, b, c) = (at(a), at(b), at(c));
            [p0[0], p0[1], a[0], a[1], b[0], b[1], c[0], c[1]]
        }
        PathEl::QuadTo(a, c) => {
            let (a, c) = (at(a), at(c));
            let m = |p: P, i: usize| p[i] + (a[i] - p[i]) * (2.0 / 3.0);
            [p0[0], p0[1], m(p0, 0), m(p0, 1), m(c, 0), m(c, 1), c[0], c[1]]
        }
        _ => unreachable!(),
    }
}

pub fn dashed(path: &BezPath, offset: f64, dashes: &[f64]) -> BezPath {
    use hayro_interpret::kurbo::{Affine, Shape, dash};
    // kurbo measures curves to a millionth of a unit, however large they are, and never gets there with huge ones.
    let b = path.control_box();
    let far = b.x0.abs().max(b.y0.abs()).max(b.x1.abs()).max(b.y1.abs());
    // Nor can so many dashes be told apart.
    let count = path.perimeter(far.max(1.0) * 1e-3) / dashes.iter().sum::<f64>();
    if !(count < 1e6 / dashes.len() as f64) {
        return path.clone();
    }
    // Finding the place of a dash on a curve takes long, on a line it doesn't.
    let mut flat = BezPath::new();
    let path = if count > 200.0 {
        hayro_interpret::kurbo::flatten(path.iter(), far.max(1e4) * 1e-6, |e| flat.push(e));
        &flat
    } else {
        path
    };
    if !(far > 1e4) {
        return dash(path.iter(), offset, dashes).collect();
    }
    let small = 1e4 / far;
    let dashes: Vec<f64> = dashes.iter().map(|d| d * small).collect();
    Affine::scale(1.0 / small) * dash((Affine::scale(small) * path).iter(), offset * small, &dashes).collect::<BezPath>()
}
