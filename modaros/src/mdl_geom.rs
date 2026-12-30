//! Works out the shapes in an `.MDL` model at its base size. Many points and curves are stored as
//! links to others; this follows the links.
//!
//! What the records mean (worked out Dec 2026 from the 1996 to 2010 sample models):
//! - `Lieu` (point): plain `x`,`y`; or `Vect` + `x`,`y` = offset in that direction's frame; or
//!   `Crb` + `Reg` = share of the curve's length (0 to 1); or `Crb` + `Lieu` + `VCurv` = distance along
//!   the curve from another point; or `Crb` + `ci` = crossing of two curves nearest to `Lieu`; or
//!   `Lieu` + `Transpo` = a moved or mirrored copy.
//! - `Vect` (direction at a point): towards point `c`, or along the tangent of `Crb`, or following another
//!   `Vect`, or along x; then turned by `a`.
//! - `Transpo`: mirror over the direction `f`, or move from one direction to another (`from`, `to`).
//! - `Crb` (curve): `Sc` = through points; `CrTr` = moved or mirrored curve; `PsP` = parallel at the
//!   distances in `VCout`; `Bz` = Bezier with handles in `PgA` (a point) or `PgC` (turns and
//!   stretches the arm it would have without one). The side of parallels is our reading, not confirmed.
//! - `Mrg` = one side of a piece outline, on curve `f` (seam) or `d` (cut).

use crate::geom::Pt;
use crate::mdl::{arcs, interp, Model, Obj};
use crate::model::{LinePt, Shape};
use crate::seam::{Corner, Pleat};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Curve {
    /// Dense points along the curve.
    pub path: Vec<Pt>,
    /// The points it was defined with, when it is a plain curve through points.
    pub def: Vec<LinePt>,
    /// Index in `path` of each point that starts or ends a section.
    pub knots: Vec<usize>,
    /// Parallels count positions as a share of the length (0 to 1), not in sections.
    pub by_share: bool,
}

impl Curve {
    pub(crate) fn len(&self) -> f64 {
        self.path.windows(2).map(|w| w[0].dist(w[1])).sum()
    }

    /// Point at distance `s`; carries on straight past either end.
    fn at(&self, s: f64) -> Pt {
        self.at_dir(s).0
    }

    pub(crate) fn at_dir(&self, s: f64) -> (Pt, f64) {
        let mut left = s;
        let n = self.path.len();
        for (k, w) in self.path.windows(2).enumerate() {
            let d = w[0].dist(w[1]);
            if d > 1e-9 && (left <= d || k + 2 == n) {
                let u = left / d;
                let q = Pt::new(w[0].x + (w[1].x - w[0].x) * u, w[0].y + (w[1].y - w[0].y) * u);
                return (q, (w[1].y - w[0].y).atan2(w[1].x - w[0].x));
            }
            left -= d;
        }
        (self.path.first().copied().unwrap_or_default(), 0.0)
    }

    /// Distance along the curve of the place nearest to `p`, and how far `p` is from it.
    pub fn locate(&self, p: Pt) -> (f64, f64) {
        let (mut best, mut far, mut s) = (0.0, f64::INFINITY, 0.0);
        for w in self.path.windows(2) {
            let d = w[0].dist(w[1]);
            if d < 1e-9 {
                continue;
            }
            let v = w[1] - w[0];
            let u = (((p.x - w[0].x) * v.x + (p.y - w[0].y) * v.y) / (d * d)).clamp(0.0, 1.0);
            let e = p.dist(Pt::new(w[0].x + v.x * u, w[0].y + v.y * u));
            if e < far - 1e-9 {
                (best, far) = (s + u * d, e);
            }
            s += d;
        }
        (best, far)
    }

    /// The part between two points on the curve, in that order.
    pub fn between(&self, a: Pt, b: Pt) -> Vec<Pt> {
        let (sa, sb) = (self.locate(a).0, self.locate(b).0);
        let (lo, hi) = (sa.min(sb), sa.max(sb));
        let mut out = vec![if sa <= sb { a } else { b }];
        let mut s = 0.0;
        for (k, p) in self.path.iter().enumerate() {
            if k > 0 {
                s += self.path[k - 1].dist(*p);
            }
            if s > lo + 1e-6 && s < hi - 1e-6 {
                out.push(*p);
            }
        }
        out.push(if sa <= sb { b } else { a });
        if sa > sb {
            out.reverse();
        }
        out
    }

