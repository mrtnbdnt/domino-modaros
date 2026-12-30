//! The pattern: sheets on a desk, the objects on them, layers, and undo.

use crate::geom::{BBox, Pt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type Id = u64;

/// Size shown for a sheet with nothing on it.
const EMPTY: f64 = 300.0;
/// Space around a sheet's contents, and between sheets when arranged.
pub const MARGIN: f64 = 20.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub sheets: Vec<Sheet>,
    pub layers: Vec<Layer>,
    pub current: Option<Id>,
    pub source: Option<Source>,
    /// Files whose sheets were inserted into this pattern.
    #[serde(default)]
    pub more_sources: Vec<Source>,
    next: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetKind {
    Model,
    Piece,
    Variant,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: Id,
    pub name: String,
    pub kind: SheetKind,
    /// Where the lower left corner of the sheet lies on the desk.
    pub at: Pt,
    pub objects: Vec<Object>,
    /// The record in the model file this sheet is drawn from. `None` for a sheet that stands on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<i64>,
    /// The piece on this sheet. It is worked out from the model and not saved.
    #[serde(skip)]
    pub piece: Option<PieceLine>,
}

/// The outline of a piece, side by side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PieceLine {
    pub sides: Vec<Vec<Pt>>,
    /// The outline with the seam allowance and with pleats open. Empty without any.
    pub cut: Vec<Vec<Pt>>,
    /// Width of the allowance at the start and end of each side.
    pub seams: Vec<(f64, f64)>,
    /// It has pleats. The cut line shows them open, and the sides closed.
    pub pleats: bool,
    /// Its record in the model file.
    pub rec: i64,
    /// How it lies on the cloth.
    pub lies: Lies,
}

/// The direction a piece has on the cloth, as set by its maker.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lies {
    /// Angle of the grain line on the sheet.
    pub grain: f64,
    /// Turned over, after the grain line has been laid flat.
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: Id,
    pub layer: Id,
    pub shape: Shape,
    /// Its record in the model file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rec: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Point(Pt),
    Line { pts: Vec<LinePt>, closed: bool },
    Notch { at: Pt, angle: f64, depth: f64 },
    Text { at: Pt, text: String },
    Grain { a: Pt, b: Pt },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinePt {
    pub at: Pt,
    /// Corner points are drawn sharp; the others lie on a curve.
    pub corner: bool,
    /// Its record in the model file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rec: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: Id,
    pub name: String,
    pub color: [u8; 3],
    pub visible: bool,
}

/// The file a pattern was imported from, kept whole so nothing in it is lost.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    #[serde(with = "crate::file::b64")]
    pub bytes: Arc<Vec<u8>>,
    pub not_understood: Vec<String>,
}

impl Shape {
    /// Whether every number in it is a real number.
    pub fn is_finite(&self) -> bool {
        let rest = match self {
            Shape::Notch { angle, depth, .. } => angle.is_finite() && depth.is_finite(),
            _ => true,
        };
        rest && self.points().iter().all(|p| p.x.is_finite() && p.y.is_finite())
    }

    pub fn points(&self) -> Vec<Pt> {
        match self {
            Shape::Point(p) | Shape::Notch { at: p, .. } | Shape::Text { at: p, .. } => vec![*p],
            Shape::Line { pts, .. } => pts.iter().map(|p| p.at).collect(),
            Shape::Grain { a, b } => vec![*a, *b],
        }
    }
}

impl Sheet {
    /// Extent of the contents in the sheet's own coordinates, with a margin.
    pub fn bounds(&self) -> BBox {
        let pts: Vec<Pt> = self.objects.iter().flat_map(|o| o.shape.points()).chain(self.piece.iter().flat_map(|p| p.cut.iter().flatten().copied())).collect();
        if pts.is_empty() {
            return BBox { min: Pt::new(0.0, 0.0), max: Pt::new(EMPTY, EMPTY) };
        }
        let b = BBox::of(&pts);
        BBox { min: Pt::new(b.min.x - MARGIN, b.min.y - MARGIN), max: Pt::new(b.max.x + MARGIN, b.max.y + MARGIN) }
    }

    /// The sheet's rectangle on the desk.
    pub fn placed(&self) -> BBox {
        let b = self.bounds();
        BBox { min: self.at, max: Pt::new(self.at.x + b.width(), self.at.y + b.height()) }
    }

    /// Cuts the ties with the model file, so the sheet keeps what it shows now.
    pub(crate) fn detach(&mut self) {
        self.from = None;
        self.piece = None;
        for o in &mut self.objects {
            o.rec = None;
            if let Shape::Line { pts, .. } = &mut o.shape {
                pts.iter_mut().for_each(|p| p.rec = None);
            }
        }
    }

    /// Position on this sheet of a place on the desk.
    pub fn from_desk(&self, p: Pt) -> Pt {
        p - self.at + self.bounds().min
    }

    /// Desk position of a point on this sheet.
    pub fn to_desk(&self, p: Pt) -> Pt {
        p - self.bounds().min + self.at
    }
}

impl Pattern {
    pub fn new(name: &str) -> Self {
        let layer = Layer { id: 1, name: "Base".into(), color: [235, 240, 248], visible: true };
        Pattern { name: name.into(), sheets: Vec::new(), layers: vec![layer], current: None, source: None, more_sources: Vec::new(), next: 2 }
    }

