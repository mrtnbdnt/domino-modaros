//! The assistant: looks a pattern over and says what may be wrong, and compares two sides that will be
//! sewn together. It only measures; it never changes the pattern.

use crate::geom::Pt;
use crate::grade;
use crate::import;
use crate::mdl_geom::smooth;
use crate::model::*;
use std::collections::HashMap;
use std::sync::{mpsc, Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Probably a mistake.
    Problem,
    /// Worth a look.
    Look,
    /// How to go on.
    Tip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub kind: Kind,
    pub text: String,
    /// The sheets it is about, and the place on them.
    pub at: Vec<(Id, Option<Pt>)>,
}

/// A line that was clicked to be compared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub sheet: Id,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// A side of the piece, counted from its first.
    Side(usize),
    /// A whole line.
    Line(Id),
}

fn length(p: &[Pt]) -> f64 {
    p.windows(2).map(|w| w[0].dist(w[1])).sum()
}

fn path(pts: &[LinePt], closed: bool) -> Vec<Pt> {
    let mut q = pts.to_vec();
    if closed {
        q.extend(pts.first().copied());
    }
    smooth(&q).0
}

fn off(p: Pt, l: &[Pt]) -> f64 {
    let near = |w: &[Pt]| {
        let (v, u) = (w[1] - w[0], p - w[0]);
        let t = ((u.x * v.x + u.y * v.y) / (v.x * v.x + v.y * v.y).max(1e-12)).clamp(0.0, 1.0);
        p.dist(Pt::new(w[0].x + v.x * t, w[0].y + v.y * t))
    };
    l.windows(2).map(near).fold(f64::INFINITY, f64::min)
}

/// The points along a side or a line.
pub fn shape_of(s: &Sheet, what: What) -> Option<Vec<Pt>> {
    match what {
        What::Side(n) => s.piece.as_ref()?.sides.get(n).cloned(),
        What::Line(id) => s.objects.iter().find(|o| o.id == id).and_then(|o| match &o.shape {
            Shape::Line { pts, closed } if pts.len() > 1 => Some(path(pts, *closed)),
            _ => None,
        }),
    }
}

/// The side of the piece or else the line nearest to `at`, within `reach` mm.
pub fn side_near(s: &Sheet, at: Pt, reach: f64) -> Option<Side> {
    let sides = (0..s.piece.as_ref().map_or(0, |p| p.sides.len())).map(What::Side);
    let lines = s.objects.iter().map(|o| What::Line(o.id));
    let best = |all: &mut dyn Iterator<Item = What>| {
        all.filter_map(|w| Some((off(at, &shape_of(s, w)?), w))).filter(|b| b.0 <= reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    };
    best(&mut { sides }).or_else(|| best(&mut { lines })).map(|what| Side { sheet: s.id, what })
}

/// The sheets of a model in every size of its first axis, by their record.
pub struct Sizes {
    of: Arc<Vec<u8>>,
    pub sizes: Vec<(grade::Size, HashMap<i64, Sheet>)>,
}

impl Sizes {
    pub fn read(of: Arc<Vec<u8>>) -> Sizes {
        let axis = grade::axes(&of, None).into_iter().next();
        let all = axis.map_or_else(Vec::new, |a| a.sizes.iter().map(|z| (z.clone(), a.step(z))).collect());
        // Six at a time: enough to be quick, and the rest of the computer stays usable.
        let mut sizes = Vec::new();
        for part in all.chunks(6) {
            let work: Vec<_> = part.iter().map(|(z, step)| (z.clone(), of.clone(), step.clone())).map(|(z, b, s)| std::thread::spawn(move || (z, import::read_size(b, s)))).collect();
            for w in work {
                if let Ok((z, Ok(p))) = w.join() {
                    sizes.push((z, p.sheets.into_iter().filter_map(|s| Some((s.from?, s))).collect()));
                }
            }
        }
        Sizes { of, sizes }
    }
}

/// How long two sides are in one size.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub size: String,
    pub a: f64,
    pub b: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub sides: [Side; 2],
    pub rows: Vec<Row>,
}

/// Sides that differ by less than this, in mm, can be sewn together as they are.
pub const FITS: f64 = 1.0;

impl Fit {
    /// The size in which the two differ most.
    pub fn worst(&self) -> Option<&Row> {
        self.rows.iter().max_by(|p, q| (p.a - p.b).abs().total_cmp(&(q.a - q.b).abs()))
    }
}