    /// Parallel curve; `from` and `to` are the distances at its two ends (positive = left).
    pub fn parallel(&self, from: f64, to: f64) -> Curve {
        let mut p = self.path.clone();
        p.dedup_by(|a, b| a.dist(*b) < 1e-9);
        let total = self.len().max(1e-9);
        let n = p.len();
        if n < 2 {
            return self.clone();
        }
        let normal = |a: Pt, b: Pt| {
            let d = a.dist(b);
            Pt::new(-(b.y - a.y) / d, (b.x - a.x) / d)
        };
        let mut s = 0.0;
        let path = (0..n)
            .map(|k| {
                if k > 0 {
                    s += p[k - 1].dist(p[k]);
                }
                let w = from + (to - from) * s / total;
                let a = if k > 0 { normal(p[k - 1], p[k]) } else { normal(p[0], p[1]) };
                let b = if k + 1 < n { normal(p[k], p[k + 1]) } else { a };
                // Mitre at corners, limited where the line folds back sharply.
                let (mx, my) = (a.x + b.x, a.y + b.y);
                let m = (1.0 + a.x * b.x + a.y * b.y).max(0.2);
                Pt::new(p[k].x + mx / m * w, p[k].y + my / m * w)
            })
            .collect();
        let knots = (0..n).collect();
        Curve { path, def: Vec::new(), knots, by_share: true }
    }

    /// How much each part between two points counts in the numbers that say where on a line something is.
    /// Points go by threes, so a straight part that is left over (see `arcs`) also counts 2: the first 1 runs
    /// along it and the second stays at its end. Outlines exported by Modaris show this.
    fn widths(&self) -> Vec<f64> {
        let mut w = vec![1.0; self.knots.len().saturating_sub(1)];
        if w.len() + 1 == self.def.len() {
            let mut s = 0;
            for e in 1..self.def.len() {
                if self.def[e].corner || e + 1 == self.def.len() {
                    if (e - s) % 2 == 1 {
                        w[e - 1] = 2.0;
                    }
                    s = e;
                }
            }
        }
        w
    }

    /// A number from the model as a place counted in points: 2.5 is halfway between the third and the fourth.
    pub(crate) fn place(&self, v: f64) -> f64 {
        let mut left = v;
        let w = self.widths();
        for (k, w) in w.iter().enumerate() {
            if left <= *w {
                return k as f64 + left.min(1.0);
            }
            left -= w;
        }
        w.len() as f64 + left
    }

    /// The number the model has for a place counted in points.
    pub(crate) fn number(&self, place: f64) -> f64 {
        let w = self.widths();
        let k = (place.max(0.0) as usize).min(w.len());
        w[..k].iter().sum::<f64>() + place - k as f64
    }

    /// Point at a number from the model. Carries on straight past either end.
    pub(crate) fn at_section(&self, u: f64) -> Pt {
        let n = self.knots.len();
        if n < 2 {
            return self.path.first().copied().unwrap_or_default();
        }
        let lerp = |a: Pt, b: Pt, t: f64| Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let last = if self.by_share { 1.0 } else { self.widths().iter().sum() };
        if u < 0.0 || u > last {
            return self.at(if u < 0.0 { u } else { self.len() + u - last });
        }
        if self.by_share {
            return self.at(u * self.len());
        }
        let u = self.place(u);
        let k = (u.floor() as usize).min(n - 2);
        let (a, b) = (self.knots[k], self.knots[k + 1]);
        let f = a as f64 + (u - k as f64) * (b - a) as f64;
        let i = (f.floor() as usize).min(self.path.len() - 2);
        lerp(self.path[i], self.path[i + 1], f - i as f64)
    }

    /// The number for the place nearest to `p`.
    pub(crate) fn section(&self, p: Pt) -> f64 {
        let mut left = self.locate(p).0;
        if self.by_share {
            return left / self.len().max(1e-9);
        }
        let mut f = self.path.len() as f64 - 1.0;
        for (i, w) in self.path.windows(2).enumerate() {
            let d = w[0].dist(w[1]);
            if d > 1e-9 && left <= d {
                f = i as f64 + left / d;
                break;
            }
            left -= d;
        }
        let last = self.knots.len().saturating_sub(2);
        let k = self.knots.windows(2).position(|w| f <= w[1] as f64).unwrap_or(last);
        let (a, b) = (self.knots[k] as f64, self.knots[k + 1] as f64);
        self.number(k as f64 + if b > a { (f - a) / (b - a) } else { 0.0 })
    }

