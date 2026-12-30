//! Changes to a pattern. On a sheet that is drawn from a model file the records of that file are
//! changed and the sheets worked out again, so everything linked to them follows. Other sheets
//! are changed directly.

use crate::geom::Pt;
use crate::grade::{self, Axis, Move};
use crate::import;
use crate::model::*;
use crate::store::Store;
use std::collections::HashMap;
use std::sync::Arc;

/// A point that was picked on a sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picked {
    pub sheet: Id,
    pub at: At,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    /// A record of the model file.
    Rec(i64),
    /// Point `index` of an object that stands on its own.
    Own { object: Id, index: usize },
}

/// Why a point of a model cannot be moved by itself.
pub fn why_fixed(s: &Store, k: i64) -> Option<&'static str> {
    if s.kind(k) != "Lieu" {
        return Some("This is not a point that can be moved");
    }
    if s.int(k, "Transpo") > 0 {
        return Some("This point is a mirrored or moved copy. Move the original point instead");
    }
    if s.int(k, "ci") > 0 {
        return Some("This point lies where two lines cross. Move one of the lines instead");
    }
    if s.int(k, "Crb") > 0 {
        return Some("This point lies along a line and follows it. Move the line's own points instead");
    }
    if s.int(k, "Vect") > 0 {
        return Some("This point is placed relative to another point and follows it");
    }
    (!s.has(k, "x") || !s.has(k, "y")).then_some("This point is calculated and cannot be moved")
}

fn missing(p: &Pattern) -> Vec<&String> {
    p.source.iter().flat_map(|s| &s.not_understood).filter(|n| n.contains("could not be worked out") || n.contains("left out")).collect()
}

impl Pattern {
    pub fn is_model(&self) -> bool {
        self.source.as_ref().is_some_and(|s| s.bytes.get(2..11) == Some(b"INCALEFID"))
    }

    /// Changes the records of the model and works its sheets out again. On an error the pattern
    /// must be thrown away; `History::try_edit` does that.
    pub fn edit_model(&mut self, f: impl FnOnce(&mut Store) -> Result<(), String>) -> Result<(), String> {
        self.edit_records(f).map(|_| ())
    }

    /// The same, and tells the new numbers of the records.
    pub fn edit_records(&mut self, f: impl FnOnce(&mut Store) -> Result<(), String>) -> Result<Store, String> {
        let src = self.source.clone().filter(|_| self.is_model()).ok_or("This sheet has no model behind it")?;
        let mut s = Store::parse(&src.bytes)?;
        f(&mut s)?;
        let fresh = import::read(s.bytes(), "")?;
        if missing(&fresh).iter().any(|n| !missing(self).contains(n)) {
            return Err("Not possible: other lines or points depend on this and could no longer be worked out".into());
        }
        let layers: HashMap<Id, Id> = fresh.layers.iter().zip(&self.layers).map(|(a, b)| (a.id, b.id)).collect();
        let first = self.layers.first().map_or(1, |l| l.id);
        let mut new: HashMap<i64, Sheet> = fresh.sheets.into_iter().filter_map(|s| Some((s.from?, s))).collect();
        // Pieces that were shown on the sheet they are drawn on, because it had only one.
        let merged: Vec<i64> = self.sheets.iter().filter_map(|s| s.piece.as_ref().map(|q| q.rec).filter(|&r| r > 0 && s.from != Some(r))).collect();
        for n in 0..self.sheets.len() {
            let Some(from) = self.sheets[n].from else { continue };
            let from = s.now(from).ok_or("The sheet is gone from the model")?;
            let sheet = new.remove(&from).ok_or_else(|| format!("Not possible: the outline of {} would no longer close", self.sheets[n].name))?;
            self.sheets[n].from = Some(from);
            let mut objects = sheet.objects;
            for o in &mut objects {
                o.id = self.new_id();
                o.layer = layers.get(&o.layer).copied().unwrap_or(first);
            }
            if self.sheets[n].piece.is_some() && sheet.piece.is_none() {
                // The piece goes to a sheet of its own and takes its name along.
                self.sheets[n].name = sheet.name.clone();
            }
            let old = &mut self.sheets[n];
            let low = old.bounds().min;
            old.objects = objects;
            old.piece = sheet.piece;
            // The rest of the drawing stays where it is on the desk.
            old.at = old.at + (old.bounds().min - low);
        }
        // Sheets of new pieces, and of pieces that now need one of their own.
        let mut more: Vec<(i64, Sheet)> = new.into_iter().filter(|(k, _)| s.was(*k) == 0 || merged.contains(&s.was(*k))).collect();
        more.sort_by_key(|m| m.0);
        for (from, sheet) in more {
            let id = self.add_sheet(&sheet.name);
            let objects = sheet.objects.into_iter().map(|o| Object { id: self.new_id(), layer: layers.get(&o.layer).copied().unwrap_or(first), ..o }).collect();
            if let Some(s) = self.sheet_mut(id) {
                (s.from, s.piece, s.objects) = (Some(from), sheet.piece, objects);
            }
        }
        if let (Some(old), Some(fresh)) = (&mut self.source, fresh.source) {
            old.bytes = Arc::clone(&fresh.bytes);
            old.not_understood = fresh.not_understood;
        }
        Ok(s)
    }

