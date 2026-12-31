//! Adding and deleting points, lines and notches. In a model, a new record is a copy of one of the
//! same kind, so it has the layout and the settings the file already uses.

use crate::edit::{At, Picked};
use crate::geom::{segment_distance, Pt};
use crate::mdl::Model;
use crate::mdl_geom::{smooth, Curve, Resolver};
use crate::model::*;
use crate::store::Store;
use std::collections::HashSet;
use std::f64::consts::FRAC_PI_2;

/// A place on a sheet, on a point that is already there or free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub sheet: Id,
    pub at: Pt,
    pub on: Option<At>,
}

/// Points closer together than this, in mm, are one point.
const SAME: f64 = 0.1;
/// A point that moves less than this, in mm, has stayed where it was.
const STAYS: f64 = 1e-3;
/// Depth of a notch on a sheet without a model, in mm.
const DEPTH: f64 = 5.0;

/// Works with the shapes of a model. Long chains of links need a deep stack.
pub(crate) fn shapes<T: Send>(s: &Store, f: impl FnOnce(&Model, &Resolver) -> Result<T, String> + Send) -> Result<T, String> {
    let b = s.bytes();
    std::thread::scope(|t| {
        let run = || Model::parse(&b).and_then(|m| f(&m, &Resolver::new(&m)));
        let work = std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(t, run).map_err(|e| e.to_string())?;
        work.join().unwrap_or_else(|_| Err("the model is damaged".into()))
    })
}

fn is_plain(s: &Store, k: i64) -> bool {
    s.kind(k) == "Lieu" && s.has(k, "x") && s.has(k, "y") && ["Vect", "Crb", "Lieu", "Transpo"].iter().all(|f| s.int(k, f) == 0)
}

/// The nearest record in front of `before` that a new one can be a copy of, on sheet `g` if possible.
pub(crate) fn pattern_for(s: &Store, kind: &str, before: i64, g: i64, fits: impl Fn(i64) -> bool) -> Option<i64> {
    let all: Vec<i64> = (1..before).rev().filter(|&k| s.kind(k) == kind && fits(k)).collect();
    all.iter().copied().find(|&k| s.int(k, "Geom") == g).or(all.first().copied())
}

pub(crate) fn set_if(s: &mut Store, k: i64, fields: &[(&str, i64)]) -> Result<(), String> {
    fields.iter().filter(|(f, _)| s.has(k, f)).map(|x| x.to_owned()).collect::<Vec<_>>().into_iter().try_for_each(|(f, v)| s.set_int(k, f, v))
}

pub(crate) fn add_point(s: &mut Store, before: i64, g: i64, at: Pt) -> Result<i64, String> {
    let like = pattern_for(s, "Lieu", before, g, |k| is_plain(s, k)).ok_or("This model has no plain point to make a new one like")?;
    let k = s.add_like(like, before)?;
    s.set_float(k, "x", at.x)?;
    s.set_float(k, "y", at.y)?;
    set_if(s, k, &[("Geom", g), ("Geop", g)])?;
    for f in ["Loi", "VLoi"] {
        if s.has(k, f) && s.set_ints(k, f, &[]).is_err() {
            s.set_int(k, f, 0)?;
        }
    }
    Ok(k)
}

pub(crate) fn curve_of_line(s: &Store, line: i64) -> Result<Curve, String> {
    shapes(s, |_, r| r.curve(line).map(|c| (*c).clone()))
}

/// Points on a curve are placed by section number. After a point was added to or taken out of `line`, gives
/// them the number, from `count` or else measured, that leaves them where they were on the line `old`.
fn keep_places(s: &mut Store, line: i64, old: &Curve, count: impl Fn(f64) -> f64) -> Result<(), String> {
    let new = curve_of_line(s, line)?;
    let last = old.knots.len() as f64 - 1.0;
    renumber(s, s.int(line, "Sc"), |v| {
        let place = old.place(v);
        let n = new.number(count(place));
        // Beyond the ends the number is a distance.
        if place <= 0.0 || place >= last {
            return n;
        }
        let p = old.at_section(v);
        if new.at_section(n).dist(p) < STAYS { n } else { new.section(p) }
    })
}