/// Measures two sides, in every size when the sizes are known.
pub fn compare(p: &Pattern, sides: [Side; 2], sizes: Option<&Sizes>) -> Option<Fit> {
    // The same line in another size: sides keep their place, lines keep their record.
    let in_size = |side: Side, m: &HashMap<i64, Sheet>| {
        let s = p.sheet(side.sheet)?;
        let there = m.get(&s.from?)?;
        let what = match side.what {
            What::Side(n) => What::Side(n),
            What::Line(id) => {
                let rec = s.objects.iter().find(|o| o.id == id)?.rec?;
                What::Line(there.objects.iter().find(|o| o.rec == Some(rec))?.id)
            }
        };
        shape_of(there, what).map(|l| length(&l))
    };
    let known = sizes.filter(|z| p.source.as_ref().is_some_and(|s| Arc::ptr_eq(&s.bytes, &z.of)));
    let mut rows: Vec<Row> = known.iter().flat_map(|z| &z.sizes).filter_map(|(z, m)| Some(Row { size: z.name.clone(), a: in_size(sides[0], m)?, b: in_size(sides[1], m)? })).collect();
    if rows.is_empty() {
        let now = |s: Side| p.sheet(s.sheet).and_then(|q| shape_of(q, s.what)).map(|l| length(&l));
        rows.push(Row { size: "this size".into(), a: now(sides[0])?, b: now(sides[1])? });
    }
    Some(Fit { sides, rows })
}

/// Everything that can be seen in the size on view.
pub fn look(p: &Pattern) -> Vec<Advice> {
    let mut out = Vec::new();
    let mut say = |kind, text: String, at| out.push(Advice { kind, text, at });
    if p.sheets.is_empty() {
        say(Kind::Tip, "Nothing here yet. File > Open Model opens an .MDL, DXF or .mdro. Sheet > New Sheet (N) starts an empty sheet to draw on".into(), vec![]);
        return out;
    }
    for n in p.source.iter().flat_map(|s| &s.not_understood) {
        if let Some(l) = n.strip_prefix("Outlines to check: ") {
            for o in l.split("; ") {
                let name = o.split(" (").next().unwrap_or(o).split(':').next().unwrap_or(o);
                say(Kind::Problem, format!("The outline does not close properly: {o}"), p.sheets.iter().filter(|s| s.name == name).map(|s| (s.id, None)).take(1).collect());
            }
        }
    }
    let has_seams = p.sheets.iter().any(|s| s.piece.as_ref().is_some_and(|q| !q.cut.is_empty()));
    let (mut no_grain, mut no_seam, mut pleated) = (Vec::new(), Vec::new(), Vec::new());
    for s in &p.sheets {
        let grain = s.objects.iter().any(|o| matches!(o.shape, Shape::Grain { .. }));
        let name = &s.name;
        if let Some(piece) = &s.piece {
            if !grain {
                no_grain.push(s);
            }
            if piece.pleats {
                pleated.push(s);
            }
            if has_seams && piece.cut.is_empty() {
                no_seam.push(s);
            }
            for (at, far) in if piece.pleats { Vec::new() } else { spikes(piece) } {
                say(Kind::Look, format!("The cut line of {name} has a long tip here: {far:.0} mm from the corner"), vec![(s.id, Some(at))]);
            }
        }
        if s.from.is_some() {
            continue;
        }
        // Lines on sheets without a model are not joined by anything but where they lie.
        for o in &s.objects {
            let Shape::Line { pts, closed: false } = &o.shape else { continue };
            let (Some(a), Some(b)) = (pts.first(), pts.last()) else { continue };
            let gap = a.at.dist(b.at);
            if pts.len() > 2 && gap > 0.01 && gap < NEARLY {
                say(Kind::Problem, format!("A line on {name} almost closes: its ends are {gap:.1} mm apart"), vec![(s.id, Some(a.at))]);
            }
        }
        for (at, gap) in loose_ends(s) {
            say(Kind::Problem, format!("Two lines on {name} almost meet: there is {gap:.1} mm between them"), vec![(s.id, Some(at))]);
        }
    }
    for (l, one, more) in [
        (no_grain, "has no grain line, so a marker cannot tell how to lay it on the fabric", "have no grain line, so a marker cannot tell how to lay them on the fabric"),
        (no_seam, "has no seam allowance, but other pieces do", "have no seam allowance, but other pieces do"),
    ] {
        if !l.is_empty() {
            let text = if l.len() == 1 { format!("{} {one}", l[0].name) } else { format!("{} pieces {more}: {}", l.len(), list(&l)) };
            say(Kind::Look, text, l.iter().map(|s| (s.id, None)).collect());
        }
    }
    if !pleated.is_empty() {
        say(Kind::Tip, format!("The cut line shows the pleats open: {}", list(&pleated)), pleated.iter().map(|s| (s.id, None)).collect());
    }
    let mut names: HashMap<&str, Vec<Id>> = HashMap::new();
    for s in p.sheets.iter().filter(|s| s.piece.is_some()) {
        names.entry(s.name.as_str()).or_default().push(s.id);
    }
    let mut twice: Vec<_> = names.into_iter().filter(|(_, l)| l.len() > 1).collect();
    twice.sort();
    for (name, l) in twice {
        say(Kind::Look, format!("{} pieces are called {name}", l.len()), l.iter().map(|&s| (s, None)).collect());
    }
    out.sort_by_key(|a| a.kind);
    out
}

