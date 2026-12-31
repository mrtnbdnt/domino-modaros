//! The cut line of a piece: its outline with the seam allowance added.

use crate::geom::Pt;
use crate::mdl_geom::{Curve, Outline};
use crate::model::{Id, Pattern};
use crate::store::Store;

/// How the allowance is cut at a corner of the piece.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Corner {
    /// Both cut lines run on until they meet.
    #[default]
    Meet,
    /// One sewing line runs on to the cut line of the other side, and from there the cut goes straight out.
    /// `true`: the line of the side that ends at the corner; `false`: of the side that starts there.
    Square(bool),
    /// The allowance of one side fits on the piece when it is folded back along its sewing line. `true` and `false`
    /// as for `Square`.
    Mirror(bool),
    /// Cut off across the corner. Not measured yet, so it is drawn like `Meet`.
    Across(Option<bool>),
    /// Both allowances end square to the outline: this far before the corner, and this far after it.
    Step(f64, f64),
}

impl Corner {
    /// Reads the name of the corner in a model. The sides are named as for an outline that runs clockwise.
    pub fn read(name: &str) -> Corner {
        let anticlockwise = !name.contains("ATRIGO");
        match name.trim() {
            n if n.starts_with("COIN_PERP") => Corner::Square(anticlockwise),
            n if n.starts_with("COIN_SYM") => Corner::Mirror(anticlockwise),
            "COIN_BIS" => Corner::Across(None),
            n if n.starts_with("COIN_BIS") => Corner::Across(Some(anticlockwise)),
            n if n.starts_with("COIN_DECROCHE") => {
                let mut by = n.split('_').skip(2).map(|v| v.parse().unwrap_or(0.0));
                Corner::Step(by.next().unwrap_or(0.0), by.next().unwrap_or(0.0))
            }
            _ => Corner::Meet,
        }
    }
}

/// Twice the area; positive when the points run anticlockwise.
fn turn(p: impl Iterator<Item = Pt> + Clone) -> f64 {
    p.clone().zip(p.cycle().skip(1)).map(|(a, b)| a.x * b.y - a.y * b.x).sum()
}

/// Shorter pieces of an outline than this, in mm, have no direction of their own.
const SPECK: f64 = 0.3;

/// A corner of the cut line is at most this many times as far out as the allowance is wide.
const FARTHEST: f64 = 10.0;

/// How a corner joins the cut lines: where the one before ends, points in between, where the next starts.
type Join = (Pt, Vec<Pt>, Pt);

fn nearest(l: Vec<Pt>, to: Pt) -> Option<Pt> {
    l.into_iter().min_by(|p, q| p.dist(to).total_cmp(&q.dist(to)))
}

/// Where the straight line from `c` in direction `d` first meets a line.
fn ahead(c: Pt, d: Pt, line: &Curve) -> Option<Pt> {
    let ray = Curve { path: vec![c, c + d], ..Default::default() };
    nearest(ray.crossings(line).into_iter().filter(|q| (q.x - c.x) * d.x + (q.y - c.y) * d.y > 1e-6).collect(), c)
}

fn unit(a: Pt, b: Pt) -> Pt {
    let d = a.dist(b).max(1e-12);
    Pt::new((b.x - a.x) / d, (b.y - a.y) / d)
}