/// Gives the points on curve `sc`, and on its copies, a new section number.
fn renumber(s: &mut Store, sc: i64, new: impl Fn(f64) -> f64) -> Result<(), String> {
    let mut lines: HashSet<i64> = s.of_kind("Crb").into_iter().filter(|&k| s.int(k, "Sc") == sc).collect();
    loop {
        let moved: HashSet<i64> = s.of_kind("CrTr").into_iter().filter(|&k| lines.contains(&s.int(k, "Crb"))).collect();
        let n = lines.len();
        lines.extend(s.of_kind("Crb").into_iter().filter(|&k| moved.contains(&s.int(k, "CrTr"))));
        if lines.len() == n {
            break;
        }
    }
    let on = |s: &Store, k: i64| lines.contains(&s.int(k, "Crb")) && s.int(k, "ci") == 0 && s.int(k, "VCurv") == 0;
    let rules: HashSet<i64> = s.of_kind("Lieu").into_iter().filter(|&k| on(s, k)).map(|k| s.int(k, "Reg")).filter(|&r| r > 0).collect();
    for r in rules {
        if s.users(r).iter().any(|(k, _)| s.kind(*k) != "Lieu" || !on(s, *k)) {
            return Err("Not possible: a point on this line shares its place with another line".into());
        }
        let v: Vec<f64> = s.floats(r, "x").into_iter().map(&new).collect();
        s.set_floats(r, "x", &v)?;
    }
    Ok(())
}

/// The corners around place `i` of a line: the last one before it and the first one after `after`.
fn section_around(def: &[LinePt], i: usize, after: usize) -> (usize, usize) {
    let s = (0..=i).rev().find(|&k| def[k].corner).unwrap_or(0);
    let e = (after..def.len()).find(|&k| def[k].corner).unwrap_or(def.len() - 1);
    (s, e)
}

/// Curves take their points three at a time, so a new point on an arc needs a second one, or the rest of
/// the curve would change. Returns the part of the line, next to part `i`, that gets it in its middle.
fn second_part(def: &[LinePt], i: usize) -> Option<usize> {
    let (s, e) = section_around(def, i, i + 1);
    let first = s + (i - s) / 2 * 2;
    (first + 2 <= e).then_some(if i == first { i + 1 } else { i - 1 })
}

/// Which point to delete together with point `i`, for the same reason: the one that changes the line least.
/// Of several that hardly change it, the newest. `age` is higher for newer points, and none for those that stay.
fn partner(old: &Curve, i: usize, age: impl Fn(usize) -> Option<i64>) -> Result<Option<usize>, String> {
    let def = &old.def;
    let (s, e) = section_around(def, i - 1, i + 1);
    let left = e - s;
    if left == 2 || left % 2 == 1 {
        return Ok(None);
    }
    let change = |q: usize| {
        let pts: Vec<LinePt> = (0..def.len()).filter(|&k| k != i && k != q).map(|k| def[k]).collect();
        let new = curve_of(&pts, false);
        old.path.iter().map(|&p| new.locate(p).1).fold(0.0, f64::max)
    };
    let near: Vec<(f64, i64, usize)> = (s + 1..e).filter(|&q| q != i && !def[q].corner).filter_map(|q| Some((change(q), age(q)?, q))).collect();
    let least = near.iter().map(|n| n.0).fold(f64::INFINITY, f64::min);
    let best = near.into_iter().filter(|n| n.0 <= least + SAME).max_by_key(|n| n.1);
    best.map(|b| Some(b.2)).ok_or_else(|| "This cannot be deleted: a curve needs its points in pairs, and the others here are used or graded".into())
}

fn insert_in_model(s: &mut Store, line: i64, at: Pt) -> Result<i64, String> {
    let sc = s.int(line, "Sc");
    if sc == 0 {
        return Err("This line is worked out from another one. Add the point to the original line".into());
    }
    let old = curve_of_line(s, line)?;
    let u = old.section(at);
    let p = old.at_section(u);
    if old.def.iter().any(|q| q.at.dist(p) < SAME) {
        return Err("There is already a point here".into());
    }
    let i = (old.place(u).floor() as usize).min(old.def.len() - 2);
    let mut parts = vec![(i, p)];
    parts.extend(second_part(&old.def, i).map(|k| (k, old.at_section(old.number(k as f64 + 0.5)))));
    let new = sc;
    let (mut sc, mut line) = (sc, line);
    let mut added = Vec::new();
    for &(k, at) in &parts {
        added.push((k, add_point(s, sc, s.int(line, "Geom"), at)?));
        (sc, line) = (sc + 1, line + 1);
    }
    added.sort_unstable();
    let mut points = s.ints(sc, "Lieu");
    let mut corner = s.ints(sc, "car");
    corner.resize(points.len(), 1);
    let mut own = s.ints(sc, "ev");
    for &(k, rec) in added.iter().rev() {
        points.insert(k + 1, rec);
        // A point without grading must lie on a curve to follow its neighbours in the other sizes.
        corner.insert(k + 1, 0);
        let after = (k + 1) as i64;
        own.iter_mut().filter(|e| **e >= after).for_each(|e| *e += 1);
        own.push(after);
    }
    own.sort_unstable();
    s.set_ints(sc, "Lieu", &points)?;
    s.set_ints(sc, "car", &corner)?;
    if s.has(sc, "ev") {
        s.set_ints(sc, "ev", &own)?;
    }
    keep_places(s, line, &old, |v| v + parts.iter().filter(|e| v > e.0 as f64).count() as f64)?;
    Ok(new)
}

