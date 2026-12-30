//! 2D geometry helpers. All coordinates are millimetres.
//! Marker axes: x runs along the marker length, y runs across the fabric width.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn dist(self, o: Pt) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: Pt,
    pub max: Pt,
}

impl BBox {
    pub fn of(poly: &[Pt]) -> BBox {
        let mut min = Pt::new(f64::INFINITY, f64::INFINITY);
        let mut max = Pt::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in poly {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        BBox { min, max }
    }
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }
    /// True when the interiors overlap (touching edges do not count).
    pub fn overlaps(&self, o: &BBox) -> bool {
        self.min.x < o.max.x && o.min.x < self.max.x && self.min.y < o.max.y && o.min.y < self.max.y
    }
    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
}

/// How far `p` is from the line between `a` and `b`.
pub fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let v = b - a;
    let t = (((p.x - a.x) * v.x + (p.y - a.y) * v.y) / (v.x * v.x + v.y * v.y).max(1e-18)).clamp(0.0, 1.0);
    p.dist(Pt::new(a.x + v.x * t, a.y + v.y * t))
}

pub fn signed_area(poly: &[Pt]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        s += a.x * b.y - b.x * a.y;
    }
    s / 2.0
}

pub fn area(poly: &[Pt]) -> f64 {
    signed_area(poly).abs()
}

/// Removes duplicate consecutive points and a closing point equal to the first.
pub fn clean(poly: &[Pt]) -> Vec<Pt> {
    const EPS: f64 = 1e-6;
    let mut out: Vec<Pt> = Vec::with_capacity(poly.len());
    for &p in poly {
        if out.last().is_none_or(|l| l.dist(p) > EPS) {
            out.push(p);
        }
    }
    while out.len() > 1 && out[0].dist(*out.last().unwrap()) <= EPS {
        out.pop();
    }
    out
}

