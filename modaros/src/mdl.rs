//! Reader for Lectra Modaris / Diamino model files (`.MDL`), so Modaros can take piece shapes
//! straight from the models Diamino uses, with no export step in Diamino.
//!
//! The format (decoded Dec 2026 against Diamino's own DXF exports of the same pieces):
//! - A stream of little-endian records. A negative `i16` n starts a string of -n bytes; strings are
//!   numbered 1, 2, … in order and referred to by that number.
//! - Tag 0 declares a record layout: `u16` byte length, `u16` layout name, then per field
//!   `u16` name, `u8` type, `u8` size. Layouts are numbered 1, 2, … in order; any other positive tag
//!   is a record of that layout.
//! - A record stores its fields in order, with the `u32` byte length in place of each array field, and
//!   then the array data. Every record is an object, numbered 1, 2, … in file order; type 3 fields refer to
//!   those numbers.
//! - Types: 1 = f32, 2 = string number (u16), 3 = object number (i32), 4 = integer (1 or 4 bytes),
//!   0xFC = integer array, 0xFD = object array, 0xFF = f32 array.
//!
//! Geometry: a `Piec` has a closed `Cont` made of `Mrg` segments, each running from point `ld` to
//! point `lf` along curve `d` (`Crb` → `Sc`, whose `Lieu` list holds the points in mm, y up, and
//! `car` marks the points the curve must pass through as corners of its sections). Graded points
//! carry `Loi` rules: tables of x/y moves at breakpoints (`Reg` + `Tail` → `TlS`) along each grading
//! axis (`TEvol`, e.g. "Gradation" for sizes and "Conformation"), linear in between. Points without a
//! rule follow the graded points on either side by a similarity transform. Each section between
//! marked points is drawn with circular arcs, see `arcs`.
//! Checked on Lectra's PANTALON sample: every piece within 0.33 mm of Diamino's outline, both sizes.

use crate::geom::Pt;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(crate) enum Val {
    Int(i64),
    Float(f64),
    Sym(u16),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
}