/// What a record is to the user, to say why something cannot be deleted.
fn called(kind: &str) -> &'static str {
    match kind {
        "Mrg" => "the outline of a piece",
        "Sc" | "Bz" | "PgA" => "another line",
        "Cran" => "a notch",
        "Lieu" => "another point",
        "CrTr" | "PsP" => "a copied or parallel line",
        "Cont" | "Piec" => "a piece",
        "Loi" => "a grading rule",
        "Chp" => "a name written on it",
        "Mes" | "Cit" | "Bar" | "Ligne" | "Ev" => "a measurement",
        "Rep" => "a grain line",
        "Vect" | "Transpo" => "a notch, a direction or a mirror line",
        _ => "another part of the model",
    }
}

fn check_free(s: &Store, k: i64, but: i64) -> Result<(), String> {
    match s.users(k).iter().find(|(n, _)| *n != but && s.kind(*n) != "IntPiec") {
        Some((n, _)) => Err(format!("This cannot be deleted: {} uses it", called(s.kind(*n)))),
        None => Ok(()),
    }
}

/// Takes a record out of the lists of what lies inside a piece.
fn unlist(s: &mut Store, k: i64) -> Result<(), String> {
    for l in s.of_kind("IntPiec") {
        for f in ["Pi", "Ci", "Cri"] {
            let all = s.ints(l, f);
            let keep: Vec<usize> = (0..all.len()).filter(|&n| all[n] != k).collect();
            if keep.len() == all.len() {
                continue;
            }
            s.set_ints(l, f, &keep.iter().map(|&n| all[n]).collect::<Vec<_>>())?;
            // Each notch has a direction in a second list.
            let sens = s.ints(l, "sens");
            if f == "Cri" && sens.len() == all.len() {
                s.set_ints(l, "sens", &keep.iter().map(|&n| sens[n]).collect::<Vec<_>>())?;
            }
        }
    }
    Ok(())
}

/// Deletes a record, and the rules that only it used. Works with the numbers from before the edit,
/// because every deletion changes the numbers of later records.
pub(crate) fn drop_record(s: &mut Store, was: i64) -> Result<(), String> {
    let k = s.now(was).ok_or("This is no longer in the model")?;
    let below: Vec<i64> = s.ints(k, "Loi").into_iter().chain(["Loi", "VLoi", "Reg", "VCurv"].map(|f| s.int(k, f))).chain(s.ints(k, "VLoi")).filter(|&n| n > 0).map(|n| s.was(n)).collect();
    s.remove(k)?;
    for w in below {
        if s.now(w).is_some_and(|n| s.users(n).is_empty()) {
            drop_record(s, w)?;
        }
    }
    Ok(())
}

