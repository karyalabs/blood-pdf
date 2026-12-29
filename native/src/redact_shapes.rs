//! Cuts areas out of drawings: fills, strokes and clips keep what lies outside, as geometry that no longer knows of the inside. This is
//! `render/redact_shapes.blood` in Rust.
use hayro_interpret::kurbo::{Affine, BezPath, CubicBez, ParamCurve, PathEl, Point, Rect};

/// A run of a path in points of the page.
#[derive(Clone)]
pub struct Shard {
    path: BezPath,
    /// The same with its curves as short lines.
    pts: Vec<Point>,
    closed: bool,
    pub at: Rect,
}

const CURVE_STEPS: u32 = 24;

/// The least box around `pts`.
pub fn around(pts: &[Point]) -> Rect {
    let none = Rect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    pts.iter().fold(none, |r, p| Rect { x0: r.x0.min(p.x), y0: r.y0.min(p.y), x1: r.x1.max(p.x), y1: r.y1.max(p.y) })
}

/// A box that takes in all of `a` and `b`, either of which may be from [`around`] of nothing.
pub fn join(a: Rect, b: Rect) -> Rect { Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) } }

/// Whether the insides of `b` and `a` have something in common. A line without width counts too.
pub fn meets(b: Rect, a: Rect) -> bool { b.x1 > a.x0 && b.x0 < a.x1 && b.y1 > a.y0 && b.y0 < a.y1 }

/// The runs of `path` after `tf`. The last is closed when `closed` says that the operator does so.
pub fn shards_of(path: &BezPath, tf: Affine, closed: bool) -> Vec<Shard> {
    fn end(out: &mut Vec<Shard>, path: &mut BezPath, pts: &mut Vec<Point>, closed: bool) {
        let (path, pts) = (std::mem::take(path), std::mem::take(pts));
        if !pts.is_empty() {
            // The corners a curve is drawn towards are part of what it tells.
            let at = join(around(&pts), path.control_box());
            out.push(Shard { path, pts, closed, at });
        }
    }
    let (mut out, mut path_now, mut pts) = (vec![], BezPath::new(), vec![]);
    let (mut now, mut start) = (Point::ZERO, Point::ZERO);
    for el in path.elements() {
        match tf * *el {
            PathEl::MoveTo(p) => {
                end(&mut out, &mut path_now, &mut pts, false);
                (now, start) = (p, p);
                path_now.move_to(p);
                pts.push(p);
                continue;
            }
            PathEl::ClosePath => {
                if !pts.is_empty() {
                    path_now.close_path();
                    end(&mut out, &mut path_now, &mut pts, true);
                }
                now = start;
                continue;
            }
            el => {
                // What follows a closed run without a move starts where that did.
                if pts.is_empty() {
                    path_now.move_to(start);
                    pts.push(start);
                    now = start;
                }
                let curve = match el {
                    PathEl::LineTo(p) => {
                        path_now.line_to(p);
                        pts.push(p);
                        now = p;
                        continue;
                    }
                    PathEl::QuadTo(k, p) => CubicBez::new(now, now + (k - now) * (2.0 / 3.0), p + (k - p) * (2.0 / 3.0), p),
                    PathEl::CurveTo(a, b, p) => CubicBez::new(now, a, b, p),
                    _ => continue,
                };
                path_now.curve_to(curve.p1, curve.p2, curve.p3);
                pts.extend((1..=CURVE_STEPS).map(|i| curve.eval(f64::from(i) / f64::from(CURVE_STEPS))));
                now = curve.p3;
            }
        }
    }
    if closed && !pts.is_empty() {
        path_now.close_path();
    }
    end(&mut out, &mut path_now, &mut pts, closed);
    out
}

fn shard_from(pts: Vec<Point>, closed: bool) -> Shard {
    let mut path = BezPath::new();
    path.move_to(pts[0]);
    pts[1..].iter().for_each(|p| path.line_to(*p));
    if closed {
        path.close_path();
    }
    Shard { path, at: around(&pts), pts, closed }
}

/// Whether the piece is an upright rectangle with all of `a` in it. It tells nothing of what is there.
fn is_ground(s: &Shard, a: Rect) -> bool {
    let b = s.at;
    let n = s.pts.len();
    let near = |v: f64, w: f64| (v - w).abs() < 1e-6;
    (4..=5).contains(&n)
        && b.x0 <= a.x0
        && b.x1 >= a.x1
        && b.y0 <= a.y0
        && b.y1 >= a.y1
        && (0..n).all(|i| {
            let (q, next) = (s.pts[i], s.pts[(i + 1) % n]);
            (near(q.x, b.x0) || near(q.x, b.x1)) && (near(q.y, b.y0) || near(q.y, b.y1)) && (near(q.x, next.x) || near(q.y, next.y))
        })
}