/// The first few names.
fn list(l: &[&Sheet]) -> String {
    let names: Vec<&str> = l.iter().take(4).map(|s| s.name.as_str()).collect();
    if l.len() > 4 { format!("{} and {} more", names.join(", "), l.len() - 4) } else { names.join(", ") }
}

/// Ends closer together than this, in mm, were meant to meet.
const NEARLY: f64 = 3.0;

fn loose_ends(s: &Sheet) -> Vec<(Pt, f64)> {
    let lines: Vec<(Vec<Pt>, bool)> = s.objects.iter().filter_map(|o| if let Shape::Line { pts, closed } = &o.shape { (pts.len() > 1).then(|| (path(pts, *closed), *closed)) } else { None }).collect();
    let mut out: Vec<(Pt, f64)> = Vec::new();
    for (i, (l, closed)) in lines.iter().enumerate() {
        if *closed {
            continue;
        }
        for end in [l[0], l[l.len() - 1]] {
            let gap = lines.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, (o, _))| off(end, o)).fold(f64::INFINITY, f64::min);
            // The other line's end reports the same gap.
            if gap > 0.01 && gap < NEARLY && !out.iter().any(|(p, _)| p.dist(end) <= NEARLY) {
                out.push((end, gap));
            }
        }
    }
    out
}

/// Tips of the cut line that stick out much further than the allowance is wide.
fn spikes(p: &PieceLine) -> Vec<(Pt, f64)> {
    let sew: Vec<Pt> = p.sides.iter().flatten().copied().collect();
    if sew.len() < 2 {
        return Vec::new();
    }
    let far: Vec<(Pt, f64)> = p.cut.iter().filter_map(|c| c.last()).map(|&q| (q, off(q, &sew))).collect();
    let widest = p.cut.iter().filter(|c| c.len() > 1).map(|c| off(c[c.len() / 2], &sew)).fold(0.0, f64::max);
    far.into_iter().filter(|f| f.1 > 3.0 * widest.max(5.0)).collect()
}

/// What looks odd from one size to the next.
pub fn look_at_sizes(p: &Pattern, z: &Sizes) -> Vec<Advice> {
    let mut out = Vec::new();
    for s in p.sheets.iter().filter(|s| s.piece.is_some()) {
        let around = |m: &HashMap<i64, Sheet>| Some(m.get(&s.from?)?.piece.as_ref()?.sides.iter().map(|l| length(l)).sum::<f64>());
        let all: Vec<(&str, Option<f64>)> = z.sizes.iter().map(|(z, m)| (z.name.as_str(), around(m))).collect();
        if let Some((name, _)) = all.iter().find(|a| a.1.is_none()) {
            out.push(Advice { kind: Kind::Problem, text: format!("The outline of {} does not close in size {name}", s.name), at: vec![(s.id, None)] });
            continue;
        }
        let v: Vec<(&str, f64)> = all.into_iter().filter_map(|(n, l)| Some((n, l?))).collect();
        let grows = v.last().zip(v.first()).map_or(0.0, |(b, a)| b.1 - a.1);
        for w in v.windows(2) {
            let by = w[1].1 - w[0].1;
            if by.abs() > 2.0 && grows.abs() > 2.0 && by * grows < 0.0 {
                let how = if by < 0.0 { "smaller" } else { "larger" };
                out.push(Advice { kind: Kind::Problem, text: format!("{}: size {} is {how} than size {}, against the other sizes ({:.1} mm around)", s.name, w[1].0, w[0].0, by.abs()), at: vec![(s.id, None)] });
            }
        }
    }
    out
}