/// Ray-casting point-in-polygon test. Points exactly on an edge may go either way.
pub fn point_in_polygon(p: Pt, poly: &[Pt]) -> bool {
    let n = poly.len();
    let mut inside = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let a = poly[i];
        let b = poly[j];
        if (a.y > p.y) != (b.y > p.y) {
            let x = (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
            if p.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn cross(o: Pt, a: Pt, b: Pt) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// Strict crossing of two segments (touching at an endpoint or collinear overlap does not count).
fn segments_cross(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    const EPS: f64 = 1e-9;
    let d1 = cross(c, d, a);
    let d2 = cross(c, d, b);
    let d3 = cross(a, b, c);
    let d4 = cross(a, b, d);
    ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
}

/// A point guaranteed to be strictly inside a simple polygon (centroid of its first ear).
pub fn interior_point(poly: &[Pt]) -> Option<Pt> {
    let tris = triangulate(poly);
    let ccw = ccw_points(poly);
    // Prefer the largest triangle so the point sits well inside.
    let best = tris.iter().max_by(|a, b| {
        tri_area(&ccw, a)
            .partial_cmp(&tri_area(&ccw, b))
            .unwrap_or(std::cmp::Ordering::Equal)
    })?;
    let (a, b, c) = (ccw[best[0]], ccw[best[1]], ccw[best[2]]);
    Some(Pt::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0))
}

fn tri_area(pts: &[Pt], t: &[usize; 3]) -> f64 {
    cross(pts[t[0]], pts[t[1]], pts[t[2]]).abs()
}

/// True when the interiors of two simple polygons overlap. Touching edges do not count.
pub fn polygons_overlap(a: &[Pt], b: &[Pt]) -> bool {
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    if !BBox::of(a).overlaps(&BBox::of(b)) {
        return false;
    }
    let (na, nb) = (a.len(), b.len());
    for i in 0..na {
        let (p1, p2) = (a[i], a[(i + 1) % na]);
        for j in 0..nb {
            if segments_cross(p1, p2, b[j], b[(j + 1) % nb]) {
                return true;
            }
        }
    }
    // No strict crossings: disjoint, touching, sharing collinear edges, or nested.
    // Sample just inside every boundary piece of one polygon and test it against the other.
    edge_inside_other(a, b) || edge_inside_other(b, a)
}

/// Overlaps shallower than this (mm) do not count as problems. They are far below cutting precision,
/// and Diamino's own markers contain them: touching pieces rounded to 0.1 mm overlap by up to ~0.2 mm.
pub const OVERLAP_TOL: f64 = 0.3;

/// True when two polygons overlap by more than `OVERLAP_TOL`: they still overlap after each is
/// shrunk by half the tolerance.
pub fn overlap_beyond_tol(a: &[Pt], b: &[Pt]) -> bool {
    overlap_beyond(a, b, OVERLAP_TOL)
}

/// True when two polygons still overlap after each is shrunk by `depth / 2` (so, roughly, when they
/// overlap by more than `depth`).
pub fn overlap_beyond(a: &[Pt], b: &[Pt], depth: f64) -> bool {
    polygons_overlap(a, b) && (depth <= 0.0 || polygons_overlap(&offset(a, -depth / 2.0), &offset(b, -depth / 2.0)))
}

/// Splits each edge of `a` where it meets `b`, nudges the midpoint of each part slightly into `a`,
/// and reports whether any such point lies inside `b`.
fn edge_inside_other(a: &[Pt], b: &[Pt]) -> bool {
    let a = ccw_points(a);
    let bb = BBox::of(&a);
    let eps = (bb.width().max(bb.height()) * 1e-7).max(1e-7);
    let tol = eps;
    let nb = b.len();
    for i in 0..a.len() {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        let d = q - p;
        let len = (d.x * d.x + d.y * d.y).sqrt();
        if len < 1e-12 {
            continue;
        }
        let mut ts = vec![0.0, 1.0];
        for j in 0..nb {
            let (c, e) = (b[j], b[(j + 1) % nb]);
            let f = e - c;
            let denom = d.x * f.y - d.y * f.x;
            let cp = c - p;
            if denom.abs() > 1e-12 {
                let t = (cp.x * f.y - cp.y * f.x) / denom;
                let u = (cp.x * d.y - cp.y * d.x) / denom;
                if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u) {
                    ts.push(t.clamp(0.0, 1.0));
                }
            }
            // Vertices of b lying on this edge (covers collinear overlaps).
            let t = (cp.x * d.x + cp.y * d.y) / (len * len);
            if (0.0..=1.0).contains(&t) {
                let on = Pt::new(p.x + d.x * t, p.y + d.y * t);
                if on.dist(c) <= tol {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap());
        let inward = Pt::new(-d.y / len * eps * 10.0, d.x / len * eps * 10.0);
        for w in ts.windows(2) {
            if w[1] - w[0] < 1e-9 {
                continue;
            }
            let tm = (w[0] + w[1]) / 2.0;
            let sample = Pt::new(p.x + d.x * tm, p.y + d.y * tm) + inward;
            if point_in_polygon(sample, b) {
                return true;
            }
        }
    }
    false
}

/// Returns the polygon in counter-clockwise order.
pub fn ccw_points(poly: &[Pt]) -> Vec<Pt> {
    let mut v = poly.to_vec();
    if signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

/// Ear-clipping triangulation. Indices refer to `ccw_points(poly)`.
pub fn triangulate(poly: &[Pt]) -> Vec<[usize; 3]> {
    let pts = ccw_points(poly);
    let n = pts.len();
    let mut out = Vec::new();
    if n < 3 {
        return out;
    }
    let mut idx: Vec<usize> = (0..n).collect();
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[i0], pts[i1], pts[i2]);
            if cross(a, b, c) <= 1e-12 {
                continue; // reflex or degenerate
            }
            let blocked = idx.iter().any(|&j| {
                j != i0 && j != i1 && j != i2 && point_in_triangle(pts[j], a, b, c)
            });
            if !blocked {
                out.push([i0, i1, i2]);
                idx.remove(k);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Degenerate polygon (self-touching / collinear runs): drop a collinear vertex and retry.
            let m = idx.len();
            let pos = (0..m)
                .min_by(|&x, &y| {
                    let ax = cross(pts[idx[(x + m - 1) % m]], pts[idx[x]], pts[idx[(x + 1) % m]]).abs();
                    let ay = cross(pts[idx[(y + m - 1) % m]], pts[idx[y]], pts[idx[(y + 1) % m]]).abs();
                    ax.partial_cmp(&ay).unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap();
            idx.remove(pos);
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

fn point_in_triangle(p: Pt, a: Pt, b: Pt, c: Pt) -> bool {
    let d1 = cross(a, b, p);
    let d2 = cross(b, c, p);
    let d3 = cross(c, a, p);
    d1 >= -1e-12 && d2 >= -1e-12 && d3 >= -1e-12
}

/// Orientation of a piece on the marker: quarter turns (0..4) after an optional mirror.
/// The mirror flips across the grain line (y -> -y), so the grain stays along the marker length.
pub fn orient(outline: &[Pt], quarter_turns: u8, flipped: bool) -> Vec<Pt> {
    orient_tilt(outline, quarter_turns, flipped, 0.0)
}

pub fn orient_point(p: Pt, outline: &[Pt], quarter_turns: u8, flipped: bool) -> Pt {
    orient_point_tilt(p, outline, quarter_turns, flipped, 0.0)
}

/// Mirror, quarter turns, then a fine rotation of `tilt_deg` degrees (counter-clockwise),
/// all about the origin. Quarter turns stay exact; only a non-zero tilt uses trigonometry.
pub fn turn(p: Pt, quarter_turns: u8, flipped: bool, tilt_deg: f64) -> Pt {
    let p = if flipped { Pt::new(p.x, -p.y) } else { p };
    let p = rotate_quarter(p, quarter_turns);
    if tilt_deg == 0.0 {
        p
    } else {
        let (s, c) = tilt_deg.to_radians().sin_cos();
        Pt::new(p.x * c - p.y * s, p.x * s + p.y * c)
    }
}

/// Like `orient`, with an extra fine rotation; the result's bounding box starts at (0, 0).
pub fn orient_tilt(outline: &[Pt], quarter_turns: u8, flipped: bool, tilt_deg: f64) -> Vec<Pt> {
    let pts: Vec<Pt> = outline.iter().map(|&p| turn(p, quarter_turns, flipped, tilt_deg)).collect();
    normalize(&pts)
}

/// Where point `p` (in the outline's frame) ends up after `orient_tilt`.
pub fn orient_point_tilt(p: Pt, outline: &[Pt], quarter_turns: u8, flipped: bool, tilt_deg: f64) -> Pt {
    let moved: Vec<Pt> = outline.iter().map(|&q| turn(q, quarter_turns, flipped, tilt_deg)).collect();
    turn(p, quarter_turns, flipped, tilt_deg) - BBox::of(&moved).min
}

/// Perimeter of a closed polygon.
pub fn perimeter(poly: &[Pt]) -> f64 {
    (0..poly.len()).map(|i| poly[i].dist(poly[(i + 1) % poly.len()])).sum()
}

/// Keeps the part of `poly` on the left of the directed line a→b (Sutherland–Hodgman).
/// For concave shapes cut more than once the pieces stay joined along the line.
pub fn clip_half_plane(poly: &[Pt], a: Pt, b: Pt) -> Vec<Pt> {
    let d = b - a;
    let side = |p: Pt| d.x * (p.y - a.y) - d.y * (p.x - a.x);
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            let t = sp / (sp - sq);
            out.push(Pt::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t));
        }
    }
    clean(&out)
}

/// Convex hull, counter-clockwise (Andrew's monotone chain).
pub fn convex_hull(pts: &[Pt]) -> Vec<Pt> {
    let mut p: Vec<Pt> = pts.to_vec();
    p.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal).then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal)));
    p.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if p.len() < 3 {
        return p;
    }
    let cross = |o: Pt, a: Pt, b: Pt| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut lower: Vec<Pt> = Vec::new();
    for &q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], q) <= 0.0 {
            lower.pop();
        }
        lower.push(q);
    }
    let mut upper: Vec<Pt> = Vec::new();
    for &q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], q) <= 0.0 {
            upper.pop();
        }
        upper.push(q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Grows a polygon outwards by `d`. Corners are mitred, with long mitres bevelled at 2·d.
/// Works for any simple polygon; check the result with `self_intersects` for deep concave notches.
pub fn offset(poly: &[Pt], d: f64) -> Vec<Pt> {
    let p = ccw_points(poly);
    let n = p.len();
    let mut out = Vec::new();
    // Outward normal of edge i→i+1 for a CCW polygon is (dy, -dx).
    let normal = |a: Pt, b: Pt| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = (dx * dx + dy * dy).sqrt().max(1e-12);
        Pt::new(dy / l, -dx / l)
    };
    for i in 0..n {
        let (prev, cur, next) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let (n1, n2) = (normal(prev, cur), normal(cur, next));
        let bis = Pt::new(n1.x + n2.x, n1.y + n2.y);
        let bl = (bis.x * bis.x + bis.y * bis.y).sqrt();
        let cos_half = bl / 2.0;
        if bl < 1e-9 || cos_half < 0.5 {
            // Very sharp corner: bevel with two points.
            out.push(Pt::new(cur.x + n1.x * d, cur.y + n1.y * d));
            out.push(Pt::new(cur.x + n2.x * d, cur.y + n2.y * d));
        } else {
            let k = d / cos_half / bl;
            out.push(Pt::new(cur.x + bis.x * k, cur.y + bis.y * k));
        }
    }
    clean(&out)
}