#[derive(Clone, Debug)]
struct Layout {
    name: u16,
    fields: Vec<(u16, u8, u8)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Obj {
    pub(crate) kind: String,
    pub(crate) fields: HashMap<String, Val>,
}

impl Obj {
    pub(crate) fn int(&self, f: &str) -> i64 {
        match self.fields.get(f) {
            Some(Val::Int(v)) => *v,
            Some(Val::Sym(v)) => *v as i64,
            _ => 0,
        }
    }
    pub(crate) fn float(&self, f: &str) -> Option<f64> {
        match self.fields.get(f) {
            Some(Val::Float(v)) => Some(*v),
            _ => None,
        }
    }
    pub(crate) fn ints(&self, f: &str) -> &[i64] {
        match self.fields.get(f) {
            Some(Val::Ints(v)) => v,
            _ => &[],
        }
    }
    pub(crate) fn floats(&self, f: &str) -> &[f64] {
        match self.fields.get(f) {
            Some(Val::Floats(v)) => v,
            _ => &[],
        }
    }
}

/// A parsed model file.
pub struct Model {
    syms: Vec<String>,
    pub(crate) objs: Vec<Obj>,
    /// Piece name → object number of its `Piec`.
    names: HashMap<String, usize>,
    /// Grading axes in the model's order (e.g. "Gradation", "Conformation").
    axes: Vec<String>,
}

fn rd<const N: usize>(b: &[u8], i: usize) -> Result<[u8; N], String> {
    b.get(i..i + N).and_then(|s| s.try_into().ok()).ok_or_else(|| format!("model file ends early at byte {i}"))
}

/// Newer versions of Modaris protect what they save. Such files are left alone.
pub const PROTECTED: &str = "this model was saved by a newer Modaris in a protected form. In Modaris, use File, Export AAMA Format or Export ASTM Format, and open the .dxf";

impl Model {
    pub fn parse(b: &[u8]) -> Result<Model, String> {
        let note = b"TXT_INCOMPATIBLE_FILE_VERSION";
        if b[..b.len().min(256)].windows(note.len()).any(|w| w == note) {
            return Err(PROTECTED.into());
        }
        let mut syms = vec![String::new()];
        let mut layouts: Vec<Layout> = vec![Layout { name: 0, fields: Vec::new() }];
        let mut objs = vec![Obj { kind: String::new(), fields: HashMap::new() }];
        let mut i = 0usize;
        while i + 2 <= b.len() {
            let tag = i16::from_le_bytes(rd(b, i)?);
            if tag < 0 {
                let n = (-(tag as i32)) as usize;
                let s = b.get(i + 2..i + 2 + n).ok_or("model file ends inside a name")?;
                syms.push(s.iter().map(|&c| c as char).collect());
                i += 2 + n;
                continue;
            }
            if tag == 0 {
                let len = u16::from_le_bytes(rd(b, i + 2)?) as usize;
                if len < 2 {
                    i += 4;
                    continue;
                }
                let body = b.get(i + 4..i + 4 + len).ok_or("model file ends inside a layout")?;
                let name = u16::from_le_bytes([body[0], body[1]]);
                let fields = body[2..].chunks_exact(4).map(|c| (u16::from_le_bytes([c[0], c[1]]), c[2], c[3])).collect();
                layouts.push(Layout { name, fields });
                i += 4 + len;
                continue;
            }
            let lay = layouts.get(tag as usize).ok_or_else(|| format!("unknown record type {tag} at byte {i}"))?.clone();
            let mut j = i + 2;
            let mut lens = Vec::new();
            let sym = |k: u16| syms.get(k as usize).cloned().unwrap_or_default();
            let mut fields = HashMap::new();
            for &(f, t, s) in &lay.fields {
                if t >= 0xF0 {
                    lens.push(u32::from_le_bytes(rd(b, j)?) as usize);
                    j += 4;
                    continue;
                }
                let v = match (t, s) {
                    (1, 4) => Val::Float(f32::from_le_bytes(rd(b, j)?) as f64),
                    (2, 2) => Val::Sym(u16::from_le_bytes(rd(b, j)?)),
                    (_, 1) => Val::Int(rd::<1>(b, j)?[0] as i64),
                    (_, 2) => Val::Int(i16::from_le_bytes(rd(b, j)?) as i64),
                    (_, 4) => Val::Int(i32::from_le_bytes(rd(b, j)?) as i64),
                    (_, 8) => Val::Float(f64::from_le_bytes(rd(b, j)?)),
                    _ => return Err(format!("unknown field type {t}/{s} at byte {j}")),
                };
                fields.insert(sym(f), v);
                j += s as usize;
            }
            let mut li = 0;
            for &(f, t, s) in &lay.fields {
                if t < 0xF0 {
                    continue;
                }
                let n = lens[li];
                li += 1;
                let raw = b.get(j..j + n).ok_or("model file ends inside an array")?;
                let v = match (t, s) {
                    (0xFF, 4) => Val::Floats(raw.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64).collect()),
                    (_, 4) => Val::Ints(raw.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i64).collect()),
                    (_, 2) => Val::Ints(raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as i64).collect()),
                    _ => Val::Ints(raw.iter().map(|&c| c as i64).collect()),
                };
                fields.insert(sym(f), v);
                j += n;
            }
            objs.push(Obj { kind: sym(lay.name), fields });
            i = j;
        }

        let mut names = HashMap::new();
        for o in &objs {
            if o.kind == "Chp" && o.fields.contains_key("ch") && syms.get(o.int("nom") as usize).map(String::as_str) == Some("#nom") {
                let r = o.int("ref") as usize;
                if objs.get(r).is_some_and(|p| p.kind == "Piec") {
                    names.insert(syms.get(o.int("ch") as usize).cloned().unwrap_or_default().trim().to_string(), r);
                }
            }
        }
        // Axis order: the first SyEv lists the model's grading axes.
        let mut axes: Vec<String> = Vec::new();
        if let Some(sy) = objs.iter().find(|o| o.kind == "SyEv") {
            for &t in sy.ints("TEvol") {
                if let Some(o) = objs.get(t as usize) {
                    axes.push(syms.get(o.int("nt") as usize).cloned().unwrap_or_default());
                }
            }
        }
        if !objs.iter().any(|o| o.kind == "Mod" || o.kind == "Piec") {
            return Err("this is not a Modaris model file".into());
        }
        Ok(Model { syms, objs, names, axes })
    }

    pub(crate) fn sym(&self, k: i64) -> &str {
        self.syms.get(k as usize).map(String::as_str).unwrap_or("")
    }

    pub(crate) fn of_kind<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = (i64, &'a Obj)> {
        self.objs.iter().enumerate().filter(move |(_, o)| o.kind == kind).map(|(k, o)| (k as i64, o))
    }

    /// The name given to record `k` (`#nom`), if any.
    pub(crate) fn name_of(&self, k: i64) -> Option<String> {
        let o = self.objs.iter().find(|o| o.kind == "Chp" && o.int("ref") == k && self.sym(o.int("nom")) == "#nom")?;
        Some(self.sym(o.int("ch")).trim().to_string()).filter(|s| !s.is_empty())
    }

    pub(crate) fn obj(&self, k: i64) -> Option<&Obj> {
        if k <= 0 {
            return None;
        }
        self.objs.get(k as usize)
    }

    /// Name of a size axis.
    pub(crate) fn axis(&self, tevol: i64) -> &str {
        self.obj(tevol).map_or("", |o| Some(self.sym(o.int("nt"))).filter(|s| !s.is_empty()).unwrap_or(self.sym(o.int("n"))))
    }

    /// Value of a rule's `x` at the base size.
    pub(crate) fn at_base(&self, reg: &Obj) -> Option<f64> {
        let xs = reg.floats("x");
        let size = |tail: i64| -> f64 {
            let steps = self.obj(tail).map(|t| t.ints("TlS")).unwrap_or(&[]);
            steps.iter().filter_map(|&k| self.obj(k)).map(|s| (s.int("n") as f64 / s.int("d").max(1) as f64).abs()).sum()
        };
        let mut p: Vec<(f64, f64)> = reg.ints("Tail").iter().map(|&t| size(t)).zip(xs.iter().copied()).collect();
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        p.first().map(|p| p.1).or(xs.first().copied())
    }

    /// Names of the pieces in the model.
    pub fn piece_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.names.keys().cloned().collect();
        v.sort();
        v
    }

    /// Position on each grading axis for the given size labels (one per axis, in the model's
    /// order; missing or unknown labels mean the base size of that axis).
    fn axis_values(&self, labels: &[&str]) -> Result<HashMap<String, f64>, String> {
        let mut out = HashMap::new();
        for (k, axis) in self.axes.iter().enumerate() {
            let Some(label) = labels.get(k).map(|s| s.trim()).filter(|s| !s.is_empty()) else { continue };
            let ech = self.objs.iter().find(|o| {
                o.kind == "Ech" && self.sym(o.int("nm")).trim() == label && self.obj(o.int("TEvol")).is_some_and(|t| self.sym(t.int("nt")) == axis)
            });
            match ech {
                Some(e) => {
                    out.insert(axis.clone(), e.int("n") as f64 / e.int("d").max(1) as f64);
                }
                None => return Err(format!("size {label} is not in the model's {axis} table")),
            }
        }
        Ok(out)
    }

    /// Move of a graded point for the given axis positions.
    fn grade(&self, lieu: &Obj, at: &HashMap<String, f64>) -> (f64, f64) {
        let (mut dx, mut dy) = (0.0, 0.0);
        for &loi in lieu.ints("Loi") {
            let Some(reg) = self.obj(loi).and_then(|l| self.obj(l.int("Reg"))) else { continue };
            let (xs, ys) = (reg.floats("x"), reg.floats("y"));
            // Breakpoint coordinates on every axis.
            let mut pos: Vec<HashMap<String, f64>> = Vec::new();
            for &tail in reg.ints("Tail") {
                let mut p = HashMap::new();
                if let Some(t) = self.obj(tail) {
                    for &ts in t.ints("TlS") {
                        if let Some(s) = self.obj(ts) {
                            let axis = self.obj(s.int("TEvol")).map(|e| self.sym(e.int("nt")).to_string()).unwrap_or_default();
                            p.insert(axis, s.int("n") as f64 / s.int("d").max(1) as f64);
                        }
                    }
                }
                pos.push(p);
            }
            let n = pos.len().min(xs.len()).min(ys.len());
            if n == 0 {
                continue;
            }
            let varying = self.axes.iter().find(|a| {
                let v: Vec<f64> = pos[..n].iter().map(|p| p.get(*a).copied().unwrap_or(0.0)).collect();
                v.iter().any(|x| (x - v[0]).abs() > 1e-9)
            });
            match varying {
                // The same in every size: nothing moves.
                None => {}
                Some(axis) => {
                    let t = at.get(axis).copied().unwrap_or(0.0);
                    let mut pts: Vec<(f64, f64, f64)> = (0..n).map(|k| (pos[k].get(axis).copied().unwrap_or(0.0), xs[k], ys[k])).collect();
                    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                    // Some rules hold the position of the point instead of its move. Only the change from the
                    // base size counts.
                    let ((x, y), (x0, y0)) = (interp(&pts, t), interp(&pts, 0.0));
                    dx += x - x0;
                    dy += y - y0;
                }
            }
        }
        (dx, dy)
    }

    /// Outline of `piece` in mm (Diamino's frame, y up, as placed with orientation code 0) for the
    /// size labels given per grading axis, e.g. `["38", "10"]` for size 38, conformation 10.
    pub fn outline(&self, piece: &str, sizes: &[&str]) -> Result<Vec<Pt>, String> {
        let &p = self.names.get(piece.trim()).ok_or_else(|| format!("piece {piece} is not in the model"))?;
        let at = self.axis_values(sizes)?;
        let conts: Vec<usize> = (1..self.objs.len()).filter(|&k| self.objs[k].kind == "Cont" && self.objs[k].int("Piec") == p as i64).collect();
        let cont = conts.iter().copied().find(|&k| self.objs[k].int("ferme") == 1).or(conts.first().copied()).ok_or_else(|| format!("piece {piece} has no outline"))?;
        let mrgs: Vec<&Obj> = self.objs.iter().filter(|o| o.kind == "Mrg" && o.int("Cont") == cont as i64).collect();
        if mrgs.is_empty() {
            return Err(format!("piece {piece} has an empty outline"));
        }
        // Chain the segments end to start.
        let mut order = vec![0usize];
        while order.len() < mrgs.len() {
            let end = mrgs[*order.last().unwrap()].int("lf");
            match (0..mrgs.len()).find(|k| !order.contains(k) && mrgs[*k].int("ld") == end) {
                Some(k) => order.push(k),
                None => return Err(format!("piece {piece}: outline segments do not join")),
            }
        }
        let mut out: Vec<Pt> = Vec::new();
        for &k in &order {
            let m = mrgs[k];
            let sc = self.obj(m.int("d")).and_then(|c| self.obj(c.int("Sc"))).ok_or_else(|| format!("piece {piece}: segment without a curve"))?;
            let lieux = sc.ints("Lieu");
            let car = sc.ints("car");
            let (a, b) = (lieux.iter().position(|&l| l == m.int("ld")), lieux.iter().position(|&l| l == m.int("lf")));
            let (Some(a), Some(b)) = (a, b) else { return Err(format!("piece {piece}: segment ends are not on its curve")) };
            let idx: Vec<usize> = if a <= b { (a..=b).collect() } else { (b..=a).rev().collect() };
            let mut base = Vec::new();
            let mut graded = Vec::new();
            let mut marked = Vec::new();
            for (n, &ix) in idx.iter().enumerate() {
                let l = self.obj(lieux[ix]).ok_or_else(|| format!("piece {piece}: missing point"))?;
                let (Some(x), Some(y)) = (l.float("x"), l.float("y")) else {
                    return Err(format!("piece {piece}: uses a point type Modaros cannot read yet (point on a curve)"));
                };
                base.push(Pt::new(x, y));
                let mk = car.get(ix).copied().unwrap_or(1) == 1 || n == 0 || n + 1 == idx.len();
                marked.push(mk);
                graded.push(if n == 0 || n + 1 == idx.len() || !l.ints("Loi").is_empty() { Some(self.grade(l, &at)) } else { None });
            }
            // Points without a rule follow the graded ones on either side (similarity transform).
            let mut n = 0;
            while n < graded.len() {
                if graded[n].is_none() {
                    let s = n - 1;
                    let mut e = n;
                    while graded[e].is_none() {
                        e += 1;
                    }
                    let (ga, gb) = (graded[s].unwrap(), graded[e].unwrap());
                    let (pa, pb) = (base[s], base[e]);
                    let (qa, qb) = (Pt::new(pa.x + ga.0, pa.y + ga.1), Pt::new(pb.x + gb.0, pb.y + gb.1));
                    let (vx, vy) = (pb.x - pa.x, pb.y - pa.y);
                    let (wx, wy) = (qb.x - qa.x, qb.y - qa.y);
                    let l2 = vx * vx + vy * vy;
                    let (rr, ri) = if l2 > 1e-12 { ((wx * vx + wy * vy) / l2, (wy * vx - wx * vy) / l2) } else { (1.0, 0.0) };
                    for j in s + 1..e {
                        let (zx, zy) = (base[j].x - pa.x, base[j].y - pa.y);
                        let q = Pt::new(zx * rr - zy * ri + qa.x, zx * ri + zy * rr + qa.y);
                        graded[j] = Some((q.x - base[j].x, q.y - base[j].y));
                    }
                    n = e;
                }
                n += 1;
            }
            let pts: Vec<Pt> = base.iter().zip(&graded).map(|(p, g)| { let g = g.unwrap(); Pt::new(p.x + g.0, p.y + g.1) }).collect();
            // Sections between marked points, each a smooth curve through its points.
            let mut s = 0;
            for e in 1..pts.len() {
                if marked[e] {
                    out.extend(arcs(&pts[s..=e]));
                    s = e;
                }
            }
        }
        out.dedup_by(|a, b| a.dist(*b) < 1e-6);
        if out.len() > 1 && out[0].dist(*out.last().unwrap()) < 1e-6 {
            out.pop();
        }
        if out.len() < 3 {
            return Err(format!("piece {piece}: outline has fewer than 3 points"));
        }
        Ok(out)
    }
}