/// A piece in a few numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub around: f64,
    pub notches: usize,
    /// Narrowest and widest seam allowance.
    pub seam: Option<(f64, f64)>,
    pub sizes: Vec<String>,
}

pub fn facts(p: &Pattern, sheet: Id) -> Option<Facts> {
    let s = p.sheet(sheet)?;
    let q = s.piece.as_ref()?;
    let b = crate::geom::BBox::of(&q.sides.concat());
    let w: Vec<f64> = q.seams.iter().flat_map(|w| [w.0, w.1]).collect();
    let sizes = p.source.as_ref().filter(|_| p.is_model()).and_then(|m| grade::axes(&m.bytes, s.from).into_iter().next());
    Some(Facts {
        name: s.name.clone(),
        width: b.width(),
        height: b.height(),
        around: q.sides.iter().map(|l| length(l)).sum(),
        notches: s.objects.iter().filter(|o| matches!(o.shape, Shape::Notch { .. })).count(),
        seam: (!q.cut.is_empty()).then(|| (w.iter().copied().fold(f64::MAX, f64::min), w.iter().copied().fold(f64::MIN, f64::max))),
        sizes: sizes.map_or_else(Vec::new, |a| a.sizes.into_iter().map(|z| z.name).collect()),
    })
}

/// Shorter sides than this, in mm, look alike by chance.
const TELLING: f64 = 80.0;

/// Two sides of different pieces that are as long and as bent as each other, and like no side of another piece, are most
/// likely sewn together.
pub fn partners(p: &Pattern) -> Vec<[Side; 2]> {
    let mut all: Vec<(Side, f64, f64)> = Vec::new();
    let mut around: HashMap<Id, f64> = HashMap::new();
    for s in &p.sheets {
        let Some(q) = &s.piece else { continue };
        around.insert(s.id, q.sides.iter().map(|l| length(l)).sum());
        for (n, l) in q.sides.iter().enumerate() {
            let long = length(l);
            if long >= TELLING {
                all.push((Side { sheet: s.id, what: What::Side(n) }, long, l[0].dist(l[l.len() - 1])));
            }
        }
    }
    let alike = |a: &(Side, f64, f64), b: &(Side, f64, f64)| {
        // A lining or fusing copies its piece side by side; those are not sewn along one side only.
        let copy = (around[&a.0.sheet] - around[&b.0.sheet]).abs() < 2.0;
        a.0.sheet != b.0.sheet && !copy && (a.1 - b.1).abs() <= FITS && (a.2 - b.2).abs() <= 0.01 * a.1
    };
    // Left and right of one piece may both fit, as shoulders do; another piece may not.
    let only = |a: &(Side, f64, f64)| {
        let l: Vec<_> = all.iter().filter(|b| alike(a, b)).collect();
        l.first().filter(|f| l.iter().all(|b| b.0.sheet == f.0.sheet)).map(|f| **f)
    };
    let mut out = Vec::new();
    for a in &all {
        if let Some(b) = only(a).filter(|b| only(b).is_some_and(|c| c.0.sheet == a.0.sheet)) {
            // Once for each two pieces and length.
            let known = |q: &[Side; 2]| {
                let same = |s: Side, t: &(Side, f64, f64)| s.sheet == t.0.sheet && all.iter().any(|x| x.0 == s && (x.1 - t.1).abs() <= 2.0 * FITS);
                (same(q[0], a) && same(q[1], &b)) || (same(q[0], &b) && same(q[1], a))
            };
            if !out.iter().any(known) {
                out.push([a.0, b.0]);
            }
        }
    }
    out
}

/// Sides that are further apart than this in some size, in mm, were alike by chance.
const CHANCE: f64 = 8.0;