    pub(crate) fn crossings(&self, o: &Curve) -> Vec<Pt> {
        // Both curves are carried on past their ends, because linked lines may stop short.
        let ext = |c: &Curve| {
            let l = c.len();
            let mut p = c.path.clone();
            p.insert(0, c.at(-500.0));
            p.push(c.at(l + 500.0));
            p
        };
        let (a, b) = (ext(self), ext(o));
        let mut out = Vec::new();
        for u in a.windows(2) {
            for v in b.windows(2) {
                let (r, s, q) = (u[1] - u[0], v[1] - v[0], v[0] - u[0]);
                let d = r.x * s.y - r.y * s.x;
                if d.abs() < 1e-12 {
                    continue;
                }
                let (t, w) = ((q.x * s.y - q.y * s.x) / d, (q.x * r.y - q.y * r.x) / d);
                if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&w) {
                    out.push(Pt::new(u[0].x + r.x * t, u[0].y + r.y * t));
                }
            }
        }
        out
    }
}

/// The breakpoints of a rule on the one axis it varies on: distance from the base size, and place in the rule.
pub(crate) fn breaks(m: &Model, reg: &Obj) -> (String, Vec<(f64, usize)>) {
    let mut by: std::collections::BTreeMap<&str, Vec<(f64, usize)>> = Default::default();
    for (i, &t) in reg.ints("Tail").iter().enumerate() {
        for s in m.obj(t).map_or(&[][..], |t| t.ints("TlS")).iter().filter_map(|&s| m.obj(s)) {
            by.entry(m.axis(s.int("TEvol"))).or_default().push((s.int("n") as f64 / s.int("d").max(1) as f64, i));
        }
    }
    let varies = |v: &Vec<(f64, usize)>| v.iter().any(|p| (p.0 - v[0].0).abs() > 1e-9);
    let Some((axis, mut v)) = by.into_iter().find(|(_, v)| varies(v)) else { return Default::default() };
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    (axis.to_string(), v)
}

pub(crate) fn rule_at(m: &Model, reg: &Obj, f: &str, step: &Step) -> f64 {
    let x = reg.floats(f);
    let (axis, b) = breaks(m, reg);
    let p: Vec<(f64, f64, f64)> = b.iter().filter_map(|&(n, i)| Some((n, *x.get(i)?, 0.0))).collect();
    if p.is_empty() {
        return x.first().copied().unwrap_or(0.0);
    }
    interp(&p, step.get(&axis).copied().unwrap_or(0.0)).0
}

fn turn(p: Pt, a: f64) -> Pt {
    let (s, c) = a.sin_cos();
    Pt::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

enum Move {
    Mirror(Pt, f64),
    Rigid(Pt, f64, Pt, f64),
    Both(Box<Move>, Box<Move>),
}

impl Move {
    fn apply(&self, p: Pt) -> Pt {
        match self {
            &Move::Mirror(o, a) => {
                let q = turn(p - o, -a);
                turn(Pt::new(q.x, -q.y), a) + o
            }
            &Move::Rigid(o, a, o2, a2) => turn(p - o, a2 - a) + o2,
            Move::Both(a, b) => b.apply(a.apply(p)),
        }
    }
}

/// How close a corner must be to its lines, in mm.
const ON_LINE: f64 = 0.05;
/// A corner is never moved further than this onto the crossing of its lines. Modaris was seen to move one 29 mm.
const MAX_SHIFT: f64 = 500.0;

pub struct Outline {
    pub sides: Vec<Vec<Pt>>,
    /// Seam allowance of each side: its width at the start and at the end, in mm.
    pub seams: Vec<(f64, f64)>,
    /// How the allowance is cut where each side starts.
    pub corners: Vec<Corner>,
    pub pleats: Vec<Pleat>,
    /// Furthest a corner was moved onto the crossing of its two sides.
    pub moved: f64,
    /// Largest distance left between a corner and its line; 0 when everything joins.
    pub gap: f64,
}

impl Outline {
    pub fn points(&self) -> Vec<LinePt> {
        let mut out: Vec<LinePt> = Vec::new();
        for s in &self.sides {
            out.extend(s[..s.len() - 1].iter().map(|&at| LinePt { at, corner: true, rec: None }));
        }
        out
    }
}

pub struct Resolver<'a> {
    m: &'a Model,
    points: RefCell<HashMap<i64, Option<Pt>>>,
    curves: RefCell<HashMap<i64, Option<std::rc::Rc<Curve>>>>,
    handles: HashMap<i64, Vec<&'a Obj>>,
    /// How many moves are being worked out inside one another.
    moves: std::cell::Cell<u32>,
    /// The same for points.
    depth: std::cell::Cell<u32>,
    sized: Option<Sized<'a>>,
}

