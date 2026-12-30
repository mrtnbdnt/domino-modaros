//! Attach and Detach: making two points one, so that lines stay joined, and taking a shared point apart again.

use crate::draw::curve_of_line;
use crate::edit::{At, Picked};
use crate::geom::Pt;
use crate::model::*;
use crate::store::Store;

/// The lines drawn through a point: the list of points, and the line it belongs to.
fn lines_through(s: &Store, point: i64) -> Vec<(i64, i64)> {
    let lists: Vec<i64> = s.users(point).into_iter().filter(|(_, f)| f == "Lieu").map(|u| u.0).filter(|&k| ["Sc", "Bz"].contains(&s.kind(k))).collect();
    lists.into_iter().filter_map(|l| s.users(l).into_iter().find(|(k, _)| s.kind(*k) == "Crb").map(|c| (l, c.0))).collect()
}

fn attach_in_model(s: &mut Store, a: i64, b: i64) -> Result<(), String> {
    if lines_through(s, a).iter().any(|(l, _)| s.ints(*l, "Lieu").contains(&b)) {
        return Err("These two points are on the same line, so they cannot become one".into());
    }
    if lines_through(s, a).is_empty() {
        return Err("Click the end of a line first, then the point it goes to".into());
    }
    let plain = |k: i64| ["Vect", "Crb", "Lieu", "Transpo"].iter().all(|f| s.int(k, f) == 0) && s.has(k, "x") && s.has(k, "y");
    if !plain(a) {
        return Err("This point is worked out from others and cannot be attached. Click its line's own point".into());
    }
    // Records may only point back, so the point that stays must stand before all that will use it.
    let first_user = |k: i64| s.users(k).iter().map(|u| u.0).min().unwrap_or(i64::MAX);
    let (stays, goes) = if b < first_user(a) {
        (b, a)
    } else if plain(b) && a < first_user(b) {
        // The other one stays, but takes over the place and the grading.
        let place = ["x", "y"].map(|f| s.float(b, f));
        let rules = (s.ints(b, "Loi"), s.ints(b, "VLoi"));
        if rules.0.iter().chain(&rules.1).any(|&r| r >= a) {
            return Err("Attach these points the other way round: first the other one, then this one".into());
        }
        for (f, v) in ["x", "y"].into_iter().zip(place) {
            s.set_float(a, f, v.ok_or("This point has no position")?)?;
        }
        for (f, v) in [("Loi", rules.0), ("VLoi", rules.1)] {
            if s.has(a, f) {
                s.set_ints(a, f, &v)?;
            }
        }
        (a, b)
    } else {
        return Err("Attach these points the other way round: first the other one, then this one".into());
    };
    for (k, f) in s.users(goes) {
        s.relink(k, &f, goes, stays)?;
    }
    s.remove(goes)
}

fn detach_in_model(s: &mut Store, point: i64, at: Pt) -> Result<(), String> {
    let lines = lines_through(s, point);
    if lines.len() < 2 {
        return Err("This point belongs to one line only".into());
    }
    // The line that was clicked gets a point of its own.
    let far = |line: i64| curve_of_line(s, line).map_or(f64::INFINITY, |c| c.locate(at).1);
    let &(list, _) = lines.iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).ok_or("The line is gone")?;
    let mut before = list;
    let copy = |s: &mut Store, k: i64, before: &mut i64| {
        let n = s.add_like(k, *before)?;
        *before += 1;
        Ok::<i64, String>(n)
    };
    // Grading of its own too, so that changing one leaves the other.
    let mut rules: Vec<(i64, i64)> = Vec::new();
    for r in s.ints(point, "Loi") {
        let reg = copy(s, s.int(r, "Reg"), &mut before)?;
        let new = copy(s, r, &mut before)?;
        s.set_int(new, "Reg", reg)?;
        rules.push((r, new));
    }
    let new = copy(s, point, &mut before)?;
    for f in ["Loi", "VLoi"] {
        if s.has(new, f) {
            let v: Vec<i64> = s.ints(new, f).iter().map(|r| rules.iter().find(|x| x.0 == *r).map_or(*r, |x| x.1)).collect();
            s.set_ints(new, f, &v)?;
        }
    }
    s.relink(before, "Lieu", point, new)
}

impl Pattern {
    /// Makes a point one with another: its lines now end at the other point.
    pub fn attach(&mut self, a: Picked, b: Picked) -> Result<(), String> {
        if a == b {
            return Err("Click two different points".into());
        }
        if a.sheet != b.sheet {
            return Err("Both points must be on the same sheet".into());
        }
        match (a.at, b.at) {
            (At::Rec(x), At::Rec(y)) => self.edit_model(|s| attach_in_model(s, x, y)),
            _ => {
                let (p, q) = self.position(a).zip(self.position(b)).ok_or("The point is gone")?;
                self.move_point(a, q - p)
            }
        }
    }

    /// Gives the line at `at` a point of its own where it shared one with other lines.
    pub fn detach_point(&mut self, p: Picked, at: Pt) -> Result<(), String> {
        match p.at {
            At::Rec(k) => self.edit_model(|s| detach_in_model(s, k, at)),
            At::Own { .. } => Err("Points on this sheet are not joined to each other".into()),
        }
    }
}