/// Linear interpolation through sorted breakpoints, extended along the end segments.
pub(crate) fn interp(p: &[(f64, f64, f64)], t: f64) -> (f64, f64) {
    if p.len() == 1 {
        return (p[0].1, p[0].2);
    }
    let k = if t <= p[0].0 { 0 } else if t >= p[p.len() - 1].0 { p.len() - 2 } else { (0..p.len() - 1).find(|&k| p[k].0 <= t && t <= p[k + 1].0).unwrap_or(0) };
    let (a, b) = (p[k], p[k + 1]);
    if (b.0 - a.0).abs() < 1e-12 {
        return (a.1, a.2);
    }
    let u = (t - a.0) / (b.0 - a.0);
    (a.1 + u * (b.1 - a.1), a.2 + u * (b.2 - a.2))
}

/// A curve through the points of one section as Modaris draws its "semi-circular" lines, without the
/// last point. The points are taken three at a time. The curve passes the middle one parallel to the
/// line between the outer two, with a circular arc on either side. Two points left over are joined by
/// a straight line. Checked against Modaris V8R1 on screen.
pub(crate) fn arcs(p: &[Pt]) -> Vec<Pt> {
    let mut out = Vec::new();
    let mut k = 0;
    while k + 2 < p.len() {
        let (a, m, z) = (p[k], p[k + 1], p[k + 2]);
        let dir = (z.y - a.y).atan2(z.x - a.x);
        let mut back = arc(m, a, dir + std::f64::consts::PI);
        back.push(a);
        back.reverse();
        back.pop();
        out.extend(back);
        out.extend(arc(m, z, dir));
        k += 2;
    }
    if k + 1 < p.len() {
        out.push(p[k]);
    }
    out
}