    /// Finds the records behind the sheets of a file saved by Modaros 0.1, which did not note them.
    pub fn relink(&mut self) {
        if !self.is_model() || self.sheets.iter().any(|s| s.from.is_some()) {
            return;
        }
        let Some(fresh) = self.source.as_ref().and_then(|s| import::read(s.bytes.to_vec(), "").ok()) else { return };
        let plain = |s: &Sheet| {
            let mut s = s.clone();
            s.detach();
            s.objects.into_iter().map(|o| o.shape).collect::<Vec<_>>()
        };
        let mut left = fresh.sheets;
        for s in &mut self.sheets {
            let Some(k) = left.iter().position(|q| plain(q) == plain(s)) else { continue };
            let q = left.remove(k);
            s.from = q.from;
            for (o, n) in s.objects.iter_mut().zip(q.objects) {
                o.rec = n.rec;
                o.shape = n.shape;
            }
        }
    }

    /// Works the outlines of the pieces out again; they are not saved with the pattern.
    pub fn read_pieces(&mut self) {
        if !self.is_model() {
            return;
        }
        let Some(fresh) = self.source.as_ref().and_then(|s| import::read(s.bytes.to_vec(), "").ok()) else { return };
        let mut by: HashMap<i64, PieceLine> = fresh.sheets.into_iter().filter_map(|s| Some((s.from?, s.piece?))).collect();
        for s in &mut self.sheets {
            s.piece = s.from.and_then(|k| by.remove(&k));
        }
    }

    /// Where a picked point is on its sheet. `None` when it is no longer there.
    pub fn position(&self, p: Picked) -> Option<Pt> {
        let s = self.sheet(p.sheet)?;
        match p.at {
            At::Own { object, index } => s.objects.iter().find(|o| o.id == object)?.shape.points().get(index).copied(),
            At::Rec(k) => s.objects.iter().find_map(|o| match &o.shape {
                Shape::Line { pts, .. } => pts.iter().find(|q| q.rec == Some(k)).map(|q| q.at),
                Shape::Point(q) if o.rec == Some(k) => Some(*q),
                _ => None,
            }),
        }
    }

    /// The point nearest to `at` (in the sheet's own measures) within `reach` mm.
    pub fn point_near(&self, sheet: Id, at: Pt, reach: f64) -> Option<Picked> {
        let s = self.sheet(sheet)?;
        let mut best: Option<(f64, At)> = None;
        let mut offer = |q: Pt, what: At| {
            let d = q.dist(at);
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, what));
            }
        };
        for o in s.objects.iter().filter(|o| self.layers.iter().any(|l| l.id == o.layer && l.visible)) {
            match (&o.shape, s.from) {
                (Shape::Line { pts, .. }, Some(_)) => pts.iter().for_each(|q| q.rec.into_iter().for_each(|k| offer(q.at, At::Rec(k)))),
                (Shape::Point(q), Some(_)) => o.rec.into_iter().for_each(|k| offer(*q, At::Rec(k))),
                (_, Some(_)) => {}
                (shape, None) => shape.points().iter().enumerate().for_each(|(index, q)| offer(*q, At::Own { object: o.id, index })),
            }
        }
        best.map(|(_, at)| Picked { sheet, at })
    }

    /// Bytes of the model and the record behind a picked point.
    pub fn record(&self, p: Picked) -> Result<(Arc<Vec<u8>>, i64), String> {
        match (p.at, &self.source) {
            (At::Rec(k), Some(s)) if self.is_model() => Ok((s.bytes.clone(), k)),
            _ => Err("Only sheets of an opened model have sizes".into()),
        }
    }

    /// Gives a point the moves, and returns the point: new records push later ones along, so it may
    /// have a new number.
    pub fn set_grading(&mut self, p: Picked, axis: &Axis, moves: &[Move]) -> Result<Picked, String> {
        let (_, k) = self.record(p)?;
        let s = self.edit_records(|s| grade::set_rule(s, k, axis, moves))?;
        let k = s.now(k).ok_or("The point is gone")?;
        Ok(Picked { at: At::Rec(k), ..p })
    }

    pub fn move_point(&mut self, p: Picked, by: Pt) -> Result<(), String> {
        if !by.x.is_finite() || !by.y.is_finite() {
            return Err("That is not a distance".into());
        }
        match p.at {
            At::Rec(k) => self.edit_model(|s| {
                if let Some(why) = why_fixed(s, k) {
                    return Err(why.into());
                }
                for (f, d) in [("x", by.x), ("y", by.y)] {
                    let v = s.float(k, f).ok_or("This point has no position")?;
                    if d != 0.0 {
                        s.set_float(k, f, v + d)?;
                    }
                }
                Ok(())
            }),
            At::Own { object, index } => {
                let s = self.sheet_mut(p.sheet).ok_or("The sheet is gone")?;
                let low = s.bounds().min;
                let o = s.objects.iter_mut().find(|o| o.id == object).ok_or("The point is gone")?;
                let q = match (&mut o.shape, index) {
                    (Shape::Line { pts, .. }, n) => pts.get_mut(n).map(|q| &mut q.at),
                    (Shape::Point(q) | Shape::Notch { at: q, .. } | Shape::Text { at: q, .. }, 0) => Some(q),
                    (Shape::Grain { a, .. }, 0) => Some(a),
                    (Shape::Grain { b, .. }, 1) => Some(b),
                    _ => None,
                };
                let q = q.ok_or("The point is gone")?;
                *q = *q + by;
                s.at = s.at + (s.bounds().min - low);
                Ok(())
            }
        }
    }
}