/// `before` ends and `after` starts at the corner `c`; both are cut lines. `ends` and `starts` are the directions of
/// the sewing lines there, `out` the side the allowance is on (1 = left), `wide` its widths.
fn join(kind: Corner, c: Pt, before: &Curve, after: &Curve, [ends, starts]: [Pt; 2], out: f64, wide: (f64, f64)) -> Option<Join> {
    let (a, b) = (*before.path.last()?, *after.path.first()?);
    if let Corner::Step(x, y) = kind {
        return Some((before.at_dir(before.len() - x).0, vec![], after.at_dir(y).0));
    }
    // The outline runs on without a corner.
    if a.dist(b) < 0.1 {
        return Some((a, vec![], b));
    }
    let outwards = |q: Pt, d: Pt, w: f64| Pt::new(q.x - d.y * out * w, q.y + d.x * out * w);
    let back = Pt::new(-starts.x, -starts.y);
    let flip = |l: &Curve, d: Pt| {
        let one = |p: &Pt| {
            let (v, t) = (*p - c, (p.x - c.x) * d.x + (p.y - c.y) * d.y);
            Pt::new(c.x + 2.0 * t * d.x - v.x, c.y + 2.0 * t * d.y - v.y)
        };
        Curve { path: l.path.iter().map(one).collect(), ..Default::default() }
    };
    let special = match kind {
        Corner::Square(true) => ahead(c, ends, after).map(|e| (outwards(e, ends, wide.0), vec![], e)),
        Corner::Square(false) => ahead(c, back, before).map(|e| (e, vec![], outwards(e, starts, wide.1))),
        Corner::Mirror(true) => ahead(c, ends, after).and_then(|e| {
            let l = flip(after, ends);
            let q = nearest(l.crossings(before), e)?;
            let mut v = l.between(e, q);
            v.reverse();
            Some((q, v, e))
        }),
        Corner::Mirror(false) => ahead(c, back, before).and_then(|e| {
            let mut l = flip(before, starts);
            l.path.reverse();
            let q = nearest(l.crossings(after), e)?;
            Some((e, l.between(e, q), q))
        }),
        _ => None,
    };
    // Where the sides run on almost straight with different widths, the lines meet far away or not at all; then the
    // cut steps across. That is our own choice, no model with it was exported from Modaris yet.
    let far = FARTHEST * wide.0.abs().max(wide.1.abs());
    special.or_else(|| nearest(before.crossings(after), c).filter(|q| q.dist(c) <= far).map(|q| (q, vec![], q))).or(Some((a, vec![], b)))
}

impl Outline {
    pub fn has_seam(&self) -> bool {
        self.seams.iter().any(|w| w.0.abs() > 1e-9 || w.1.abs() > 1e-9)
    }

    /// The cut line of the flat cloth: with the seam allowance, and with the pleats open.
    pub fn cloth(&self) -> Vec<Vec<Pt>> {
        let cut = self.cut();
        if self.pleats.is_empty() {
            return cut;
        }
        let mut one = cut.concat();
        one.dedup_by(|a, b| a.dist(*b) < 1e-6);
        vec![open_pleats(&one, &self.pleats)]
    }

    /// The cut line with the pleats closed, one part for each side that has any length.
    pub fn cut(&self) -> Vec<Vec<Pt>> {
        let mut sides: Vec<(Vec<Pt>, (f64, f64), Corner)> = Vec::new();
        for ((s, w), c) in self.sides.iter().zip(&self.seams).zip(&self.corners) {
            // Specks point anywhere, and the cut line would follow them.
            let mut p: Vec<Pt> = vec![s[0]];
            p.extend(s[1..].iter().filter(|q| q.dist(s[0]) > SPECK && q.dist(s[s.len() - 1]) > SPECK));
            p.push(s[s.len() - 1]);
            if s[0].dist(s[s.len() - 1]) > SPECK || p.len() > 3 {
                sides.push((p, *w, *c));
            }
        }
        let all: Vec<Pt> = sides.iter().flat_map(|s| &s.0[..s.0.len() - 1]).copied().collect();
        let anticlockwise = turn(all.iter().copied()) > 0.0;
        // `parallel` counts to the left as positive.
        let out = if anticlockwise { -1.0 } else { 1.0 };
        let n = sides.len();
        let lines: Vec<Curve> = sides.iter().map(|(s, w, _)| Curve { path: s.clone(), ..Default::default() }.parallel(out * w.0, out * w.1)).collect();
        let joins: Vec<Join> = (0..n)
            .map(|i| {
                let k = (i + n - 1) % n;
                let (prev, this) = (&sides[k].0, &sides[i].0);
                let (ends, starts) = (unit(prev[prev.len() - 2], prev[prev.len() - 1]), unit(this[0], this[1]));
                let kind = match sides[i].2 {
                    Corner::Square(b) => Corner::Square(b != anticlockwise),
                    Corner::Mirror(b) => Corner::Mirror(b != anticlockwise),
                    c => c,
                };
                let c = this[0];
                join(kind, c, &lines[k], &lines[i], [ends, starts], out, (sides[k].1 .1, sides[i].1 .0)).unwrap_or((c, vec![], c))
            })
            .collect();
        (0..n)
            .map(|i| {
                let (start, end) = (&joins[i], &joins[(i + 1) % n]);
                let mut v = lines[i].between(start.2, end.0);
                v.extend(&end.1);
                v.push(end.2);
                v.dedup_by(|a, b| a.dist(*b) < 1e-6);
                v
            })
            .collect()
    }
}