/// Circular arc from `a`, where it runs in direction `dir`, to `b`, without `b`.
fn arc(a: Pt, b: Pt, dir: f64) -> Vec<Pt> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let half = ((b.y - a.y).atan2(b.x - a.x) - dir + PI).rem_euclid(2.0 * PI) - PI;
    let chord = a.dist(b);
    if half.abs() < 1e-6 || half.sin().abs() < 1e-9 || chord < 1e-9 {
        return vec![a];
    }
    let r = chord / (2.0 * half.sin());
    let o = Pt::new(a.x + r * (dir + FRAC_PI_2).cos(), a.y + r * (dir + FRAC_PI_2).sin());
    // Steps short enough to stay within 0.01 mm of the arc.
    let step = 2.0 * (1.0 - (0.01 / r.abs()).min(1.0)).acos();
    let n = ((2.0 * half.abs() / step).ceil() as usize).clamp(1, 256);
    let at = |i: usize| dir - FRAC_PI_2 + 2.0 * half * i as f64 / n as f64;
    std::iter::once(a).chain((1..n).map(|i| Pt::new(o.x + r * at(i).cos(), o.y + r * at(i).sin()))).collect()
}

/// Debug listing of the records (used while working out the format).
pub fn dump(b: &[u8]) -> Result<String, String> {
    use std::fmt::Write;
    let m = Model::parse(b)?;
    let mut s = String::new();
    for (k, o) in m.objs.iter().enumerate().skip(1) {
        let mut f: Vec<String> = o
            .fields
            .iter()
            .map(|(n, v)| match v {
                Val::Sym(x) => format!("{n}='{}'", m.sym(*x as i64).trim()),
                Val::Int(x) => format!("{n}={x}"),
                Val::Float(x) => format!("{n}={x:.3}"),
                Val::Ints(x) => format!("{n}={x:?}"),
                Val::Floats(x) => format!("{n}={x:.2?}"),
            })
            .collect();
        f.sort();
        let _ = writeln!(s, "{k} {} {}", o.kind, f.join(" ").replace(["\r", "\n"].map(|x| x.chars().next().unwrap()), ","));
    }
    Ok(s)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Newer files put scalar fields before array fields; lengths stay in field order.
    #[test]
    fn array_lengths_sit_in_field_order() {
        let mut b: Vec<u8> = Vec::new();
        for s in ["Chp", "ch", "nom", "ref", "#nom", "Piec", "P", "Mix", "a", "v", "z"] {
            b.extend((-(s.len() as i16)).to_le_bytes());
            b.extend(s.as_bytes());
        }
        let lay = |b: &mut Vec<u8>, n: u16, f: &[(u16, u8, u8)]| {
            b.extend([0, 0]);
            b.extend((2 + 4 * f.len() as u16).to_le_bytes());
            b.extend(n.to_le_bytes());
            for x in f {
                b.extend(x.0.to_le_bytes());
                b.extend([x.1, x.2]);
            }
        };
        lay(&mut b, 6, &[(9, 4, 4)]); // Piec
        lay(&mut b, 1, &[(2, 2, 2), (3, 2, 2), (4, 3, 4)]); // Chp
        lay(&mut b, 8, &[(9, 3, 4), (10, 0xFD, 4), (11, 4, 4)]); // Mix: scalar, array, scalar
        b.extend([1, 0, 0, 0, 0, 0]);
        b.extend([2, 0, 7, 0, 5, 0, 1, 0, 0, 0]);
        b.extend([3, 0]);
        for v in [77i32, 8, 99, 1, 2] {
            b.extend(v.to_le_bytes());
        }
        let m = Model::parse(&b).unwrap();
        let o = m.objs.last().unwrap();
        assert_eq!((o.int("a"), o.int("z"), o.ints("v").to_vec()), (77, 99, vec![1, 2]));
    }

    /// Builds a tiny model file in the same format: one square piece "SQ" whose right edge is
    /// graded +10 mm per size step on the "Gradation" axis (sizes 1, 2, 3; base 2).
    pub(crate) fn sample() -> Vec<u8> {
        let mut b: Vec<u8> = Vec::new();
        let mut syms: Vec<String> = vec![String::new()];
        let mut sym = |b: &mut Vec<u8>, s: &str| -> u16 {
            if let Some(k) = syms.iter().position(|x| x == s) {
                return k as u16;
            }
            b.extend_from_slice(&(-(s.len() as i16)).to_le_bytes());
            b.extend_from_slice(s.as_bytes());
            syms.push(s.to_string());
            (syms.len() - 1) as u16
        };
        let mut layouts: Vec<String> = vec![String::new()];
        let mut layout = |b: &mut Vec<u8>, syms_: &mut dyn FnMut(&mut Vec<u8>, &str) -> u16, name: &str, fields: &[(&str, u8, u8)]| -> u16 {
            let n = syms_(b, name);
            let fs: Vec<u16> = fields.iter().map(|f| syms_(b, f.0)).collect();
            b.extend_from_slice(&0u16.to_le_bytes());
            b.extend_from_slice(&((2 + 4 * fields.len()) as u16).to_le_bytes());
            b.extend_from_slice(&n.to_le_bytes());
            for (k, f) in fields.iter().enumerate() {
                b.extend_from_slice(&fs[k].to_le_bytes());
                b.push(f.1);
                b.push(f.2);
            }
            layouts.push(name.to_string());
            (layouts.len() - 1) as u16
        };
        let mut nobj = 0i32;
        let mut rec = |b: &mut Vec<u8>, tag: u16, arrays: &[Vec<u8>], scalars: &[u8]| -> i32 {
            b.extend_from_slice(&tag.to_le_bytes());
            for a in arrays {
                b.extend_from_slice(&(a.len() as u32).to_le_bytes());
            }
            b.extend_from_slice(scalars);
            for a in arrays {
                b.extend_from_slice(a);
            }
            nobj += 1;
            nobj
        };
        let i32s = |v: &[i32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let f32s = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();

        let t_tevol = layout(&mut b, &mut sym, "TEvol", &[("nt", 2, 2)]);
        let grad = sym(&mut b, "Gradation");
        let ev = rec(&mut b, t_tevol, &[], &grad.to_le_bytes());
        let t_ech = layout(&mut b, &mut sym, "Ech", &[("d", 4, 4), ("n", 4, 4), ("TEvol", 3, 4), ("nm", 2, 2)]);
        for (k, name) in ["1", "2", "3"].iter().enumerate() {
            let nm = sym(&mut b, name);
            let mut s = i32s(&[1, k as i32 - 1, ev]);
            s.extend_from_slice(&nm.to_le_bytes());
            rec(&mut b, t_ech, &[], &s);
        }
        let t_syev = layout(&mut b, &mut sym, "SyEv", &[("TEvol", 0xFD, 4)]);
        rec(&mut b, t_syev, &[i32s(&[ev])], &[]);
        let t_tls = layout(&mut b, &mut sym, "TlS", &[("TEvol", 3, 4), ("d", 4, 4), ("n", 4, 4)]);
        let lo = rec(&mut b, t_tls, &[], &i32s(&[ev, 1, -1]));
        let hi = rec(&mut b, t_tls, &[], &i32s(&[ev, 1, 1]));
        let t_tail = layout(&mut b, &mut sym, "Tail", &[("TlS", 0xFD, 4)]);
        let tl = rec(&mut b, t_tail, &[i32s(&[lo])], &[]);
        let th = rec(&mut b, t_tail, &[i32s(&[hi])], &[]);
        let t_reg = layout(&mut b, &mut sym, "Reg", &[("y", 0xFF, 4), ("x", 0xFF, 4), ("Tail", 0xFD, 4)]);
        let reg = rec(&mut b, t_reg, &[f32s(&[0.0, 0.0]), f32s(&[-10.0, 10.0]), i32s(&[tl, th])], &[]);
        let t_loi = layout(&mut b, &mut sym, "Loi", &[("Reg", 3, 4)]);
        let loi = rec(&mut b, t_loi, &[], &i32s(&[reg]));
        let t_piec = layout(&mut b, &mut sym, "Piec", &[("a", 1, 4)]);
        let piec = rec(&mut b, t_piec, &[], &0f32.to_le_bytes());
        let t_cont = layout(&mut b, &mut sym, "Cont", &[("Piec", 3, 4), ("ferme", 4, 1)]);
        let mut s = i32s(&[piec]);
        s.push(1);
        let cont = rec(&mut b, t_cont, &[], &s);
        let t_lieu = layout(&mut b, &mut sym, "Lieu", &[("Loi", 0xFD, 4), ("y", 1, 4), ("x", 1, 4)]);
        let corners = [(0.0f32, 0.0f32, false), (100.0, 0.0, true), (100.0, 50.0, true), (0.0, 50.0, false)];
        let ls: Vec<i32> = corners
            .iter()
            .map(|&(x, y, g)| {
                let mut s = y.to_le_bytes().to_vec();
                s.extend_from_slice(&x.to_le_bytes());
                let rules: Vec<i32> = if g { vec![loi] } else { Vec::new() };
                rec(&mut b, t_lieu, &[i32s(&rules)], &s)
            })
            .collect();
        let t_sc = layout(&mut b, &mut sym, "Sc", &[("Lieu", 0xFD, 4), ("car", 0xFC, 1)]);
        let t_crb = layout(&mut b, &mut sym, "Crb", &[("Sc", 3, 4)]);
        let t_mrg = layout(&mut b, &mut sym, "Mrg", &[("ld", 3, 4), ("d", 3, 4), ("lf", 3, 4), ("Cont", 3, 4)]);
        for k in 0..4 {
            let (a, z) = (ls[k], ls[(k + 1) % 4]);
            let sc = rec(&mut b, t_sc, &[i32s(&[a, z]), vec![1, 1]], &[]);
            let crb = rec(&mut b, t_crb, &[], &i32s(&[sc]));
            rec(&mut b, t_mrg, &[], &i32s(&[a, crb, z, cont]));
        }
        let t_chp = layout(&mut b, &mut sym, "Chp", &[("ref", 3, 4), ("ch", 2, 2), ("nom", 2, 2)]);
        let (ch, nom) = (sym(&mut b, "SQ "), sym(&mut b, "#nom"));
        let mut s = i32s(&[piec]);
        s.extend_from_slice(&ch.to_le_bytes());
        s.extend_from_slice(&nom.to_le_bytes());
        rec(&mut b, t_chp, &[], &s);
        b
    }

    #[test]
    fn reads_and_grades_a_piece() {
        let m = Model::parse(&sample()).unwrap();
        assert_eq!(m.piece_names(), vec!["SQ".to_string()]);
        let width = |size: &str| {
            let o = m.outline("SQ", &[size]).unwrap();
            let xs: Vec<f64> = o.iter().map(|p| p.x).collect();
            xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min)
        };
        assert!((width("2") - 100.0).abs() < 1e-4, "base size");
        assert!((width("1") - 90.0).abs() < 1e-4, "one size down");
        assert!((width("3") - 110.0).abs() < 1e-4, "one size up");
        assert!(m.outline("SQ", &["9"]).is_err());
        assert!(m.outline("NOPE", &["2"]).is_err());
    }

    /// Some rules hold where the point is in each size (90, 110), not how far it moves (-10, 10).
    #[test]
    fn a_rule_that_holds_positions_gives_the_same_sizes() {
        let two = |a: f32, z: f32| [a.to_le_bytes(), z.to_le_bytes()].concat();
        let mut b = sample();
        let at = b.windows(8).position(|w| w == two(-10.0, 10.0)).unwrap();
        b[at..at + 8].copy_from_slice(&two(90.0, 110.0));
        let (m, n) = (Model::parse(&sample()).unwrap(), Model::parse(&b).unwrap());
        for size in ["1", "2", "3"] {
            assert_eq!(m.outline("SQ", &[size]), n.outline("SQ", &[size]), "size {size}");
        }
    }

    #[test]
    fn a_curve_is_two_arcs_that_pass_the_middle_point_in_one_direction() {
        // On one circle when the middle point is halfway: centre (50, 0), radius 50.
        let c = arcs(&[Pt::new(0.0, 0.0), Pt::new(50.0, 50.0), Pt::new(100.0, 0.0)]);
        assert!(c[0] == Pt::new(0.0, 0.0) && c.len() > 20 && c.iter().all(|q| (q.dist(Pt::new(50.0, 0.0)) - 50.0).abs() < 1e-6));
        // Measured in Modaris: 10 mm into this curve it is 19.6 mm high.
        let c = arcs(&[Pt::new(0.0, 0.0), Pt::new(30.0, 35.0), Pt::new(110.0, 50.0), Pt::new(150.0, 10.0)]);
        let at = |x: f64| c.windows(2).find(|w| w[0].x <= x && w[1].x > x).map(|w| w[0].y + (w[1].y - w[0].y) * (x - w[0].x) / (w[1].x - w[0].x));
        assert!((at(10.0).unwrap() - 19.6).abs() < 0.3, "{:?}", at(10.0));
        // The fourth point is left over, so the curve ends with a straight line.
        assert_eq!(c.last(), Some(&Pt::new(110.0, 50.0)));
    }

    #[test]
    fn says_what_to_do_with_a_protected_file() {
        let mut b = vec![0xF7, 0xFF];
        b.extend(b"INCALEFID");
        b.extend((-44i16).to_le_bytes());
        b.extend(b"TXT_INCOMPATIBLE_FILE_VERSION_USE_A_HIGHER_M");
        assert_eq!(Model::parse(&b).err().unwrap(), PROTECTED);
    }
}