/// The part of a filled outline on one side of a line: where x (or y, when `level`) is at most `at`, or at least when `above`.
pub fn half_of(pts: &[Point], level: bool, at: f64, above: bool) -> Vec<Point> {
    let mut out = vec![];
    for (i, &p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % pts.len()];
        let (vp, vq) = if level { (p.y, q.y) } else { (p.x, q.x) };
        let inside = |v: f64| if above { v >= at } else { v <= at };
        if inside(vp) {
            out.push(p);
        }
        if inside(vp) != inside(vq) {
            let c = p.lerp(q, (at - vp) / (vq - vp));
            out.push(if level { Point::new(c.x, at) } else { Point::new(at, c.y) });
        }
    }
    out
}

/// Whether a filled outline has a part in `a`.
pub fn reaches(pts: &[Point], a: Rect) -> bool {
    let mid = half_of(&half_of(pts, false, a.x0, true), false, a.x1, false);
    !half_of(&half_of(&mid, true, a.y0, true), true, a.y1, false).is_empty()
}

/// Takes the areas out of filled pieces. True when that changed anything.
pub fn cut_fill(all: &mut Vec<Shard>, areas: &[Rect]) -> bool {
    let mut changed = false;
    for &a in areas {
        for s in std::mem::take(all) {
            if !meets(s.at, a) || is_ground(&s, a) {
                all.push(s);
                continue;
            }
            changed = true;
            // Left, right, and what is above and below in between.
            let mid = half_of(&half_of(&s.pts, false, a.x0, true), false, a.x1, false);
            let parts = [half_of(&s.pts, false, a.x0, false), half_of(&s.pts, false, a.x1, true), half_of(&mid, true, a.y0, false), half_of(&mid, true, a.y1, true)];
            all.extend(parts.into_iter().filter(|p| p.len() > 2).map(|p| shard_from(p, true)));
        }
    }
    changed
}

/// Takes the areas, grown by `reach` on every side, out of lines. True when that changed anything.
pub fn cut_stroke(all: &mut Vec<Shard>, areas: &[Rect], reach: f64) -> bool {
    let mut changed = false;
    for a in areas {
        let a = a.inflate(reach, reach);
        for s in std::mem::take(all) {
            let n = s.pts.len();
            // A single point can be a dot.
            let mut hit = n == 1 && meets(s.at, a);
            let mut runs = vec![];
            let mut run = if hit { vec![] } else { vec![s.pts[0]] };
            for i in 0..if s.closed { n } else { n - 1 } {
                let (u, v) = (s.pts[i], s.pts[(i + 1) % n]);
                let (t0, t1) = inside_part(u, v, a);
                if t0 >= t1 {
                    if run.is_empty() {
                        run.push(u);
                    }
                    run.push(v);
                    continue;
                }
                hit = true;
                if t0 > 0.0 {
                    run.push(u.lerp(v, t0));
                } else {
                    run.clear();
                }
                runs.push(std::mem::take(&mut run));
                if t1 < 1.0 {
                    run.extend([u.lerp(v, t1), v]);
                }
            }
            if !hit {
                all.push(s);
                continue;
            }
            changed = true;
            runs.push(run);
            all.extend(runs.into_iter().filter(|r| r.len() > 1).map(|r| shard_from(r, false)));
        }
    }
    changed
}

/// The part of the line from `u` to `v` that is in `a`, as fractions of its length. The first is not below the second when there is none.
fn inside_part(u: Point, v: Point, a: Rect) -> (f64, f64) {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, d, lo, hi) in [(u.x, v.x - u.x, a.x0, a.x1), (u.y, v.y - u.y, a.y0, a.y1)] {
        if d == 0.0 {
            if p <= lo || p >= hi {
                return (1.0, 0.0);
            }
            continue;
        }
        let (s, e) = ((lo - p) / d, (hi - p) / d);
        (t0, t1) = (t0.max(s.min(e)), t1.min(s.max(e)));
    }
    (t0, t1)
}

/// The transform that undoes `t`.
pub fn undone(t: Affine) -> Option<Affine> { (t.is_finite() && t.determinant().abs() > 1e-14).then(|| t.inverse()).filter(|i| i.is_finite()) }

/// Numbers as content has them, to seven decimals and without exponents.
pub fn put_fine(out: &mut Vec<u8>, all: &[f64]) {
    for &v in all {
        let v = (if v.is_finite() { v.clamp(-1e9, 1e9) } else { 0.0 } * 1e7).round() / 1e7;
        out.extend(format!("{} ", if v == 0.0 { 0.0 } else { v }).as_bytes());
    }
}

/// Writes the operators that build `all`, with `back` taking the page to the space of the content.
pub fn put_shards(out: &mut Vec<u8>, all: &[Shard], back: Affine) {
    for el in all.iter().flat_map(|s| s.path.elements()) {
        match back * *el {
            PathEl::MoveTo(p) => {
                put_fine(out, &[p.x, p.y]);
                out.extend(b"m ");
            }
            PathEl::LineTo(p) => {
                put_fine(out, &[p.x, p.y]);
                out.extend(b"l ");
            }
            PathEl::CurveTo(a, b, p) => {
                put_fine(out, &[a.x, a.y, b.x, b.y, p.x, p.y]);
                out.extend(b"c ");
            }
            _ => out.extend(b"h "),
        }
    }
}