/// How far from the base size on each axis, by the name of the axis.
pub type Step = HashMap<String, f64>;

struct Sized<'a> {
    step: Step,
    base: Box<Resolver<'a>>,
    /// Curve points without a rule, with their curve and place on it.
    follow: HashMap<i64, (i64, usize)>,
}

/// Longer chains of linked objects than these are damage, not a pattern.
const MAX_MOVES: u32 = 12;
const MAX_CHAIN: u32 = 5000;

type R<T> = Result<T, String>;

impl<'a> Resolver<'a> {
    pub fn new(m: &'a Model) -> Self {
        let mut handles: HashMap<i64, Vec<&Obj>> = HashMap::new();
        for o in &m.objs {
            if o.kind == "PgA" || o.kind == "PgC" {
                handles.entry(o.int("Bz")).or_default().push(o);
            }
        }
        Resolver { m, points: Default::default(), curves: Default::default(), handles, moves: Default::default(), depth: Default::default(), sized: None }
    }

    /// The same shapes in another size.
    pub fn at(m: &'a Model, step: Step) -> Self {
        let mut r = Resolver::new(m);
        let mut follow = HashMap::new();
        for (k, o) in m.of_kind("Sc").chain(m.of_kind("Bz")) {
            let l = o.ints("Lieu");
            for (i, &p) in l.iter().enumerate() {
                if !r.is_anchor(o, i) {
                    follow.entry(p).or_insert((k, i));
                }
            }
        }
        r.sized = Some(Sized { step, base: Box::new(Resolver::new(m)), follow });
        r
    }

    /// Whether point `i` of a curve has a place of its own in every size. The others keep their
    /// place between the anchors on either side. That goes for corners too, as Modaris shows.
    fn is_anchor(&self, curve: &Obj, i: usize) -> bool {
        let l = curve.ints("Lieu");
        if i == 0 || i + 1 >= l.len() {
            return true;
        }
        self.m.obj(l[i]).is_none_or(|p| p.float("x").is_none() || p.int("Vect") > 0 || !p.ints("Loi").is_empty())
    }

    /// Change of a rule's `x` or `y` from the base size to this one.
    fn change(&self, reg: i64, f: &str) -> f64 {
        let (Some(s), Some(reg)) = (&self.sized, self.m.obj(reg)) else { return 0.0 };
        rule_at(self.m, reg, f, &s.step) - rule_at(self.m, reg, f, &Step::new())
    }

    fn follow(&self, base: &Resolver<'a>, curve: i64, i: usize) -> R<Pt> {
        let o = self.m.obj(curve).ok_or("a curve is missing")?;
        let l = o.ints("Lieu");
        let s = (0..i).rev().find(|&n| self.is_anchor(o, n)).unwrap_or(0);
        let e = (i + 1..l.len()).find(|&n| self.is_anchor(o, n)).unwrap_or(l.len() - 1);
        let (a, b, p) = (base.point(l[s])?, base.point(l[e])?, base.point(l[i])?);
        let (a2, b2) = (self.point(l[s])?, self.point(l[e])?);
        let (v, w, z) = (b - a, b2 - a2, p - a);
        let l2 = v.x * v.x + v.y * v.y;
        let (re, im) = if l2 > 1e-12 { ((w.x * v.x + w.y * v.y) / l2, (w.y * v.x - w.x * v.y) / l2) } else { (1.0, 0.0) };
        Ok(Pt::new(z.x * re - z.y * im + a2.x, z.x * im + z.y * re + a2.y))
    }