fn delete_point(s: &mut Store, k: i64) -> Result<(), String> {
    if !is_plain(s, k) {
        return Err("This point is worked out from others and cannot be deleted yet".into());
    }
    let sc = s.users(k).into_iter().map(|(n, _)| n).find(|&n| s.kind(n) == "Sc").unwrap_or(0);
    check_free(s, k, sc)?;
    let mut gone = vec![k];
    if sc > 0 {
        let mut points = s.ints(sc, "Lieu");
        let i = points.iter().position(|&p| p == k).ok_or("The point is gone")?;
        if points.iter().filter(|&&p| p == k).count() > 1 {
            return Err("This line passes through this point twice, so it cannot be deleted".into());
        }
        if i == 0 || i + 1 == points.len() {
            return Err("This is the end of a line. Delete the line instead".into());
        }
        let line = s.of_kind("Crb").into_iter().find(|&l| s.int(l, "Sc") == sc).ok_or("The line of this point is missing")?;
        let old = curve_of_line(s, line)?;
        let age = |q: usize| {
            let r = points[q];
            (is_plain(s, r) && s.ints(r, "Loi").is_empty() && points.iter().filter(|&&p| p == r).count() == 1 && check_free(s, r, sc).is_ok())
            .then_some(r)
        };
        let mut out: Vec<usize> = partner(&old, i, age)?.into_iter().chain([i]).collect();
        out.sort_unstable();
        gone.extend(out.iter().map(|&q| points[q]).filter(|&r| r != k));
        let mut corner = s.ints(sc, "car");
        let mut own = s.ints(sc, "ev");
        for &q in out.iter().rev() {
            points.remove(q);
            if q < corner.len() {
                corner.remove(q);
            }
            let n = q as i64;
            own = own.into_iter().filter(|&e| e != n).map(|e| e - i64::from(e > n)).collect();
        }
        s.set_ints(sc, "Lieu", &points)?;
        s.set_ints(sc, "car", &corner)?;
        if s.has(sc, "ev") {
            s.set_ints(sc, "ev", &own)?;
        }
        keep_places(s, line, &old, |v| v - out.iter().filter(|&&q| v > q as f64).count() as f64)?;
    }
    for r in gone {
        unlist(s, s.now(r).ok_or("The point is gone")?)?;
        drop_record(s, r)?;
    }
    Ok(())
}

fn delete_line(s: &mut Store, k: i64) -> Result<(), String> {
    check_free(s, k, 0)?;
    let sc = s.int(k, "Sc");
    if sc == 0 {
        return Err("This line is worked out from another one and cannot be deleted yet".into());
    }
    let points = s.ints(sc, "Lieu");
    unlist(s, k)?;
    drop_record(s, k)?;
    if s.now(sc).is_some_and(|n| s.users(n).is_empty()) {
        drop_record(s, sc)?;
        for p in points {
            let Some(n) = s.now(p) else { continue };
            if is_plain(s, n) && check_free(s, n, 0).is_ok() {
                unlist(s, n)?;
                drop_record(s, p)?;
            }
        }
    }
    Ok(())
}

fn delete_notch(s: &mut Store, k: i64) -> Result<(), String> {
    check_free(s, k, 0)?;
    let v = s.int(k, "Vect");
    let p = s.int(v, "Lieu");
    unlist(s, k)?;
    drop_record(s, k)?;
    if s.now(v).is_some_and(|n| s.users(n).is_empty()) {
        drop_record(s, v)?;
        // The point that was only there to hold the notch.
        if s.now(p).is_some_and(|n| s.int(n, "Crb") > 0 && s.users(n).is_empty()) {
            drop_record(s, p)?;
        }
    }
    Ok(())
}

/// The sheet record that drawing goes to.
pub(crate) fn sheet_of(s: &Store, from: i64) -> Result<i64, String> {
    if s.kind(from) == "Geom" { Ok(from) } else { Err("Draw on the sheet this piece comes from".into()) }
}

/// Where new records go: in front of the list of what lies inside the piece, when the sheet has one
/// piece, so they can be put on that list. Otherwise at the end. Also returns whether there is a list.
fn place(s: &Store, g: i64, after: &[i64]) -> (i64, bool) {
    let pieces: Vec<i64> = s.of_kind("Piec").into_iter().filter(|&k| s.int(k, "Geom") == g).collect();
    let list = s.of_kind("IntPiec").into_iter().find(|&k| !crate::blank::is_own(s) && pieces == [s.int(k, "Piec")]);
    match list.filter(|&l| after.iter().all(|&k| k < l)) {
        Some(l) => (l, true),
        None => (s.last() as i64, false),
    }
}

fn list_inside(s: &mut Store, list: i64, f: &str, k: i64) -> Result<(), String> {
    let mut all = s.ints(list, f);
    let sens = s.ints(list, "sens");
    if f == "Cri" && s.has(list, "sens") && sens.len() == all.len() {
        s.set_ints(list, "sens", &[&sens[..], &[0]].concat())?;
    }
    all.push(k);
    s.set_ints(list, f, &all)
}

/// The closing list must stay last, so nothing can be added to a file that lacks it.
pub(crate) fn check_whole(s: &Store) -> Result<(), String> {
    if s.kind(s.last() as i64) == "NId" { Ok(()) } else { Err("This model file is cut short, so nothing can be added to it".into()) }
}