/// True when two non-adjacent edges of the polygon cross.
pub fn self_intersects(poly: &[Pt]) -> bool {
    let n = poly.len();
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segments_cross(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

/// Scales about the origin.
pub fn scale(poly: &[Pt], sx: f64, sy: f64) -> Vec<Pt> {
    poly.iter().map(|p| Pt::new(p.x * sx, p.y * sy)).collect()
}

fn rotate_quarter(p: Pt, q: u8) -> Pt {
    match q % 4 {
        0 => p,
        1 => Pt::new(-p.y, p.x),
        2 => Pt::new(-p.x, -p.y),
        _ => Pt::new(p.y, -p.x),
    }
}

/// Moves a polygon so its bounding box starts at (0, 0).
pub fn normalize(poly: &[Pt]) -> Vec<Pt> {
    let bb = BBox::of(poly);
    poly.iter().map(|&p| p - bb.min).collect()
}

pub fn translate(poly: &[Pt], d: Pt) -> Vec<Pt> {
    poly.iter().map(|&p| p + d).collect()
}

/// Rotates points around the origin by `angle` radians.
pub fn rotate(poly: &[Pt], angle: f64) -> Vec<Pt> {
    let (s, c) = angle.sin_cos();
    poly.iter()
        .map(|p| Pt::new(p.x * c - p.y * s, p.x * s + p.y * c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(s: f64) -> Vec<Pt> {
        vec![Pt::new(0.0, 0.0), Pt::new(s, 0.0), Pt::new(s, s), Pt::new(0.0, s)]
    }

    #[test]
    fn clip_hull_offset() {
        let half = clip_half_plane(&square(10.0), Pt::new(5.0, 0.0), Pt::new(5.0, 10.0));
        assert!((area(&half) - 50.0).abs() < 1e-9, "{}", area(&half));
        let bb = BBox::of(&half);
        assert!((bb.max.x - 5.0).abs() < 1e-9);
        let l = vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 2.0), Pt::new(2.0, 2.0), Pt::new(2.0, 10.0), Pt::new(0.0, 10.0)];
        assert!((area(&convex_hull(&l)) - 68.0).abs() < 1e-9, "{}", area(&convex_hull(&l)));
        let grown = offset(&square(10.0), 1.0);
        assert!((area(&grown) - 144.0).abs() < 1e-6, "{}", area(&grown));
        assert!(!self_intersects(&offset(&l, 0.5)));
        assert!(self_intersects(&[Pt::new(0.0, 0.0), Pt::new(10.0, 10.0), Pt::new(10.0, 0.0), Pt::new(0.0, 10.0)]));
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<Pt> {
        vec![Pt::new(x, y), Pt::new(x + w, y), Pt::new(x + w, y + h), Pt::new(x, y + h)]
    }

    #[test]
    fn area_of_rectangle() {
        assert_eq!(area(&rect(0.0, 0.0, 10.0, 5.0)), 50.0);
    }

    #[test]
    fn overlap_detects_crossing_touching_and_containment() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        assert!(polygons_overlap(&a, &rect(5.0, 5.0, 10.0, 10.0)), "crossing");
        assert!(!polygons_overlap(&a, &rect(10.0, 0.0, 10.0, 10.0)), "touching edge");
        assert!(!polygons_overlap(&a, &rect(20.0, 0.0, 5.0, 5.0)), "apart");
        assert!(polygons_overlap(&a, &rect(2.0, 2.0, 3.0, 3.0)), "inside");
        assert!(polygons_overlap(&a, &a.clone()), "identical");
    }

    #[test]
    fn hairline_overlaps_are_tolerated() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        assert!(!overlap_beyond_tol(&a, &rect(9.9, 0.0, 10.0, 10.0)), "0.1 mm, like Diamino's rounding");
        assert!(overlap_beyond_tol(&a, &rect(9.0, 0.0, 10.0, 10.0)), "1 mm");
        // A thin strip right across: no vertex of either lies inside the other.
        assert!(overlap_beyond_tol(&a, &rect(-5.0, 4.0, 20.0, 2.0)), "crossing strip");
        assert!(overlap_beyond_tol(&a, &rect(2.0, 2.0, 3.0, 3.0)), "inside");
    }

    #[test]
    fn overlap_handles_concave_shapes() {
        // U shape with a small square sitting in the notch (not overlapping).
        let u = vec![
            Pt::new(0.0, 0.0),
            Pt::new(30.0, 0.0),
            Pt::new(30.0, 30.0),
            Pt::new(20.0, 30.0),
            Pt::new(20.0, 10.0),
            Pt::new(10.0, 10.0),
            Pt::new(10.0, 30.0),
            Pt::new(0.0, 30.0),
        ];
        assert!(!polygons_overlap(&u, &rect(11.0, 12.0, 8.0, 8.0)));
        assert!(polygons_overlap(&u, &rect(5.0, 12.0, 8.0, 8.0)));
    }

    #[test]
    fn triangulation_covers_area() {
        let u = vec![
            Pt::new(0.0, 0.0),
            Pt::new(30.0, 0.0),
            Pt::new(30.0, 30.0),
            Pt::new(20.0, 30.0),
            Pt::new(20.0, 10.0),
            Pt::new(10.0, 10.0),
            Pt::new(10.0, 30.0),
            Pt::new(0.0, 30.0),
        ];
        let pts = ccw_points(&u);
        let total: f64 = triangulate(&u).iter().map(|t| tri_area(&pts, t) / 2.0).sum();
        assert!((total - area(&u)).abs() < 1e-6);
    }

    #[test]
    fn orient_keeps_size_and_normalizes() {
        let r = rect(5.0, 5.0, 40.0, 10.0);
        let o = orient(&r, 1, false);
        let bb = BBox::of(&o);
        assert_eq!((bb.min.x, bb.min.y), (0.0, 0.0));
        assert!((bb.width() - 10.0).abs() < 1e-9 && (bb.height() - 40.0).abs() < 1e-9);
        let f = orient(&r, 2, true);
        assert!((area(&f) - 400.0).abs() < 1e-9);
    }
}
