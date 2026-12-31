//! Cutting a piece out of a drawing. In a model the piece keeps following the lines it was cut from, so
//! moving, grading and seam allowances go on working.

use crate::area::{self, Side};
use crate::draw::{add_point, check_whole, curve_of, pattern_for, set_if, shapes, sheet_of};
use crate::geom::{self, Pt};
use crate::{blank, grain};
use crate::model::*;
use crate::store::Store;

/// A point of the drawing this close to a corner, in mm, is that corner.
const SAME: f64 = 0.05;
/// How much the outline that is read back may differ, as a share of the area.
const WHOLE: f64 = 0.005;

const NO_LIKE: &str = "This model has no piece that a new one can be made like";

fn outline(sides: &[Side]) -> Vec<Pt> {
    sides.iter().flat_map(|s| s.pts[..s.pts.len() - 1].iter().copied()).collect()
}

/// A level grain line inside a new piece, for the user to change.
fn level(path: &[Pt]) -> (Pt, Pt) {
    let mid = geom::interior_point(path).unwrap_or(path[0]);
    let half = geom::BBox::of(path).width() * 0.15;
    (Pt::new(mid.x - half, mid.y), Pt::new(mid.x + half, mid.y))
}

/// The point where side `b` begins and side `a` ends: one that is there, or a new one where the lines cross.
fn corner(s: &mut Store, before: &mut i64, g: i64, (a, b): (i64, i64), at: Pt) -> Result<i64, String> {
    let (near, at_end) = shapes(s, |m, r| {
        let mut l: Vec<(u8, f64, i64)> = Vec::new();
        for (k, o) in m.of_kind("Lieu").filter(|(_, o)| o.int("Geom") == g) {
            let Ok(p) = r.point(k) else { continue };
            if p.dist(at) <= SAME {
                // Best is the crossing of these two lines, or a point both are drawn through; then a point of one.
                let on = |line: i64| m.obj(line).and_then(|c| m.obj(c.int("Sc").max(c.int("Bz")))).is_some_and(|c| c.ints("Lieu").contains(&k));
                let crossing = [(a, b), (b, a)].contains(&(o.int("Crb"), o.int("ci")));
                let rank = if crossing || on(a) && on(b) { 0 } else if on(a) || on(b) { 1 } else { 2 };
                l.push((rank, p.dist(at), k));
            }
        }
        l.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
        let ends = |line: i64| r.curve(line).is_ok_and(|c| [c.path.first(), c.path.last()].into_iter().flatten().any(|e| e.dist(at) <= 2.0 * SAME));
        Ok((l.first().copied(), ends(a) && ends(b)))
    })?;
    // Lines that meet end to end can run on smoothly, without a crossing in any other size.
    if let Some((rank, _, k)) = near {
        if rank == 0 || at_end {
            return Ok(k);
        }
    }
    let like = pattern_for(s, "Lieu", *before, g, |k| s.int(k, "ci") > 0 && s.int(k, "Crb") > 0 && s.int(k, "Lieu") > 0);
    if let (Some(like), true) = (like, a != b && !at_end) {
        let from = match near {
            Some((_, _, k)) => k,
            None => {
                let k = add_point(s, *before, g, at)?;
                *before += 1;
                k
            }
        };
        let k = s.add_like(like, *before)?;
        *before += 1;
        set_if(s, k, &[("Crb", a), ("ci", b), ("Lieu", from), ("Geom", g), ("Geop", g)])?;
        return Ok(k);
    }
    if let Some((_, _, k)) = near {
        return Ok(k);
    }
    let k = add_point(s, *before, g, at)?;
    *before += 1;
    Ok(k)
}