/// A pleat, as it lies on the closed piece: the cloth goes past `edge` to `fold`, back under to `edge`, and on from
/// there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pleat {
    pub edge: [Pt; 2],
    pub fold: [Pt; 2],
}

/// Distance from a line; positive on its left.
fn beside(l: [Pt; 2], q: Pt) -> f64 {
    let d = unit(l[0], l[1]);
    d.x * (q.y - l[0].y) - d.y * (q.x - l[0].x)
}

/// The point mirrored over a line.
fn mirror(l: [Pt; 2], q: Pt) -> Pt {
    let (d, h) = (unit(l[0], l[1]), beside(l, q));
    Pt::new(q.x + 2.0 * h * d.y, q.y - 2.0 * h * d.x)
}

/// A closed line with a point wherever it crosses `l`.
fn split_at(poly: &[Pt], l: [Pt; 2]) -> Vec<Pt> {
    let mut out = Vec::new();
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        out.push(a);
        let (x, y) = (beside(l, a), beside(l, b));
        if x * y < 0.0 && x.abs() > 1e-9 && y.abs() > 1e-9 {
            let t = x / (x - y);
            out.push(Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
    }
    out
}

/// The outline of the flat cloth of a piece that is cut with its pleats closed. The part before a pleat stays where
/// it is. Along the pleat the outline runs over all three layers, so it zigzags where the edge is not straight.
pub fn open_pleats(poly: &[Pt], pleats: &[Pleat]) -> Vec<Pt> {
    let mut poly = poly.to_vec();
    let mut left = pleats.to_vec();
    while !left.is_empty() {
        let Pleat { edge, mut fold } = left.remove(0);
        // The strip between the two lines is on the left of `edge` when `way` is 1.
        let way = beside(edge, fold[0]) + beside(edge, fold[1]);
        if way.abs() < 1e-6 || poly.len() < 3 {
            continue;
        }
        let way = way.signum();
        if (edge[1].x - edge[0].x) * (fold[1].x - fold[0].x) + (edge[1].y - edge[0].y) * (fold[1].y - fold[0].y) < 0.0 {
            fold.reverse();
        }
        let past = |l: [Pt; 2], q: Pt| beside(l, q) * way;
        let on = |q: Pt| mirror(fold, mirror(edge, q));
        #[derive(Clone, Copy, PartialEq)]
        enum Part { Before, Strip, After }
        let whole = split_at(&split_at(&poly, edge), fold);
        let n = whole.len();
        let part = |i: usize| {
            let (a, b) = (whole[i % n], whole[(i + 1) % n]);
            let m = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            if past(edge, m) < 0.0 { Part::Before } else if past(fold, m) < 0.0 { Part::Strip } else { Part::After }
        };
        let Some(start) = (0..n).find(|&i| part(i) != part(i + n - 1)) else { continue };
        let mut out: Vec<Pt> = Vec::new();
        let mut i = start;
        while i < start + n {
            let kind = part(i);
            let mut j = i;
            while j < start + n && part(j) == kind {
                j += 1;
            }
            let run: Vec<Pt> = (i..=j).map(|k| whole[k % n]).collect();
            let (from, to) = (part(i + n - 1), part(j));
            let back = || run.iter().rev().map(|&q| mirror(fold, q));
            match kind {
                Part::Before => out.extend(&run),
                Part::After => out.extend(run.iter().map(|&q| on(q))),
                Part::Strip if from == Part::Before && to == Part::After => {
                    out.extend(&run);
                    out.extend(back());
                    out.extend(run.iter().map(|&q| on(q)));
                }
                Part::Strip if from == Part::After && to == Part::Before => {
                    out.extend(run.iter().map(|&q| on(q)));
                    out.extend(back());
                    out.extend(&run);
                }
                // The outline turns back before it has crossed the pleat.
                Part::Strip if from == Part::After => out.extend(run.iter().map(|&q| on(q))),
                Part::Strip => out.extend(&run),
            }
            i = j;
        }
        out.dedup_by(|a, b| a.dist(*b) < 1e-6);
        poly = out;
        for q in &mut left {
            let m = Pt::new((q.edge[0].x + q.edge[1].x) / 2.0, (q.edge[0].y + q.edge[1].y) / 2.0);
            if past(edge, m) > 0.0 {
                *q = Pleat { edge: q.edge.map(on), fold: q.fold.map(on) };
            }
        }
    }
    poly
}

/// Wider than this, in mm, is a typing mistake.
const WIDEST: f64 = 500.0;

fn widths(s: &Store, holder: i64) -> Option<(f64, f64)> {
    let w = s.int(holder, "VCout");
    (w > 0).then(|| (s.float(w, "d").unwrap_or(0.0), s.float(w, "f").unwrap_or(0.0)))
}

/// A line and its mirrored or moved copies, the original first. Modaris keeps one width for all of them.
fn family(s: &Store, line: i64) -> Vec<i64> {
    let original = |k: i64| Some(s.int(k, "CrTr")).filter(|&t| t > 0).map(|t| s.int(t, "Crb")).filter(|&o| o > 0);
    let mut first = line;
    // Records only point back, so this ends.
    while let Some(o) = original(first).filter(|&o| o < first) {
        first = o;
    }
    let mut all = vec![first];
    for k in s.of_kind("Crb") {
        if original(k).is_some_and(|o| all.contains(&o)) && !all.contains(&k) {
            all.push(k);
        }
    }
    all
}

/// Gives a line and its copies their own widths. Widths that other lines share stay as they are for those.
fn set_widths(s: &mut Store, line: i64, wide: (f64, f64)) -> Result<(), String> {
    let all = family(s, line);
    if all.iter().any(|&k| !s.has(k, "VCout")) {
        return Err("This kind of line cannot have a seam allowance".into());
    }
    let line = all[0];
    let mut w = s.int(line, "VCout");
    let alone = w > 0 && s.users(w).iter().all(|u| all.contains(&u.0)) && all.iter().all(|&k| s.int(k, "VCout") == w);
    if !alone {
        let like = s.of_kind("VCout").into_iter().filter(|&k| k < line).next_back().ok_or("This model has no seam allowance that a new one can be made like. Set one in Modaris first")?;
        // The new record goes in front of the original line, so all of these move up by one.
        w = s.add_like(like, line)?;
        for k in all {
            s.set_int(k + 1, "VCout", w)?;
        }
    }
    s.set_float(w, "d", wide.0)?;
    s.set_float(w, "f", wide.1)
}

impl Pattern {
    /// The record of the line at a place on a sheet.
    fn seam_line(&self, sheet: Id, at: Pt, reach: f64) -> Result<i64, String> {
        if self.sheet(sheet).is_none_or(|s| s.from.is_none()) {
            return Err("This sheet does not belong to the model, so it cannot have seam allowances".into());
        }
        let o = self.line_near(sheet, at, reach).ok_or("No line here. Click on a line")?;
        o.rec.ok_or_else(|| "Click the line on the sheet this outline comes from".into())
    }

    /// Width of the seam allowance at the start and end of the line at a place.
    pub fn seam_at(&self, sheet: Id, at: Pt, reach: f64) -> Result<(f64, f64), String> {
        let k = self.seam_line(sheet, at, reach)?;
        let s = Store::parse(&self.source.as_ref().ok_or("This sheet has no model behind it")?.bytes)?;
        Ok(widths(&s, k).unwrap_or((0.0, 0.0)))
    }

    pub fn set_seam(&mut self, sheet: Id, at: Pt, reach: f64, wide: (f64, f64)) -> Result<(), String> {
        if [wide.0, wide.1].iter().any(|w| !w.is_finite() || w.abs() > WIDEST) {
            return Err(format!("A seam allowance can be at most {WIDEST:.0} mm wide"));
        }
        let k = self.seam_line(sheet, at, reach)?;
        self.edit_model(|s| set_widths(s, k, wide))
    }
}