fn line_in_model(s: &mut Store, from: i64, through: &[(Pt, Option<i64>)]) -> Result<(), String> {
    check_whole(s)?;
    let g = sheet_of(s, from)?;
    let known: Vec<i64> = through.iter().filter_map(|e| e.1).chain([g]).collect();
    let (mut before, listed) = place(s, g, &known);
    let sc = pattern_for(s, "Sc", before, g, |_| true).ok_or("This model has no line to make a new one like")?;
    let crb = pattern_for(s, "Crb", before, g, |k| s.int(k, "Sc") > 0).ok_or("This model has no line to make a new one like")?;
    let (mut points, mut own) = (Vec::new(), Vec::new());
    for (n, &(at, on)) in through.iter().enumerate() {
        points.push(match on {
            Some(k) => k,
            None => {
                own.push(n as i64);
                before += 1;
                add_point(s, before - 1, g, at)?
            }
        });
    }
    let sc = s.add_like(sc, before)?;
    before += 1;
    s.set_ints(sc, "Lieu", &points)?;
    let corner: Vec<i64> = (0..points.len()).map(|n| i64::from(n == 0 || n + 1 == points.len())).collect();
    s.set_ints(sc, "car", &corner)?;
    if s.has(sc, "ev") {
        s.set_ints(sc, "ev", &own)?;
    }
    let line = s.add_like(crb, before)?;
    set_if(s, line, &[("Sc", sc), ("Geom", g), ("Geop", g), ("VCout", 0), ("ferme", 0)])?;
    if listed {
        list_inside(s, before + 1, "Ci", line)?;
    }
    Ok(())
}