    fn get(&self, k: i64, kind: &str) -> R<&'a Obj> {
        self.m.obj(k).filter(|o| o.kind == kind).ok_or_else(|| format!("{kind} {k} is missing"))
    }

    pub fn point(&self, k: i64) -> R<Pt> {
        if let Some(p) = self.points.borrow().get(&k) {
            return p.ok_or_else(|| format!("point {k} depends on itself or cannot be worked out"));
        }
        self.points.borrow_mut().insert(k, None);
        if self.depth.get() >= MAX_CHAIN {
            return Err(format!("point {k} depends on too many others"));
        }
        self.depth.set(self.depth.get() + 1);
        let p = self.point_new(k);
        self.depth.set(self.depth.get() - 1);
        let p = p?;
        if !p.x.is_finite() || !p.y.is_finite() {
            return Err(format!("point {k} has no valid position"));
        }
        self.points.borrow_mut().insert(k, Some(p));
        Ok(p)
    }

    fn point_new(&self, k: i64) -> R<Pt> {
        let o = self.get(k, "Lieu")?;
        if let (Some(x), Some(y)) = (o.float("x"), o.float("y")) {
            let p = Pt::new(x, y);
            if o.int("Vect") > 0 {
                let (at, a) = self.vector(o.int("Vect"))?;
                return Ok(turn(p, a) + at);
            }
            let Some(s) = &self.sized else { return Ok(p) };
            if let Some(&(c, i)) = s.follow.get(&k) {
                return self.follow(&s.base, c, i);
            }
            let mut q = p;
            for l in o.ints("Loi").iter().filter_map(|&l| self.m.obj(l)) {
                let by = Pt::new(self.change(l.int("Reg"), "x"), self.change(l.int("Reg"), "y"));
                q = q + if l.int("Vect") > 0 { turn(by, s.base.vector(l.int("Vect"))?.1) } else { by };
            }
            return Ok(q);
        }
        if o.int("Transpo") > 0 {
            return Ok(self.movement(o.int("Transpo"))?.apply(self.point(o.int("Lieu"))?));
        }
        let c = self.curve(o.int("Crb"))?;
        if o.int("ci") > 0 {
            let near = self.point(o.int("Lieu"))?;
            let hits = c.crossings(&*self.curve(o.int("ci"))?);
            return hits.into_iter().min_by(|a, b| a.dist(near).total_cmp(&b.dist(near))).ok_or_else(|| format!("point {k}: the two lines do not cross"));
        }
        if o.int("VCurv") > 0 {
            let v = self.get(o.int("VCurv"), "VCurv")?;
            let v = v.float("val").unwrap_or(0.0) + self.change(v.int("Reg"), "x");
            let from = c.locate(self.point(o.int("Lieu"))?).0;
            return Ok(c.at(from + if o.int("inv") == 1 { -v } else { v }));
        }
        Ok(c.at_section(self.m.at_base(self.get(o.int("Reg"), "Reg")?).ok_or("empty rule")? + self.change(o.int("Reg"), "x")))
    }

    /// Position and angle of a direction.
    pub fn vector(&self, k: i64) -> R<(Pt, f64)> {
        self.vector_at(k, 0)
    }

    fn vector_at(&self, k: i64, depth: u8) -> R<(Pt, f64)> {
        if depth > 20 {
            return Err(format!("direction {k} depends on itself"));
        }
        let v = self.get(k, "Vect")?;
        let at = self.point(v.int("Lieu"))?;
        let base = if v.int("c") > 0 {
            let c = self.point(v.int("c"))?;
            (c.y - at.y).atan2(c.x - at.x)
        } else if v.int("Crb") > 0 {
            let c = self.curve(v.int("Crb"))?;
            c.at_dir(c.locate(at).0).1
        } else if v.int("Vect") > 0 {
            self.vector_at(v.int("Vect"), depth + 1)?.1
        } else {
            0.0
        };
        Ok((at, base + v.float("a").unwrap_or(0.0)))
    }

    fn movement(&self, k: i64) -> R<Move> {
        if self.moves.get() >= MAX_MOVES {
            return Err(format!("move {k} depends on itself"));
        }
        self.moves.set(self.moves.get() + 1);
        let m = self.movement_new(k);
        self.moves.set(self.moves.get() - 1);
        m
    }

    fn movement_new(&self, k: i64) -> R<Move> {
        let t = self.get(k, "Transpo")?;
        if t.int("f") > 0 {
            let (p, a) = self.vector(t.int("f"))?;
            return Ok(Move::Mirror(p, a));
        }
        let kind = |k: i64| self.m.obj(k).map(|o| o.kind.as_str());
        if kind(t.int("from")) == Some("Transpo") && t.int("from") != k {
            return Ok(Move::Both(Box::new(self.movement(t.int("from"))?), Box::new(self.movement(t.int("to"))?)));
        }
        let ((p, a), (q, b)) = (self.vector(t.int("from"))?, self.vector(t.int("to"))?);
        Ok(Move::Rigid(p, a, q, b))
    }

    pub fn curve(&self, k: i64) -> R<std::rc::Rc<Curve>> {
        if let Some(c) = self.curves.borrow().get(&k) {
            return c.clone().ok_or_else(|| format!("line {k} depends on itself or cannot be worked out"));
        }
        self.curves.borrow_mut().insert(k, None);
        let c = self.curve_new(k)?;
        if c.path.len() < 2 {
            return Err(format!("line {k} has fewer than 2 points"));
        }
        let c = std::rc::Rc::new(c);
        self.curves.borrow_mut().insert(k, Some(c.clone()));
        Ok(c)
    }

    fn curve_new(&self, k: i64) -> R<Curve> {
        let o = self.get(k, "Crb")?;
        if o.int("Sc") > 0 {
            let s = self.get(o.int("Sc"), "Sc")?;
            let car = s.ints("car");
            let n = s.ints("Lieu").len();
            let def = s
                .ints("Lieu")
                .iter()
                .enumerate()
                .map(|(i, &l)| Ok(LinePt { at: self.point(l)?, corner: i == 0 || i + 1 == n || car.get(i).copied().unwrap_or(1) == 1, rec: Some(l) }))
                .collect::<R<Vec<_>>>()?;
            let (path, knots) = smooth(&def);
            return Ok(Curve { path, def, knots, by_share: false });
        }
        if o.int("CrTr") > 0 {
            let t = self.get(o.int("CrTr"), "CrTr")?;
            let (c, mv) = (self.curve(t.int("Crb"))?, self.movement(t.int("Transpo"))?);
            return Ok(Curve {
                path: c.path.iter().map(|p| mv.apply(*p)).collect(),
                def: c.def.iter().map(|p| LinePt { at: mv.apply(p.at), corner: p.corner, rec: None }).collect(),
                knots: c.knots.clone(),
                by_share: c.by_share,
            });
        }
        if o.int("PsP") > 0 {
            let p = self.get(o.int("PsP"), "PsP")?;
            let c = self.curve(p.int("Crb"))?;
            let v = self.get(p.int("VCout"), "VCout")?;
            let (d, f) = (v.float("d").unwrap_or(0.0), v.float("f").unwrap_or(0.0));
            return Ok(c.parallel(d, f));
        }
        if o.int("Bz") > 0 {
            return self.bezier(o.int("Bz"));
        }
        Err(format!("line {k} is of a kind not read yet"))
    }

    /// The points of a Bezier and its handles. Handles 2k and 2k+1 belong to the start and the end of section k.
    fn handles_of(&self, k: i64) -> R<(Vec<Pt>, Vec<Pt>)> {
        let b = self.get(k, "Bz")?;
        let p = b.ints("Lieu").iter().map(|&l| self.point(l)).collect::<R<Vec<_>>>()?;
        let n = p.len();
        if n < 2 {
            return Err(format!("Bezier {k} has fewer than 2 points"));
        }
        let car = b.ints("car");
        let own = |i: usize| p[i / 2 + i % 2];
        let other = |i: usize| p[i / 2 + 1 - i % 2];
        let third = |i: usize| Pt::new((other(i).x - own(i).x) / 3.0, (other(i).y - own(i).y) / 3.0);
        if let Some(sized) = &self.sized {
            // Modaris works the handles out in the base size. In the others each section is turned and
            // stretched with its two ends.
            let (q, g) = sized.base.handles_of(k)?;
            let mut h: Vec<Pt> = (0..g.len())
                .map(|i| {
                    let (a, b) = (q[i / 2 + i % 2], q[i / 2 + 1 - i % 2]);
                    let (v, w, z) = (b - a, other(i) - own(i), g[i] - a);
                    let l2 = v.x * v.x + v.y * v.y;
                    if l2 < 1e-12 {
                        return own(i) + third(i);
                    }
                    let (re, im) = ((w.x * v.x + w.y * v.y) / l2, (w.y * v.x - w.x * v.y) / l2);
                    own(i) + Pt::new(z.x * re - z.y * im, z.x * im + z.y * re)
                })
                .collect();
            for g in self.handles.get(&k).into_iter().flatten().filter(|g| g.kind == "PgA") {
                if let Some(h) = h.get_mut(g.int("i") as usize) {
                    *h = self.point(g.int("Lieu"))?;
                }
            }
            return Ok((p, h));
        }
        // `v` is the arm of each handle.
        let smooth = |j: usize| j > 0 && j + 1 < n && car.get(j).copied().unwrap_or(1) == 0;
        let mut v: Vec<Pt> = (0..2 * (n - 1)).map(third).collect();
        // Through a smooth point the arms lie along the mean of the directions of the sections on either side.
        for j in (1..n - 1).filter(|&j| smooth(j)) {
            let (a, b) = (p[j - 1].dist(p[j]), p[j].dist(p[j + 1]));
            if a < 1e-9 || b < 1e-9 {
                continue;
            }
            let (u, w) = (p[j] - p[j - 1], p[j + 1] - p[j]);
            let m = Pt::new((u.x / a + w.x / b) / 2.0, (u.y / a + w.y / b) / 2.0);
            v[2 * j - 1] = Pt::new(-m.x * a / 3.0, -m.y * a / 3.0);
            v[2 * j] = Pt::new(m.x * b / 3.0, m.y * b / 3.0);
        }
        // An arm at a corner points halfway to the handle at the other end.
        for i in (0..v.len()).filter(|&i| !smooth(i / 2 + i % 2)) {
            let o = i ^ 1;
            if smooth(o / 2 + o % 2) {
                let q = own(o) + v[o] - own(i);
                v[i] = Pt::new(q.x / 2.0, q.y / 2.0);
            }
        }
        let mut h: Vec<Pt> = (0..v.len()).map(|i| own(i) + v[i]).collect();
        for g in self.handles.get(&k).into_iter().flatten() {
            let i = g.int("i") as usize;
            if i >= h.len() {
                continue;
            }
            h[i] = if g.kind == "PgA" {
                self.point(g.int("Lieu"))?
            } else {
                // Turns and stretches the arm.
                let (x, y) = (g.float("x").unwrap_or(1.0), g.float("y").unwrap_or(0.0));
                own(i) + Pt::new(v[i].x * x - v[i].y * y, v[i].y * x + v[i].x * y)
            };
        }
        Ok((p, h))
    }

    fn bezier(&self, k: i64) -> R<Curve> {
        let (p, h) = self.handles_of(k)?;
        let mut path = vec![p[0]];
        let mut knots = vec![0];
        for i in 0..p.len() - 1 {
            let (a, b, c, d) = (p[i], h[2 * i], h[2 * i + 1], p[i + 1]);
            let steps = ((a.dist(d) / 4.0).ceil() as usize).clamp(4, 64);
            for s in 1..=steps {
                let t = s as f64 / steps as f64;
                let u = 1.0 - t;
                let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                path.push(Pt::new(w[0] * a.x + w[1] * b.x + w[2] * c.x + w[3] * d.x, w[0] * a.y + w[1] * b.y + w[2] * c.y + w[3] * d.y));
            }
            knots.push(path.len() - 1);
        }
        Ok(Curve { path, def: Vec::new(), knots, by_share: false })
    }

    /// Outline of a piece. The sides are given separately, in order, each from corner to corner.
    pub fn outline(&self, piece: i64) -> R<Outline> {
        let conts: Vec<i64> = self.m.of_kind("Cont").filter(|(_, o)| o.int("Piec") == piece).map(|(k, _)| k).collect();
        let cont = conts.iter().copied().find(|&k| self.m.objs[k as usize].int("ferme") == 1).or(conts.first().copied()).ok_or("the piece has no outline")?;
        let sides: Vec<&Obj> = self.m.of_kind("Mrg").filter(|(_, o)| o.int("Cont") == cont).map(|(_, o)| o).collect();
        if sides.is_empty() {
            return Err("the piece has an empty outline".into());
        }
        let mut order = vec![0usize];
        while order.len() < sides.len() {
            let end = sides[*order.last().unwrap()].int("lf");
            let next = (0..sides.len()).find(|k| !order.contains(k) && sides[*k].int("ld") == end).ok_or("the sides of the outline do not join")?;
            order.push(next);
        }
        let mut curves = Vec::new();
        for &k in &order {
            let s = sides[k];
            curves.push(self.curve(if s.int("f") > 0 { s.int("f") } else { s.int("d") })?);
        }
        let kinds = order.iter().map(|&k| self.corner(sides[k])).collect();
        let n = order.len();
        let (mut corners, mut moved, mut gap) = (Vec::new(), 0.0f64, 0.0f64);
        for (i, &k) in order.iter().enumerate() {
            let p = self.point(sides[k].int("ld"))?;
            let (before, after) = (&curves[(i + n - 1) % n], &curves[i]);
            let off = |q: Pt| before.locate(q).1.max(after.locate(q).1);
            // A stored corner can lag behind its lines; the corner is then where they cross.
            let cross = (off(p) > ON_LINE)
                .then(|| before.crossings(after).into_iter().filter(|q| q.dist(p) < MAX_SHIFT).min_by(|a, b| a.dist(p).total_cmp(&b.dist(p))))
                .flatten();
            if let Some(q) = cross {
                moved = moved.max(q.dist(p));
                corners.push(q);
            } else {
                gap = gap.max(if off(p) > ON_LINE { off(p) } else { 0.0 });
                corners.push(p);
            }
        }
        let parts: Vec<Vec<Pt>> = (0..n)
            .map(|i| {
                let mut v = curves[i].between(corners[i], corners[(i + 1) % n]);
                v.dedup_by(|a, b| a.dist(*b) < 1e-6);
                v
            })
            .collect();
        if parts.iter().map(|p| p.len() - 1).sum::<usize>() < 3 {
            return Err("the outline has fewer than 3 points".into());
        }
        let seams = (0..n).map(|i| self.seam(sides[order[i]], &curves[i], corners[i], corners[(i + 1) % n])).collect();
        Ok(Outline { sides: parts, seams, corners: kinds, pleats: self.pleats(piece, cont)?, moved, gap })
    }

    /// Width of the seam allowance along a side. The side can have one of its own; otherwise its line has it.
    /// The widths of a line belong to its two ends, and a side can be a part of it or run the other way.
    fn seam(&self, side: &Obj, line: &Curve, from: Pt, to: Pt) -> (f64, f64) {
        let width = |w: i64| self.m.obj(w).map_or((0.0, 0.0), |w| (w.float("d").unwrap_or(0.0), w.float("f").unwrap_or(0.0)));
        let w = if side.int("VCout") > 0 {
            width(side.int("VCout"))
        } else {
            let (d, f) = width(self.m.obj(side.int("f")).map_or(0, |c| c.int("VCout")));
            let at = |p: Pt| if d == f { d } else { d + (f - d) * line.locate(p).0 / line.len().max(1e-9) };
            (at(from), at(to))
        };
        // How much narrower the allowance is on this piece, as for fusing.
        let less = width(side.int("Vther"));
        (w.0 - less.0, w.1 - less.1)
    }

    /// The pleats of a piece whose cloth is opened in its cut line.
    fn pleats(&self, piece: i64, cont: i64) -> R<Vec<Pleat>> {
        if !self.m.of_kind("Deplie").any(|(_, o)| o.int("Cont") == cont) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for (_, o) in self.m.of_kind("IntPiec").filter(|(_, o)| o.int("Piec") == piece) {
            for &k in o.ints("Pli") {
                let o = self.get(k, "Pli")?;
                // Which of the two is which only decides the side that stays in place, as in Modaris.
                let line = |a: &str, b: &str| Ok::<_, String>([self.point(o.int(a))?, self.point(o.int(b))?]);
                out.push(Pleat { edge: line("f1", "f2")?, fold: line("p1", "p2")? });
            }
        }
        Ok(out)
    }

    /// The corner where a side starts. Newer models give its full name, with sizes, in `nod`.
    fn corner(&self, side: &Obj) -> Corner {
        let name = |f: &str| self.m.sym(side.int(f)).trim();
        Corner::read(if name("nod").is_empty() { name("od") } else { name("nod") })
    }

    pub fn shape_of_curve(&self, k: i64) -> R<Shape> {
        let c = self.curve(k)?;
        let closed = self.get(k, "Crb")?.int("ferme") == 1;
        let pts = if c.def.is_empty() { c.path.iter().map(|&at| LinePt { at, corner: true, rec: None }).collect() } else { c.def.clone() };
        Ok(Shape::Line { pts, closed })
    }
}

/// Dense path through points, and where in it each point lies: straight between corners,
/// arcs through the others.
pub fn smooth(p: &[LinePt]) -> (Vec<Pt>, Vec<usize>) {
    let (mut out, mut knots) = (Vec::new(), Vec::new());
    let mut s = 0;
    for e in 1..p.len() {
        if p[e].corner || e + 1 == p.len() {
            let sect: Vec<Pt> = p[s..=e].iter().map(|q| q.at).collect();
            let c = arcs(&sect);
            // Each section starts exactly on its point.
            let mut from = 0;
            for q in &sect[..sect.len() - 1] {
                let k = (from..c.len()).find(|&k| c[k].dist(*q) < 1e-9).unwrap_or(from);
                knots.push(out.len() + k);
                from = k + 1;
            }
            out.extend(c);
            s = e;
        }
    }
    knots.push(out.len());
    out.extend(p.last().map(|q| q.at));
    (out, knots)
}