    pub fn new_id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }

    pub fn sheet(&self, id: Id) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.id == id)
    }

    pub fn sheet_mut(&mut self, id: Id) -> Option<&mut Sheet> {
        self.sheets.iter_mut().find(|s| s.id == id)
    }

    /// Right-hand end of everything on the desk.
    fn free_x(&self) -> f64 {
        self.sheets.iter().map(|s| s.placed().max.x + MARGIN).fold(0.0, f64::max)
    }

    pub fn add_sheet(&mut self, name: &str) -> Id {
        let id = self.new_id();
        let at = Pt::new(self.free_x(), 0.0);
        self.sheets.push(Sheet { id, name: name.into(), kind: SheetKind::Piece, at, objects: Vec::new(), from: None, piece: None });
        self.current = Some(id);
        id
    }

    pub fn add_object(&mut self, sheet: Id, shape: Shape) -> Option<Id> {
        let layer = self.layers.first()?.id;
        let id = self.new_id();
        self.sheet_mut(sheet)?.objects.push(Object { id, layer, shape, rec: None });
        Some(id)
    }

    pub fn copy_sheet(&mut self, id: Id) -> Option<Id> {
        let mut s = self.sheet(id)?.clone();
        s.id = self.new_id();
        s.detach();
        s.at = Pt::new(self.free_x(), s.at.y);
        for o in &mut s.objects {
            o.id = self.new_id();
        }
        let new = s.id;
        self.sheets.push(s);
        self.current = Some(new);
        Some(new)
    }

    pub fn delete_sheet(&mut self, id: Id) {
        let Some(k) = self.sheets.iter().position(|s| s.id == id) else { return };
        self.sheets.remove(k);
        if self.current == Some(id) {
            self.current = self.sheets.get(k).or(self.sheets.last()).map(|s| s.id);
        }
    }

    /// Makes the next (or previous) sheet current, going round at the ends.
    pub fn step_sheet(&mut self, by: i32) {
        if self.sheets.is_empty() {
            return;
        }
        let n = self.sheets.len() as i32;
        let k = self.sheets.iter().position(|s| Some(s.id) == self.current).map_or(0, |k| (k as i32 + by).rem_euclid(n));
        self.current = Some(self.sheets[k as usize].id);
    }

    /// Adds the sheets of another pattern to the right of what is here.
    pub fn insert(&mut self, o: Pattern) {
        let mut layers = std::collections::HashMap::new();
        for l in o.layers {
            let id = match self.layers.iter().find(|m| m.name == l.name) {
                Some(m) => m.id,
                None => {
                    let id = self.new_id();
                    self.layers.push(Layer { id, ..l.clone() });
                    id
                }
            };
            layers.insert(l.id, id);
        }
        let shift = self.free_x() - o.sheets.iter().map(|s| s.at.x).fold(f64::INFINITY, f64::min);
        for mut s in o.sheets {
            s.id = self.new_id();
            s.detach();
            s.at.x += shift;
            for k in &mut s.objects {
                k.id = self.new_id();
                k.layer = layers.get(&k.layer).copied().unwrap_or(k.layer);
            }
            self.current = Some(s.id);
            self.sheets.push(s);
        }
        self.more_sources.extend(o.source);
        self.more_sources.extend(o.more_sources);
    }

    /// Lays the sheets out in rows no wider than `width`, top row first.
    pub fn arrange(&mut self, width: f64) {
        let (mut x, mut y, mut row) = (0.0, 0.0, 0.0f64);
        for s in &mut self.sheets {
            let b = s.bounds();
            if x > 0.0 && x + b.width() > width {
                x = 0.0;
                y -= row + MARGIN;
                row = 0.0;
            }
            s.at = Pt::new(x, y - b.height());
            x += b.width() + MARGIN;
            row = row.max(b.height());
        }
    }
}

const STEPS: usize = 200;

/// The pattern with its undo and redo steps.
pub struct History {
    now: Arc<Pattern>,
    undo: Vec<(String, Arc<Pattern>)>,
    redo: Vec<(String, Arc<Pattern>)>,
    saved: Option<Arc<Pattern>>,
}

impl History {
    pub fn new(p: Pattern) -> Self {
        let now = Arc::new(p);
        History { saved: Some(now.clone()), now, undo: Vec::new(), redo: Vec::new() }
    }

    pub fn now(&self) -> &Pattern {
        &self.now
    }

    /// The pattern as it is now, to be looked at elsewhere.
    pub fn shared(&self) -> Arc<Pattern> {
        self.now.clone()
    }

    pub fn edit(&mut self, label: &str, f: impl FnOnce(&mut Pattern)) {
        let mut p = (*self.now).clone();
        f(&mut p);
        if p == *self.now {
            return;
        }
        self.undo.push((label.into(), std::mem::replace(&mut self.now, Arc::new(p))));
        self.redo.clear();
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
    }

    /// An edit that may be refused. Then nothing changes.
    pub fn try_edit<T>(&mut self, label: &str, f: impl FnOnce(&mut Pattern) -> Result<T, String>) -> Result<T, String> {
        let mut p = (*self.now).clone();
        let r = f(&mut p)?;
        self.edit(label, |q| *q = p);
        Ok(r)
    }

    pub fn undo(&mut self) -> Option<String> {
        let (label, p) = self.undo.pop()?;
        self.redo.push((label.clone(), std::mem::replace(&mut self.now, p)));
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let (label, p) = self.redo.pop()?;
        self.undo.push((label.clone(), std::mem::replace(&mut self.now, p)));
        Some(label)
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.now.clone());
    }

    /// Changes what is being looked at (the current sheet) without adding an undo step.
    pub fn look(&mut self, f: impl FnOnce(&mut Pattern)) {
        let clean = !self.dirty();
        f(Arc::make_mut(&mut self.now));
        if clean {
            self.saved = Some(self.now.clone());
        }
    }

    /// For a pattern that has never been saved in this form (an import or a recovered file).
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    pub fn dirty(&self) -> bool {
        self.saved.as_ref().is_none_or(|s| !Arc::ptr_eq(s, &self.now) && **s != *self.now)
    }
}