/// What does not go together along sides that are probably sewn to each other.
pub fn look_at_partners(p: &Pattern, z: Option<&Sizes>) -> Vec<Advice> {
    let mut out = Vec::new();
    for pair in partners(p) {
        let of = |s: Side| {
            let q = p.sheet(s.sheet)?;
            let l = shape_of(q, s.what)?;
            let marks = q.objects.iter().filter(|o| matches!(&o.shape, Shape::Notch { at, .. } if off(*at, &l) < 0.5)).count();
            Some((q.name.as_str(), l[l.len() / 2], marks))
        };
        let (Some(a), Some(b)) = (of(pair[0]), of(pair[1])) else { continue };
        let at = vec![(pair[0].sheet, Some(a.1)), (pair[1].sheet, Some(b.1))];
        let worst = z.and_then(|z| compare(p, pair, Some(z))).and_then(|f| f.worst().cloned());
        let by = worst.as_ref().map_or(0.0, |w| (w.a - w.b).abs());
        if by > CHANCE {
            continue;
        }
        if let Some(w) = worst.filter(|_| by > 2.0 * FITS) {
            let text = format!("{} and {} have two sides that seem to belong together, but in size {} they are {by:.1} mm apart. Check their grading", a.0, b.0, w.size);
            out.push(Advice { kind: Kind::Problem, text, at: at.clone() });
        }
        if a.2 != b.2 && a.2.min(b.2) > 0 {
            let text = format!("{} and {} have two sides that seem to belong together, but with {} and {} notches", a.0, b.0, a.2, b.2);
            out.push(Advice { kind: Kind::Look, text, at });
        }
    }
    out
}

/// What the assistant shows and what it is working on.
#[derive(Default)]
pub struct Assistant {
    pub open: bool,
    seen: Option<Arc<Pattern>>,
    pub advice: Vec<Advice>,
    /// The piece on the current sheet.
    pub facts: Option<Facts>,
    pub sizes: Option<Arc<Sizes>>,
    work: Option<mpsc::Receiver<Sizes>>,
    /// The place that was last asked for, to be marked on the desk.
    pub mark: Option<(Id, Pt)>,
    pub first: Option<Side>,
    pub fit: Option<Fit>,
}

impl Assistant {
    /// Whether the sizes are still being read.
    pub fn busy(&self) -> bool {
        self.work.is_some()
    }

    /// Looks again when the pattern has changed. Sizes are read in the background.
    pub fn refresh(&mut self, now: &Arc<Pattern>) {
        let done = self.work.as_ref().map(|w| w.try_recv());
        let mut fresh = false;
        match done {
            Some(Ok(z)) => (self.sizes, self.work, fresh) = (Some(Arc::new(z)), None, true),
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.work = None,
            _ => {}
        }
        let changed = self.seen.as_ref().is_none_or(|s| !Arc::ptr_eq(s, now));
        if !changed && !fresh {
            return;
        }
        let model = now.source.as_ref().filter(|_| now.is_model()).map(|s| s.bytes.clone());
        if changed {
            self.seen = Some(now.clone());
            let gone = |s: &Side| now.sheet(s.sheet).and_then(|q| shape_of(q, s.what)).is_none();
            self.first = self.first.filter(|s| !gone(s));
            self.mark = self.mark.filter(|m| now.sheet(m.0).is_some());
            self.fit = self.fit.take().filter(|f| !f.sides.iter().any(gone));
        }
        let known = |z: &Arc<Sizes>| model.as_ref().is_some_and(|b| Arc::ptr_eq(b, &z.of));
        self.sizes = self.sizes.take().filter(known);
        if let (Some(b), None, None) = (model, &self.sizes, &self.work) {
            let (tell, work) = mpsc::channel();
            std::thread::spawn(move || tell.send(Sizes::read(b)));
            self.work = Some(work);
        }
        self.advice = look(now);
        if let Some(z) = &self.sizes {
            self.advice.extend(look_at_sizes(now, z));
        }
        self.advice.extend(look_at_partners(now, self.sizes.as_deref()));
        // The sheet that is being worked on comes first.
        let on_view = |a: &Advice| now.current.is_some_and(|c| a.at.iter().any(|q| q.0 == c));
        self.advice.sort_by_key(|a| (a.kind, !on_view(a)));
        self.facts = now.current.and_then(|c| facts(now, c));
        if let Some(f) = &self.fit {
            self.fit = compare(now, f.sides, self.sizes.as_deref());
        }
    }
}