fn piece_in_model(s: &mut Store, from: i64, sides: &[(i64, Side)], name: &str) -> Result<(), String> {
    check_whole(s)?;
    let g = sheet_of(s, from)?;
    let mut before = s.last() as i64;
    let simple = |k: i64| {
        let usual = |f: &str| ["", "COIN_DEFAUT"].contains(&s.text(k, f).trim());
        s.int(k, "f") > 0 && s.int(k, "d") == 0 && ["od", "of", "nod", "nof"].iter().all(|f| usual(f))
    };
    let mrg = pattern_for(s, "Mrg", before, g, simple).ok_or(NO_LIKE)?;
    let cont = Some(s.int(mrg, "Cont")).filter(|&k| k > 0).ok_or(NO_LIKE)?;
    let piec = Some(s.int(cont, "Piec")).filter(|&k| k > 0).ok_or(NO_LIKE)?;
    let list = s.of_kind("IntPiec").into_iter().find(|&k| s.int(k, "Piec") == piec);
    let title = s.of_kind("Chp").into_iter().find(|&k| s.text(k, "nom") == "#nom" && s.has(k, "ch")).ok_or(NO_LIKE)?;

    // Notches that lie on the sides belong to the piece too.
    let notches = shapes(s, |m, r| {
        let on = |p: Pt| sides.iter().any(|(_, s)| s.pts.windows(2).any(|w| geom::segment_distance(p, w[0], w[1]) <= SAME));
        let of_sheet = |k: i64| m.obj(k).is_some_and(|v| v.int("Geom") == g);
        Ok(m.of_kind("Cran").filter(|(_, o)| of_sheet(o.int("Vect")) && r.vector(o.int("Vect")).is_ok_and(|v| on(v.0))).map(|(k, _)| k).collect::<Vec<i64>>())
    })?;

    let n = sides.len();
    let mut corners = Vec::new();
    for i in 0..n {
        let lines = (sides[(i + n - 1) % n].0, sides[i].0);
        corners.push(corner(s, &mut before, g, lines, sides[i].1.pts[0])?);
    }
    let mut add = |s: &mut Store, like: i64| {
        let k = s.add_like(like, before)?;
        before += 1;
        Ok::<i64, String>(k)
    };
    let new = add(s, piec)?;
    set_if(s, new, &[("Geom", g), ("Geop", g), ("VCout", 0), ("sy", 0)])?;
    if s.has(new, "a") {
        // Without a grain line of its own the piece lies as it is drawn.
        s.set_float(new, "a", 0.0)?;
    }
    let ring = add(s, cont)?;
    set_if(s, ring, &[("Piec", new), ("VCout", 0), ("ferme", 1)])?;
    for i in 0..n {
        let k = add(s, mrg)?;
        set_if(s, k, &[("Cont", ring), ("f", sides[i].0), ("d", 0), ("VCout", 0), ("Vther", 0), ("ld", corners[i]), ("lf", corners[(i + 1) % n])])?;
    }
    if let Some(list) = list {
        let k = add(s, list)?;
        set_if(s, k, &[("Piec", new)])?;
        for f in ["Ca", "Ci", "Pi", "Pli", "Cri", "sens"].into_iter().filter(|f| s.has(k, f)).collect::<Vec<_>>() {
            let v: Vec<i64> = match f {
                "Cri" => notches.clone(),
                "sens" => vec![0; notches.len()],
                _ => Vec::new(),
            };
            s.set_ints(k, f, &v)?;
        }
    }
    let word = s.add_text(name)?;
    let k = add(s, title)?;
    s.set_int(k, "ref", new)?;
    s.set_int(k, "ch", word)?;
    if blank::is_own(s) {
        let (a, b) = level(&outline(&sides.iter().map(|s| s.1.clone()).collect::<Vec<_>>()));
        grain::set_in_model(s, new, a, b)?;
    }

    // Read it back: every line has its own way of being followed, and only the same area will do.
    let want = geom::area(&sides.iter().flat_map(|(_, s)| s.pts[..s.pts.len() - 1].iter().copied()).collect::<Vec<_>>());
    let got = shapes(s, |_, r| r.outline(new).map(|o| geom::area(&o.points().iter().map(|p| p.at).collect::<Vec<_>>())))?;
    if (got - want).abs() > WHOLE * want + 1.0 {
        return Err("Modaros cannot make a piece from this area yet".into());
    }
    Ok(())
}

impl Pattern {
    fn lines_of(&self, sheet: Id) -> (Vec<Id>, Vec<Vec<Pt>>) {
        let line = |o: &Object| match &o.shape {
            Shape::Line { pts, closed } if pts.len() > 1 => Some((o.id, curve_of(pts, *closed).path)),
            _ => None,
        };
        self.seen(sheet).filter_map(line).unzip()
    }

    /// The outline of every closed area on a sheet.
    pub fn areas(&self, sheet: Id) -> Vec<Vec<Pt>> {
        area::all(&self.lines_of(sheet).1)
    }

    /// The outline around the places on a sheet, with the object each side belongs to.
    pub fn area_around(&self, sheet: Id, places: &[Pt]) -> Result<Vec<(Id, Side)>, String> {
        let (ids, paths) = self.lines_of(sheet);
        Ok(area::around(&paths, places)?.into_iter().map(|s| (ids[s.line], s)).collect())
    }

    /// Lines that meet in the size on view can lie apart in another.
    fn closes_in_every_size(&self, name: &str) -> Result<(), String> {
        let Some(src) = &self.source else { return Ok(()) };
        for axis in crate::grade::axes(&src.bytes, None) {
            for z in &axis.sizes {
                let p = crate::import::read_size(src.bytes.clone(), axis.step(z))?;
                let note = |n: &String| n.starts_with("Outlines to check") && n.contains(&format!("{name}:"));
                if p.source.iter().flat_map(|s| &s.not_understood).any(note) {
                    return Err(format!("The outline would not close in size {}. Zoom in and look for small areas at the corners", z.name));
                }
            }
        }
        Ok(())
    }

    /// A name for a new piece that no sheet has yet.
    pub fn free_name(&self) -> String {
        (1..).map(|n| format!("piece {n}")).find(|n| self.sheets.iter().all(|s| s.name != *n)).unwrap_or_default()
    }

    /// Makes a piece of the area around the places.
    pub fn cut_out(&mut self, sheet: Id, places: &[Pt], name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(|c| c.is_control()) || name.len() > 60 {
            return Err("Give the piece a name of at most 60 letters".into());
        }
        if self.sheets.iter().any(|s| s.name == name && s.piece.is_some()) {
            return Err(format!("There is already a piece called {name}"));
        }
        let sides = self.area_around(sheet, places)?;
        if sides.is_empty() {
            return Err("Click inside an area first".into());
        }
        let s = self.sheet(sheet).ok_or("The sheet is gone")?;
        if let Some(from) = s.from {
            let rec = |id: Id| s.objects.iter().find(|o| o.id == id).and_then(|o| o.rec);
            let sides: Vec<(i64, Side)> = sides
                .into_iter()
                .map(|(id, side)| Ok((rec(id).ok_or("Cut the piece out on the sheet these lines come from")?, side)))
                .collect::<Result<_, String>>()?;
            self.edit_model(|s| piece_in_model(s, from, &sides, name))?;
            return self.closes_in_every_size(name);
        }
        let all: Vec<Side> = sides.into_iter().map(|s| s.1).collect();
        let path = outline(&all);
        let id = self.add_sheet(name);
        self.add_object(id, Shape::Line { pts: path.iter().map(|&at| LinePt { at, corner: true, rec: None }).collect(), closed: true });
        let (a, b) = level(&path);
        self.add_object(id, Shape::Grain { a, b });
        Ok(())
    }
}
