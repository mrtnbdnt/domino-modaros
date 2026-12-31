//! Grain lines: the direction in which a piece lies on the cloth.

use crate::blank;
use crate::draw::{add_point, check_whole, drop_record, pattern_for, set_if};
use crate::geom::Pt;
use crate::model::*;
use crate::store::Store;

/// A line drawn by hand this close to level, upright or 45 degrees, in degrees, is meant to be exactly that.
const NEARLY: f64 = 4.0;
/// Shorter than this, in mm, a grain line has no clear direction.
const SHORTEST: f64 = 5.0;
/// What Modaris calls the grain line among the axes of a piece.
const NAME: &str = "DF";

/// Turns a line that is nearly level, upright or at 45 degrees around its middle until it is.
pub fn straighten(a: Pt, b: Pt) -> (Pt, Pt) {
    let (d, step) = (b - a, 45f64.to_radians());
    let along = d.y.atan2(d.x);
    let to = (along / step).round() * step;
    if (along - to).abs() > NEARLY.to_radians() {
        return (a, b);
    }
    let mid = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let half = a.dist(b) / 2.0;
    let v = Pt::new(to.cos() * half, to.sin() * half);
    (mid - v, mid + v)
}

/// Gives a piece this grain line in place of the one it has.
pub(crate) fn set_in_model(s: &mut Store, piece: i64, a: Pt, b: Pt) -> Result<(), String> {
    check_whole(s)?;
    let g = s.int(piece, "Geom");
    let on = |s: &Store, k: i64| s.int(s.int(k, "Vect"), "Geom") == g;
    let alone = s.of_kind("Piec").into_iter().filter(|&k| s.int(k, "Geom") == g).count() == 1;
    let old: Vec<i64> = s
        .of_kind("Rep")
        .into_iter()
        .filter(|&k| s.text(k, "n").trim() == NAME && (s.int(k, "Piec") == piece || alone && s.int(k, "Piec") == 0 && on(s, k)))
        .collect();
    let mut before = s.last() as i64;
    let fits = |k: i64| s.text(k, "n").trim() == NAME && s.has(k, "Piec") && s.has(s.int(k, "Vect"), "c");
    let rep = pattern_for(s, "Rep", before, g, fits).ok_or("This model has no grain line to make a new one like")?;
    let own = blank::is_own(s);
    let mut ends = Vec::new();
    for at in [a, b] {
        let k = add_point(s, before, g, at)?;
        if own {
            // Without a layer the ends are not shown as loose points on the drawing.
            s.set_int(k, "m", 0)?;
        }
        ends.push(k);
        before += 1;
    }
    let v = s.add_like(s.int(rep, "Vect"), before)?;
    before += 1;
    set_if(s, v, &[("Lieu", ends[0]), ("c", ends[1]), ("Crb", 0), ("Vect", 0), ("Geom", g), ("Geop", g)])?;
    s.set_float(v, "a", 0.0)?;
    let k = s.add_like(rep, before)?;
    let layer = s.int(piece, "m");
    set_if(s, k, &[("Vect", v), ("Piec", piece), ("m", layer)])?;
    // The old ones stand in front of everything new, so they go last.
    for k in old.into_iter().rev() {
        let v = s.int(k, "Vect");
        let ends = [s.int(v, "Lieu"), s.int(v, "c")].map(|p| (p > 0 && s.int(p, "m") == 0).then(|| s.was(p)).filter(|&w| w > 0));
        let v = s.was(v);
        drop_record(s, s.was(k))?;
        if s.now(v).is_some_and(|n| s.users(n).is_empty()) {
            drop_record(s, v)?;
            for p in ends.into_iter().flatten() {
                if s.now(p).is_some_and(|n| s.users(n).is_empty()) {
                    drop_record(s, p)?;
                }
            }
        }
    }
    Ok(())
}

impl Pattern {
    /// Draws the grain line of the piece on a sheet, in place of the one it has.
    pub fn set_grain(&mut self, sheet: Id, a: Pt, b: Pt) -> Result<(), String> {
        if a.dist(b) < SHORTEST {
            return Err("The two ends of a grain line cannot be at the same place".into());
        }
        let (a, b) = straighten(a, b);
        let s = self.sheet(sheet).ok_or("The sheet is gone")?;
        if s.from.is_some() {
            let piece = s.piece.as_ref().map(|q| q.rec).ok_or("Click on a piece. This sheet is a drawing; cut a piece out of it first (F4, Seam)")?;
            return self.edit_model(|s| set_in_model(s, piece, a, b));
        }
        self.on_sheet(sheet, |s| {
            s.objects.retain(|o| !matches!(o.shape, Shape::Grain { .. }));
            Ok(())
        })?;
        self.own_object(sheet, Shape::Grain { a, b })
    }
}