fn inside(path: &[Pt], p: Pt) -> bool {
    let next = path.iter().skip(1).chain(path.first());
    path.iter().zip(next).filter(|(a, b)| (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x).count() % 2 == 1
}

/// The turn from the line's direction that makes a notch point into the piece.
fn inward(outlines: &[Vec<Pt>], at: Pt, along: f64) -> f64 {
    let into = |a: f64| outlines.iter().any(|o| inside(o, Pt::new(at.x + (along + a).cos(), at.y + (along + a).sin())));
    if into(FRAC_PI_2) && !into(-FRAC_PI_2) { FRAC_PI_2 } else { -FRAC_PI_2 }
}

/// The line behind the side of a piece that is nearest to a place.
fn side_line(s: &Store, piece: i64, at: Pt) -> Result<i64, String> {
    let rings: Vec<i64> = s.of_kind("Cont").into_iter().filter(|&k| s.int(k, "Piec") == piece).collect();
    let sides: Vec<i64> = s.of_kind("Mrg").into_iter().filter(|&k| rings.contains(&s.int(k, "Cont"))).map(|k| s.int(k, "f")).filter(|&l| l > 0).collect();
    let near = shapes(s, |_, r| Ok(sides.iter().filter_map(|&l| Some((r.curve(l).ok()?.locate(at).1, l))).min_by(|a, b| a.0.total_cmp(&b.0))))?;
    near.map(|n| n.1).ok_or_else(|| "Put the notch on the sheet this outline comes from".into())
}

/// The lists of the pieces that have this place of a line on their outline.
fn lists_at(s: &Store, g: i64, line: i64, at: Pt) -> Result<Vec<i64>, String> {
    let uses = |piece: i64| s.of_kind("Mrg").into_iter().any(|k| [s.int(k, "f"), s.int(k, "d")].contains(&line) && s.int(s.int(k, "Cont"), "Piec") == piece);
    let pieces: Vec<i64> = s.of_kind("Piec").into_iter().filter(|&k| s.int(k, "Geom") == g && uses(k)).collect();
    let there = shapes(s, |_, r| {
        let c = r.curve(line)?;
        let q = c.at_dir(c.locate(at).0).0;
        let on = |k: &i64| r.outline(*k).is_ok_and(|o| o.sides.iter().any(|l| l.windows(2).any(|w| segment_distance(q, w[0], w[1]) <= SAME)));
        Ok(pieces.into_iter().filter(on).collect::<Vec<i64>>())
    })?;
    Ok(s.of_kind("IntPiec").into_iter().filter(|&l| there.contains(&s.int(l, "Piec"))).collect())
}

/// Puts a notch on a line of the drawing, and on every piece that has this place on its outline. On the sheet of a
/// piece it goes on that piece only.
fn notch_in_model(s: &mut Store, from: i64, line: Option<i64>, at: Pt, on: Option<i64>) -> Result<(), String> {
    check_whole(s)?;
    let piece = (s.kind(from) == "Piec").then_some(from);
    let g = piece.map_or_else(|| sheet_of(s, from), |k| Ok(s.int(k, "Geom")))?;
    let line = match (line, piece) {
        (Some(l), _) => l,
        (None, Some(k)) => side_line(s, k, at)?,
        (None, None) => return Err("Put the notch on the sheet this outline comes from".into()),
    };
    let known: Vec<i64> = [line, g].into_iter().chain(on).collect();
    let (end, listed) = place(s, g, &known);
    let mut lists = match piece {
        Some(k) => s.of_kind("IntPiec").into_iter().filter(|&l| s.int(l, "Piec") == k).collect(),
        None if listed => vec![end],
        None => lists_at(s, g, line, at)?,
    };
    lists.retain(|l| known.iter().all(|k| k < l));
    let start = lists.iter().copied().min().unwrap_or(s.last() as i64);
    let mut before = start;
    let (u, turn) = shapes(s, |m, r| {
        let c = r.curve(line)?;
        let at = on.map_or(Ok(at), |k| r.point(k))?;
        let outlines: Vec<Vec<Pt>> = m.of_kind("Piec").filter(|(_, o)| o.int("Geom") == g).filter_map(|(k, _)| r.outline(k).ok()).map(|o| o.points().iter().map(|q| q.at).collect()).collect();
        let (q, along) = c.at_dir(c.locate(at).0);
        Ok((c.section(at), inward(&outlines, q, along)))
    })?;
    const NONE: &str = "This model has no notch on a line to make a new one like";
    let cran = pattern_for(s, "Cran", before, g, |k| s.int(s.int(k, "Vect"), "Crb") > 0).ok_or(NONE)?;
    let vect = s.int(cran, "Vect");
    let point = match on {
        Some(k) => k,
        None => {
            let fits = |k: i64| s.int(k, "Crb") > 0 && s.int(k, "Reg") > 0 && s.int(k, "ci") == 0 && s.int(k, "VCurv") == 0 && !s.has(k, "x");
            let like = pattern_for(s, "Lieu", before, g, fits).ok_or("This model only has notches on points. Click one of the points of the line")?;
            let reg = s.add_like(s.int(like, "Reg"), before)?;
            before += 1;
            // The same place on the line in every size.
            let n = s.floats(reg, "x").len().max(1);
            s.set_floats(reg, "x", &vec![u; n])?;
            let k = s.add_like(like, before)?;
            before += 1;
            set_if(s, k, &[("Reg", reg), ("Crb", line), ("Geom", g), ("Geop", g)])?;
            k
        }
    };
    let v = s.add_like(vect, before)?;
    before += 1;
    set_if(s, v, &[("Crb", line), ("Lieu", point), ("Geom", g), ("Geop", g)])?;
    s.set_float(v, "a", turn)?;
    let k = s.add_like(cran, before)?;
    set_if(s, k, &[("Crb", line), ("Vect", v)])?;
    // Each list has moved up by the number of new records.
    for l in lists {
        list_inside(s, l + before + 1 - start, "Cri", k)?;
    }
    Ok(())
}

pub(crate) fn curve_of(pts: &[LinePt], closed: bool) -> Curve {
    let mut def = pts.to_vec();
    if closed {
        def.extend(pts.first().copied());
    }
    let (path, knots) = smooth(&def);
    Curve { path, def, knots, by_share: false }
}

enum Hit {
    Point(At),
    Object(Id),
}

impl Pattern {
    pub(crate) fn seen(&self, sheet: Id) -> impl Iterator<Item = &Object> {
        let on = |o: &&Object| self.layers.iter().any(|l| l.id == o.layer && l.visible);
        self.sheet(sheet).into_iter().flat_map(|s| &s.objects).filter(on)
    }

    /// The line nearest to `at` within `reach`. Of two that lie on each other, the one with points of its own.
    pub(crate) fn line_near(&self, sheet: Id, at: Pt, reach: f64) -> Option<&Object> {
        let near = self.seen(sheet).filter_map(|o| match &o.shape {
            Shape::Line { pts, closed } if pts.len() > 1 => {
                let worked_out = pts.iter().all(|p| p.rec.is_none());
                let d = curve_of(pts, *closed).locate(at).1;
                (d <= reach).then_some((d + if worked_out { 1e-3 } else { 0.0 }, o))
            }
            _ => None,
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }

    /// A place to draw to: a point within `reach`, or the place itself.
    pub fn spot(&self, sheet: Id, at: Pt, reach: f64) -> Spot {
        let p = self.point_near(sheet, at, reach);
        Spot { sheet, at: p.and_then(|p| self.position(p)).unwrap_or(at), on: p.map(|p| p.at) }
    }

    fn drawn_from(&self, sheet: Id) -> Option<i64> {
        self.sheet(sheet).and_then(|s| s.from)
    }

    /// Changes a sheet that has no model, without moving the rest of the drawing on the desk.
    pub(crate) fn on_sheet<T>(&mut self, sheet: Id, f: impl FnOnce(&mut Sheet) -> Result<T, String>) -> Result<T, String> {
        let s = self.sheet_mut(sheet).ok_or("The sheet is gone")?;
        let low = s.bounds().min;
        let r = f(s)?;
        s.at = s.at + (s.bounds().min - low);
        Ok(r)
    }

    /// Adds a point on the line at `at` and returns it.
    pub fn insert_point(&mut self, sheet: Id, at: Pt, reach: f64) -> Result<Picked, String> {
        let o = self.line_near(sheet, at, reach).ok_or("No line here. Click on a line")?;
        let id = o.id;
        if self.drawn_from(sheet).is_some() {
            let line = o.rec.ok_or("Add the point on the sheet this outline comes from")?;
            let mut new = 0;
            self.edit_model(|s| insert_in_model(s, line, at).map(|k| new = k))?;
            return Ok(Picked { sheet, at: At::Rec(new) });
        }
        self.on_sheet(sheet, |s| {
            let Some(Shape::Line { pts, closed }) = s.objects.iter_mut().find(|o| o.id == id).map(|o| &mut o.shape) else { return Err("The line is gone".into()) };
            let c = curve_of(pts, *closed);
            let u = c.section(at);
            let p = c.at_section(u);
            if pts.iter().any(|q| q.at.dist(p) < SAME) {
                return Err("There is already a point here".into());
            }
            let i = (c.place(u).floor() as usize).min(c.def.len() - 2);
            // Between two corners the line stays straight on either side.
            let corner = c.def[i].corner && c.def[i + 1].corner;
            let second = second_part(&c.def, i).filter(|_| !corner);
            let mut parts: Vec<(usize, Pt)> = second.map(|k| (k, c.at_section(c.number(k as f64 + 0.5)))).into_iter().chain([(i, p)]).collect();
            parts.sort_unstable_by_key(|e| e.0);
            for &(k, at) in parts.iter().rev() {
                pts.insert(k + 1, LinePt { at, corner, rec: None });
            }
            Ok(Picked { sheet, at: At::Own { object: id, index: i + 1 + usize::from(second.is_some_and(|k| k < i)) } })
        })
    }

    fn hit(&self, sheet: Id, at: Pt, reach: f64) -> Option<Hit> {
        let point = self.point_near(sheet, at, reach).and_then(|p| Some((self.position(p)?.dist(at), Hit::Point(p.at))));
        let notches = self.seen(sheet).filter_map(|o| match o.shape {
            // The middle of the notch, because its foot is often on a point.
            Shape::Notch { at: q, angle, depth } => Some((Pt::new(q.x + angle.cos() * depth / 2.0, q.y + angle.sin() * depth / 2.0).dist(at), Hit::Object(o.id))),
            _ => None,
        });
        let near = notches.filter(|n| n.0 <= reach).chain(point).min_by(|a, b| a.0.total_cmp(&b.0));
        near.map(|n| n.1).or_else(|| self.line_near(sheet, at, reach).map(|o| Hit::Object(o.id)))
    }

    /// Deletes the point, notch or line at `at`, and tells what it was.
    pub fn delete_at(&mut self, sheet: Id, at: Pt, reach: f64) -> Result<&'static str, String> {
        let hit = self.hit(sheet, at, reach).ok_or("Nothing to delete here")?;
        if self.drawn_from(sheet).is_none() {
            return self.on_sheet(sheet, |s| {
                let id = match hit {
                    Hit::Point(At::Own { object, index }) => {
                        if let Some(Shape::Line { pts, closed }) = s.objects.iter_mut().find(|o| o.id == object).map(|o| &mut o.shape) {
                            if pts.len() <= if *closed { 3 } else { 2 } {
                                return Err("The line needs this point. Click on the line itself to delete all of it".into());
                            }
                            let c = curve_of(pts, *closed);
                            let with = if index == 0 || index + 1 >= c.def.len() { None } else { partner(&c, index, |q| (q < pts.len()).then_some(0)).ok().flatten() };
                            pts.remove(index.max(with.unwrap_or(0)));
                            if let Some(q) = with {
                                pts.remove(index.min(q));
                            }
                            return Ok("Point");
                        }
                        object
                    }
                    Hit::Object(id) => id,
                    Hit::Point(At::Rec(_)) => return Err("The point is gone".into()),
                };
                let n = s.objects.iter().position(|o| o.id == id).ok_or("This is gone")?;
                Ok(called_shape(&s.objects.remove(n).shape))
            });
        }
        let (k, what) = match hit {
            Hit::Point(At::Rec(k)) => (k, "Point"),
            Hit::Point(At::Own { .. }) => return Err("The point is gone".into()),
            Hit::Object(id) => {
                let o = self.seen(sheet).find(|o| o.id == id).ok_or("This is gone")?;
                (o.rec.ok_or("Delete it on the sheet this outline comes from")?, called_shape(&o.shape))
            }
        };
        self.edit_model(|s| match what {
            "Point" => delete_point(s, k),
            "Notch" => delete_notch(s, k),
            _ => delete_line(s, k),
        })?;
        Ok(what)
    }

    /// Draws a line through places on one sheet: straight through two, a curve through more. Its ends are
    /// joined to the points they are on. The places between them get points of their own.
    pub fn add_line(&mut self, through: &[Spot]) -> Result<(), String> {
        let [first, .., last] = through else { return Err("A line needs two ends".into()) };
        if through.iter().any(|p| p.sheet != first.sheet) {
            return Err("All points of a line must be on the same sheet".into());
        }
        if through.windows(2).any(|w| w[0].at.dist(w[1].at) < SAME) || (through.len() == 2 && first.at == last.at) {
            return Err("Two points of the line are at the same place".into());
        }
        let is_end = |n: usize| n == 0 || n + 1 == through.len();
        if let Some(from) = self.drawn_from(first.sheet) {
            let points: Vec<_> = through.iter().enumerate().map(|(n, p)| (p.at, if let (true, Some(At::Rec(k))) = (is_end(n), p.on) { Some(k) } else { None })).collect();
            return self.edit_model(|s| line_in_model(s, from, &points));
        }
        let pts = through.iter().enumerate().map(|(n, p)| LinePt { at: p.at, corner: is_end(n), rec: None }).collect();
        self.own_object(first.sheet, Shape::Line { pts, closed: false })
    }

    pub(crate) fn own_object(&mut self, sheet: Id, shape: Shape) -> Result<(), String> {
        let empty = self.sheet(sheet).ok_or("The sheet is gone")?.objects.is_empty();
        let low = self.sheet(sheet).map(|s| s.bounds().min).unwrap_or_default();
        self.add_object(sheet, shape).ok_or("The sheet is gone")?;
        if let Some(s) = self.sheet_mut(sheet).filter(|_| !empty) {
            s.at = s.at + (s.bounds().min - low);
        }
        Ok(())
    }

    /// Puts a notch on the line at `at`, pointing into the piece.
    pub fn add_notch(&mut self, sheet: Id, at: Pt, reach: f64) -> Result<(), String> {
        let o = self.line_near(sheet, at, reach).ok_or("No line here. Click on a line")?;
        let Shape::Line { pts, closed } = &o.shape else { return Err("Click on a line".into()) };
        let c = curve_of(pts, *closed);
        if let Some(from) = self.drawn_from(sheet) {
            let line = o.rec;
            let on = pts.iter().filter(|q| q.at.dist(at) <= reach).min_by(|a, b| a.at.dist(at).total_cmp(&b.at.dist(at))).and_then(|q| q.rec);
            return self.edit_model(|s| notch_in_model(s, from, line, at, on));
        }
        let (q, along) = c.at_dir(c.locate(at).0);
        let outlines: Vec<Vec<Pt>> = if *closed { vec![c.path.clone()] } else { Vec::new() };
        self.own_object(sheet, Shape::Notch { at: q, angle: along + inward(&outlines, q, along), depth: DEPTH })
    }
}

fn called_shape(s: &Shape) -> &'static str {
    match s {
        Shape::Notch { .. } => "Notch",
        Shape::Line { .. } => "Line",
        Shape::Point(_) => "Point",
        Shape::Text { .. } => "Text",
        Shape::Grain { .. } => "Grain line",
    }
}
