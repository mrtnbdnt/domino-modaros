//! Marker document: piece definitions, the copies to cut, and where each copy sits.

use crate::dxf::RawPiece;
use crate::geom::{self, BBox, Pt};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PieceDef {
    pub name: String,
    pub size: String,
    /// Copies to cut per marker.
    pub quantity: u32,
    /// When true, every second copy is mirrored (left/right pair on a face-up spread).
    pub pairs: bool,
    /// Copies needed for one garment (used by complete duplication). 0 in old files = 1.
    #[serde(default)]
    pub per_garment: u32,
    /// Outline in mm, rotated so the grain line runs along +x, bounding box at (0, 0).
    pub outline: Vec<Pt>,
    /// Grain line ends in the same frame as `outline`.
    pub grain: Option<[Pt; 2]>,
    /// Half piece cut on the fold: on folded / tubular fabric it must lie against a fold edge.
    #[serde(default)]
    pub on_fold: bool,
    /// Point (in the outline's frame) that must sit on the stripe/check repeat.
    #[serde(default)]
    pub motif_point: Option<Pt>,
    /// Chart group name (empty = none).
    #[serde(default)]
    pub group: String,
}

impl PieceDef {
    pub fn from_raw(r: &RawPiece) -> PieceDef {
        let mut outline = r.outline.clone();
        let mut grain = r.grain;
        if let Some([a, b]) = r.grain {
            let d = b - a;
            if d.x.abs() + d.y.abs() > 1e-9 {
                let angle = -d.y.atan2(d.x);
                outline = geom::rotate(&outline, angle);
                let g = geom::rotate(&[a, b], angle);
                grain = Some([g[0], g[1]]);
            }
        }
        let bb = BBox::of(&outline);
        let outline = geom::translate(&outline, Pt::new(-bb.min.x, -bb.min.y));
        let grain = grain.map(|[a, b]| [a - bb.min, b - bb.min]);
        PieceDef {
            name: r.name.clone(),
            size: r.size.clone(),
            quantity: r.quantity,
            pairs: false,
            per_garment: r.quantity.max(1),
            outline,
            grain,
            on_fold: false,
            motif_point: None,
            group: String::new(),
        }
    }

    pub fn area(&self) -> f64 {
        geom::area(&self.outline)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Instance {
    pub def: usize,
    pub copy: u32,
    pub flipped: bool,
    /// Quarter turns (0..4).
    pub rot: u8,
    /// Fine rotation in degrees on top of the quarter turns (counter-clockwise).
    #[serde(default)]
    pub tilt: f64,
    /// Marriage: copies with the same number move together.
    #[serde(default)]
    pub married: Option<u32>,
    /// Position of the oriented bounding box's corner on the marker; `None` = still in the tray.
    pub pos: Option<Pt>,
    /// For markers opened from Diamino: the piece number (IBA INUM) this copy is in the `.PLX`.
    #[serde(default)]
    pub diamino: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotationRule {
    /// Grain must stay exactly as drawn (one-way fabric, nap, print direction).
    Fixed,
    /// 0° or 180° (normal two-way fabric).
    Half,
    /// Any quarter turn (no grain constraint, e.g. fusing, felt).
    Quarter,
}

impl RotationRule {
    pub fn turns(self) -> &'static [u8] {
        match self {
            RotationRule::Fixed => &[0],
            RotationRule::Half => &[0, 2],
            RotationRule::Quarter => &[0, 1, 2, 3],
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            RotationRule::Fixed => "Fixed (one-way)",
            RotationRule::Half => "0° / 180°",
            RotationRule::Quarter => "Every 90°",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Marker {
    pub format_version: u32,
    pub name: String,
    /// Usable fabric width in mm (the y extent of the marker).
    pub fabric_width: f64,
    /// Minimum spacing between pieces for auto nesting, in mm.
    pub gap: f64,
    pub rotation: RotationRule,
    /// Whether F (mirror) may be used freely on single pieces.
    pub allow_flip: bool,
    pub pieces: Vec<PieceDef>,
    pub instances: Vec<Instance>,
    /// How the fabric is spread.
    #[serde(default)]
    pub fabric: FabricType,
    /// Stripe / check repeat to match.
    #[serde(default)]
    pub motif: Option<Motif>,
    /// Picture of the fabric shown under the pieces.
    #[serde(default)]
    pub background: Option<Background>,
    /// Set when the marker was opened from Diamino, so it can be written back as a `.PLX`.
    #[serde(default)]
    pub diamino: Option<DiaminoLink>,
}

/// The Diamino marker file a marker came from (see `diamino.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiaminoLink {
    /// The original `.PLX` text; writing back changes only the placements in it.
    pub plx: String,
    /// Folder the `.PLX` was opened from. Diamino finds the models through its access paths,
    /// so writing back next to the original keeps them in reach.
    #[serde(default)]
    pub folder: String,
}

/// How the fabric is laid on the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FabricType {
    /// One ply face up (or several plies all face up).
    #[default]
    Open,
    /// Plies in face-to-face pairs: every placement cuts a left and a right.
    FaceToFace,
    /// Fabric folded along the near edge (y = 0): two layers, the fold is a cutting edge.
    Folded,
    /// Tubular knit: two layers joined along both edges.
    Tubular,
}

impl FabricType {
    pub const ALL: [FabricType; 4] = [FabricType::Open, FabricType::FaceToFace, FabricType::Folded, FabricType::Tubular];

    pub fn label(self) -> &'static str {
        match self {
            FabricType::Open => "Open",
            FabricType::FaceToFace => "Face to face",
            FabricType::Folded => "Folded",
            FabricType::Tubular => "Tubular",
        }
    }

    /// Pieces cut by one placement.
    pub fn plies(self) -> u32 {
        if self == FabricType::Open { 1 } else { 2 }
    }

    /// (near edge y = 0 is a fold, far edge y = width is a fold)
    pub fn folds(self) -> (bool, bool) {
        match self {
            FabricType::Folded => (true, false),
            FabricType::Tubular => (true, true),
            _ => (false, false),
        }
    }
}

/// Stripe / check repeat. A repeat of 0 leaves that direction free.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motif {
    /// Repeat along the marker length (vertical stripes), mm.
    pub repeat_x: f64,
    /// Repeat across the fabric width (horizontal stripes), mm.
    pub repeat_y: f64,
    /// A point where stripes cross.
    pub origin: Pt,
    /// Allowed mismatch, mm.
    pub tolerance: f64,
}

impl Motif {
    /// Nearest point of the repeat to `p`.
    pub fn snap(&self, p: Pt) -> Pt {
        let f = |v: f64, o: f64, r: f64| if r > 0.0 { o + ((v - o) / r).round() * r } else { v };
        Pt::new(f(p.x, self.origin.x, self.repeat_x), f(p.y, self.origin.y, self.repeat_y))
    }
}

/// Tiled picture of the fabric (print, lace, check) drawn under the pieces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Background {
    pub path: String,
    /// Size of one tile on the fabric, mm.
    pub tile_w: f64,
    pub tile_h: f64,
    pub origin: Pt,
    pub opacity: f32,
}

/// Outline used for a fusing block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockShape {
    Rectangle,
    Convex,
    Adjusted,
}

impl Default for Marker {
    fn default() -> Self {
        Marker {
            format_version: 1,
            name: "New marker".into(),
            fabric_width: 1500.0,
            gap: 2.0,
            rotation: RotationRule::Half,
            allow_flip: false,
            pieces: Vec::new(),
            instances: Vec::new(),
            fabric: FabricType::Open,
            motif: None,
            background: None,
            diamino: None,
        }
    }
}

impl Marker {
    pub fn add_pieces(&mut self, raw: &[RawPiece]) {
        for r in raw {
            self.pieces.push(PieceDef::from_raw(r));
            let d = self.pieces.len() - 1;
            self.sync_instances(d);
        }
    }

    /// Makes the copies of piece `d` match its quantity and pair setting.
    /// Copies already on the marker are kept where possible.
    pub fn sync_instances(&mut self, d: usize) {
        let qty = self.copies_needed(d);
        let pairs = self.pieces[d].pairs && self.fabric.plies() == 1;
        self.instances.retain(|i| i.def != d || i.copy < qty);
        for copy in 0..qty {
            let flipped = pairs && copy % 2 == 1;
            match self.instances.iter_mut().find(|i| i.def == d && i.copy == copy) {
                Some(inst) => inst.flipped = flipped,
                None => self.instances.push(Instance { def: d, copy, flipped, rot: 0, tilt: 0.0, married: None, pos: None, diamino: None }),
            }
        }
    }

    /// Placements needed for piece `d`: on two-ply lay-ups each placement cuts two pieces.
    pub fn copies_needed(&self, d: usize) -> u32 {
        let q = self.pieces[d].quantity;
        if self.fabric.plies() == 2 { q.div_ceil(2) } else { q }
    }

    /// Pieces actually cut for piece `d` (placed copies × plies).
    pub fn cut_count(&self, d: usize) -> u32 {
        self.instances.iter().filter(|x| x.def == d && x.pos.is_some()).count() as u32 * self.fabric.plies()
    }

    pub fn set_fabric(&mut self, f: FabricType) {
        self.fabric = f;
        for d in 0..self.pieces.len() {
            self.sync_instances(d);
        }
    }

    pub fn remove_piece(&mut self, d: usize) {
        self.pieces.remove(d);
        self.instances.retain(|i| i.def != d);
        for i in &mut self.instances {
            if i.def > d {
                i.def -= 1;
            }
        }
    }

    /// Outline of copy `i` in its current orientation, bounding box at (0, 0).
    pub fn shape(&self, i: usize) -> Vec<Pt> {
        let inst = &self.instances[i];
        geom::orient_tilt(&self.pieces[inst.def].outline, inst.rot, inst.flipped, inst.tilt)
    }

    /// Total rotation of copy `i` in degrees (quarter turns plus fine rotation).
    pub fn angle_deg(&self, i: usize) -> f64 {
        let inst = &self.instances[i];
        inst.rot as f64 * 90.0 + inst.tilt
    }

    /// Maps a point from piece `i`'s own frame onto the marker (None while it is in the chart).
    pub fn to_marker(&self, i: usize, p: Pt) -> Option<Pt> {
        let inst = &self.instances[i];
        let pos = inst.pos?;
        let def = &self.pieces[inst.def];
        Some(geom::orient_point_tilt(p, &def.outline, inst.rot, inst.flipped, inst.tilt) + pos)
    }

    pub fn placed_shape(&self, i: usize) -> Option<Vec<Pt>> {
        let pos = self.instances[i].pos?;
        Some(geom::translate(&self.shape(i), pos))
    }

    pub fn grain_on_marker(&self, i: usize) -> Option<[Pt; 2]> {
        let [a, b] = self.pieces[self.instances[i].def].grain?;
        Some([self.to_marker(i, a)?, self.to_marker(i, b)?])
    }

    /// Marker length in mm: from x = 0 to the right-most placed point.
    pub fn length(&self) -> f64 {
        (0..self.instances.len())
            .filter_map(|i| self.placed_shape(i))
            .map(|s| BBox::of(&s).max.x)
            .fold(0.0, f64::max)
    }

    pub fn placed_area(&self) -> f64 {
        self.instances
            .iter()
            .filter(|i| i.pos.is_some())
            .map(|i| self.pieces[i.def].area())
            .sum()
    }

    /// Fabric utilisation in percent.
    pub fn efficiency(&self) -> f64 {
        let used = self.length() * self.fabric_width;
        if used <= 0.0 {
            0.0
        } else {
            100.0 * self.placed_area() / used
        }
    }

    pub fn placed_count(&self) -> usize {
        self.instances.iter().filter(|i| i.pos.is_some()).count()
    }

    /// For each copy: true when it overlaps another piece or sticks out of the fabric.
    pub fn problems(&self) -> Vec<bool> {
        let shapes: Vec<Option<Vec<Pt>>> = (0..self.instances.len()).map(|i| self.placed_shape(i)).collect();
        let boxes: Vec<Option<BBox>> = shapes.iter().map(|s| s.as_ref().map(|s| BBox::of(s))).collect();
        let mut bad = vec![false; shapes.len()];
        const TOL: f64 = 0.01;
        for i in 0..shapes.len() {
            let (Some(si), Some(bi)) = (&shapes[i], &boxes[i]) else { continue };
            if bi.min.x < -TOL || bi.min.y < -TOL || bi.max.y > self.fabric_width + TOL {
                bad[i] = true;
            }
            for j in (i + 1)..shapes.len() {
                let (Some(sj), Some(bj)) = (&shapes[j], &boxes[j]) else { continue };
                if bi.overlaps(bj) && geom::overlap_beyond_tol(si, sj) {
                    bad[i] = true;
                    bad[j] = true;
                }
            }
        }
        bad
    }

    /// True if copy `i`, placed at `pos`, would overlap another piece or leave the fabric.
    pub fn collides_at(&self, i: usize, pos: Pt) -> bool {
        let s = geom::translate(&self.shape(i), pos);
        let b = BBox::of(&s);
        const TOL: f64 = 0.01;
        if b.min.x < -TOL || b.min.y < -TOL || b.max.y > self.fabric_width + TOL {
            return true;
        }
        (0..self.instances.len()).any(|j| {
            j != i
                && self.placed_shape(j).is_some_and(|o| BBox::of(&o).overlaps(&b) && geom::polygons_overlap(&s, &o))
        })
    }

    /// Adds one more copy of the piece that copy `i` belongs to. Returns the new copy's index.
    pub fn duplicate(&mut self, i: usize) -> usize {
        let d = self.instances[i].def;
        self.pieces[d].quantity += 1;
        self.sync_instances(d);
        self.instances.len() - 1
    }

    /// Adds one more garment in `size`: every piece of that size gets its per-garment quantity again.
    /// Returns how many copies were added.
    pub fn complete_duplication(&mut self, size: &str) -> usize {
        let before = self.instances.len();
        for d in 0..self.pieces.len() {
            if self.pieces[d].size == size {
                self.pieces[d].quantity += self.pieces[d].per_garment.max(1);
                self.sync_instances(d);
            }
        }
        self.instances.len() - before
    }

    /// True if the copies in `set`, all moved by `delta`, would overlap another piece or leave the fabric.
    pub fn collides_set(&self, set: &[usize], delta: Pt) -> bool {
        self.collides_set_except(set, delta, &[])
    }

    /// Pieces outside `set` that a member of `set` overlaps by a hairline (within `geom::OVERLAP_TOL`),
    /// as in markers made by Diamino, where touching pieces are rounded to 0.1 mm. Each comes with
    /// that overlap's depth, rounded up to 0.05 mm: a move may keep it but not make it deeper.
    fn hairline_neighbours(&self, set: &[usize]) -> Vec<(usize, f64)> {
        let mine: Vec<Vec<Pt>> = set.iter().filter_map(|&i| self.placed_shape(i)).collect();
        let mut out = Vec::new();
        for j in (0..self.instances.len()).filter(|j| !set.contains(j)) {
            let Some(o) = self.placed_shape(j) else { continue };
            let deepest = mine
                .iter()
                .filter(|s| geom::polygons_overlap(s, &o))
                .map(|s| (1..=6).map(|k| k as f64 * 0.05).find(|&d| !geom::overlap_beyond(s, &o, d)))
                .try_fold(0.0f64, |acc, d| d.map(|d| acc.max(d)));
            if let Some(d) = deepest.filter(|&d| d > 0.0) {
                out.push((j, d));
            }
        }
        out
    }

    /// Like `collides_set`, but pieces in `hairline` only count when the overlap grows beyond the tolerance.
    fn collides_set_except(&self, set: &[usize], delta: Pt, hairline: &[(usize, f64)]) -> bool {
        const TOL: f64 = 0.01;
        let moved: Vec<(Vec<Pt>, BBox)> = set
            .iter()
            .filter_map(|&i| self.placed_shape(i))
            .map(|s| {
                let s = geom::translate(&s, delta);
                let b = BBox::of(&s);
                (s, b)
            })
            .collect();
        for (s, b) in &moved {
            if b.min.x < -TOL || b.min.y < -TOL || b.max.y > self.fabric_width + TOL {
                return true;
            }
            for j in 0..self.instances.len() {
                if set.contains(&j) {
                    continue;
                }
                if let Some(o) = self.placed_shape(j) {
                    let hit = match hairline.iter().find(|h| h.0 == j) { Some(&(_, d)) => geom::overlap_beyond(s, &o, d), None => geom::polygons_overlap(s, &o) };
                    if BBox::of(&o).overlaps(b) && hit {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Slides the copies in `set` together in direction `dir` (a unit step) until they touch a
    /// neighbour or the fabric edge, then backs off by `gap` from neighbours. Returns the move.
    pub fn slide_set(&self, set: &[usize], dir: Pt, gap: f64) -> Option<Pt> {
        if set.iter().any(|&i| self.instances[i].pos.is_none()) {
            return None;
        }
        // Hairline overlaps the set starts with may stay; every new contact is exact.
        let hairline = self.hairline_neighbours(set);
        if self.collides_set_except(set, Pt::new(0.0, 0.0), &hairline) {
            return None;
        }
        let mut ok = Pt::new(0.0, 0.0);
        let max = self.length().max(self.fabric_width) + 5000.0;
        for step in [10.0, 1.0, 0.1] {
            let mut travelled = 0.0;
            loop {
                let cand = ok + Pt::new(dir.x * step, dir.y * step);
                if travelled > max || self.collides_set_except(set, cand, &hairline) {
                    break;
                }
                ok = cand;
                travelled += step;
            }
        }
        // Keep the gap from other pieces (not from the fabric edge).
        let probe = ok + Pt::new(dir.x * 0.2, dir.y * 0.2);
        let hit_edge = set.iter().filter_map(|&i| self.placed_shape(i)).any(|s| {
            let bb = BBox::of(&geom::translate(&s, probe));
            bb.min.x < 0.0 || bb.min.y < 0.0 || bb.max.y > self.fabric_width
        });
        if !hit_edge && gap > 0.0 {
            let back = ok - Pt::new(dir.x * gap, dir.y * gap);
            if !self.collides_set_except(set, back, &hairline) {
                ok = back;
            }
        }
        Some(ok)
    }

    /// Slides copy `i` alone (see `slide_set`). Returns its new position.
    pub fn slide(&self, i: usize, dir: Pt, gap: f64) -> Option<Pt> {
        let d = self.slide_set(&[i], dir, gap)?;
        Some(self.instances[i].pos? + d)
    }

    // ---------- marriage ----------

    /// Placed copies that move with copy `i` (itself included).
    pub fn members(&self, i: usize) -> Vec<usize> {
        match self.instances[i].married {
            Some(g) => (0..self.instances.len()).filter(|&j| self.instances[j].married == Some(g) && self.instances[j].pos.is_some()).collect(),
            None => vec![i],
        }
    }

    /// Marries the copies in `set` (and anything already married to them). Returns the group number.
    pub fn marry(&mut self, set: &[usize]) -> u32 {
        let g = self.instances.iter().filter_map(|x| x.married).max().unwrap_or(0) + 1;
        let old: Vec<u32> = set.iter().filter_map(|&i| self.instances[i].married).collect();
        for x in &mut self.instances {
            if x.married.is_some_and(|m| old.contains(&m)) {
                x.married = Some(g);
            }
        }
        for &i in set {
            self.instances[i].married = Some(g);
        }
        g
    }

    /// Separates the group that copy `i` belongs to.
    pub fn divorce(&mut self, i: usize) {
        if let Some(g) = self.instances[i].married {
            for x in &mut self.instances {
                if x.married == Some(g) {
                    x.married = None;
                }
            }
        }
    }

    // ---------- marker-wide edits ----------

    /// Slicing: moves every piece lying wholly beyond a line by `amount` (negative closes a gap).
    /// `across_length` = a vertical line at x = `at`; otherwise a horizontal line at y = `at`.
    pub fn insert_gap(&mut self, at: f64, amount: f64, across_length: bool) -> usize {
        let mut moved = 0;
        for i in 0..self.instances.len() {
            let Some(s) = self.placed_shape(i) else { continue };
            let b = BBox::of(&s);
            let beyond = if across_length { b.min.x >= at - 1e-6 } else { b.min.y >= at - 1e-6 };
            if beyond {
                let d = if across_length { Pt::new(amount, 0.0) } else { Pt::new(0.0, amount) };
                self.instances[i].pos = self.instances[i].pos.map(|p| p + d);
                moved += 1;
            }
        }
        moved
    }

    /// Re-creates placements for the copies of `old` on the new piece `new`, whose outline is
    /// `part` given in `old`'s frame. Placed copies keep the exact spot.
    fn transfer_copies(&mut self, old: usize, new: usize, part_in_old_frame: &[Pt]) {
        let copies: Vec<usize> = (0..self.instances.len()).filter(|&i| self.instances[i].def == old).collect();
        for (k, &i) in copies.iter().enumerate() {
            let src = self.instances[i].clone();
            let pos = src.pos.and_then(|_| {
                let mapped: Option<Vec<Pt>> = part_in_old_frame.iter().map(|&p| self.to_marker(i, p)).collect();
                mapped.map(|m| BBox::of(&m).min)
            });
            self.instances.push(Instance { def: new, copy: k as u32, pos, married: None, diamino: None, ..src });
        }
    }

    fn derived_piece(&self, d: usize, name: String, outline_in_old_frame: &[Pt]) -> PieceDef {
        let src = &self.pieces[d];
        let bb = BBox::of(outline_in_old_frame);
        let outline = geom::translate(outline_in_old_frame, Pt::new(-bb.min.x, -bb.min.y));
        let nb = BBox::of(&outline);
        let cy = src.grain.map(|[a, _]| a.y - bb.min.y).filter(|y| *y > nb.min.y && *y < nb.max.y).unwrap_or(nb.height() / 2.0);
        let grain = src.grain.map(|_| [Pt::new(nb.width() * 0.15, cy), Pt::new(nb.width() * 0.85, cy)]);
        let motif_point = src.motif_point.map(|p| p - bb.min).filter(|p| geom::point_in_polygon(*p, &outline));
        PieceDef { name, outline, grain, motif_point, on_fold: src.on_fold && bb.min.y.abs() < 1e-6, ..src.clone() }
    }

    /// Cuts piece `d` in two along a straight line, adding `seam` mm to each side of the cut.
    /// `across` = cut across the grain at x = `at` (in the piece's own frame), else along it at y = `at`.
    /// Placed copies stay where they were. Returns the two new piece indices.
    pub fn cut_piece(&mut self, d: usize, across: bool, at: f64, seam: f64) -> Result<(usize, usize), String> {
        let outline = self.pieces[d].outline.clone();
        let (lo, hi) = (at + seam, at - seam);
        let (a, b) = if across {
            (geom::clip_half_plane(&outline, Pt::new(lo, 0.0), Pt::new(lo, 1.0)), geom::clip_half_plane(&outline, Pt::new(hi, 1.0), Pt::new(hi, 0.0)))
        } else {
            (geom::clip_half_plane(&outline, Pt::new(1.0, lo), Pt::new(0.0, lo)), geom::clip_half_plane(&outline, Pt::new(0.0, hi), Pt::new(1.0, hi)))
        };
        let total = geom::area(&outline);
        if a.len() < 3 || b.len() < 3 || geom::area(&a) < total * 0.02 || geom::area(&b) < total * 0.02 {
            return Err("The cut line must cross the piece, leaving two real parts.".into());
        }
        let name = self.pieces[d].name.clone();
        let pa = self.derived_piece(d, format!("{name} 1/2"), &a);
        let pb = self.derived_piece(d, format!("{name} 2/2"), &b);
        self.pieces.push(pa);
        let ia = self.pieces.len() - 1;
        self.transfer_copies(d, ia, &a);
        self.pieces.push(pb);
        let ib = self.pieces.len() - 1;
        self.transfer_copies(d, ib, &b);
        self.remove_piece(d);
        Ok((ia - 1, ib - 1))
    }

    /// Fusing block for piece `d`: the outline grown for shrinkage (percent along / across the
    /// grain) and a margin. With `replace` the piece itself becomes its block (placements keep
    /// their centre); otherwise a new "… BLOCK" piece is added to the chart. Returns its index.
    pub fn fuse_block(&mut self, d: usize, shape: BlockShape, margin: f64, shrink_x: f64, shrink_y: f64, replace: bool) -> Result<usize, String> {
        let grown = geom::scale(&self.pieces[d].outline, 1.0 + shrink_x / 100.0, 1.0 + shrink_y / 100.0);
        let block = match shape {
            BlockShape::Rectangle => {
                let b = BBox::of(&grown);
                vec![
                    Pt::new(b.min.x - margin, b.min.y - margin),
                    Pt::new(b.max.x + margin, b.min.y - margin),
                    Pt::new(b.max.x + margin, b.max.y + margin),
                    Pt::new(b.min.x - margin, b.max.y + margin),
                ]
            }
            BlockShape::Convex => geom::offset(&geom::convex_hull(&grown), margin),
            BlockShape::Adjusted => {
                let o = geom::offset(&grown, margin);
                if geom::self_intersects(&o) {
                    return Err("The adjusted outline crosses itself in a deep notch. Use the convex or rectangle block.".into());
                }
                o
            }
        };
        let bb = BBox::of(&block);
        let src = self.pieces[d].clone();
        let outline = geom::translate(&block, Pt::new(-bb.min.x, -bb.min.y));
        let shift = |p: Pt| Pt::new(p.x * (1.0 + shrink_x / 100.0) - bb.min.x, p.y * (1.0 + shrink_y / 100.0) - bb.min.y);
        let piece = PieceDef {
            name: format!("{} BLOCK", src.name),
            outline,
            grain: src.grain.map(|[a, b]| [shift(a), shift(b)]),
            motif_point: src.motif_point.map(shift),
            on_fold: false,
            ..src.clone()
        };
        if replace {
            let centres: Vec<(usize, Pt)> = (0..self.instances.len())
                .filter(|&i| self.instances[i].def == d)
                .filter_map(|i| self.placed_shape(i).map(|s| {
                    let b = BBox::of(&s);
                    (i, Pt::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0))
                }))
                .collect();
            self.pieces[d] = piece;
            for (i, c) in centres {
                let b = BBox::of(&self.shape(i));
                self.instances[i].pos = Some(Pt::new(c.x - b.width() / 2.0, c.y - b.height() / 2.0));
            }
            Ok(d)
        } else {
            self.pieces.push(piece);
            let n = self.pieces.len() - 1;
            self.sync_instances(n);
            Ok(n)
        }
    }

    /// Size analogy: every copy of a piece in size `from` becomes the same piece in size `to`,
    /// centred where it was. Returns (copies changed, piece names with no `to` size).
    #[allow(clippy::needless_range_loop)] // `d` indexes both `self.pieces` and `map`
    pub fn size_analogy(&mut self, from: &str, to: &str) -> (usize, Vec<String>) {
        let mut map: Vec<Option<usize>> = vec![None; self.pieces.len()];
        let mut missing = Vec::new();
        for d in 0..self.pieces.len() {
            if self.pieces[d].size == from {
                match (0..self.pieces.len()).find(|&e| self.pieces[e].size == to && self.pieces[e].name == self.pieces[d].name) {
                    Some(e) => map[d] = Some(e),
                    None => missing.push(self.pieces[d].name.clone()),
                }
            }
        }
        let mut changed = 0;
        for i in 0..self.instances.len() {
            let Some(e) = map[self.instances[i].def] else { continue };
            let centre = self.placed_shape(i).map(|s| {
                let b = BBox::of(&s);
                Pt::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0)
            });
            self.instances[i].def = e;
            if let Some(c) = centre {
                let b = BBox::of(&self.shape(i));
                self.instances[i].pos = Some(Pt::new(c.x - b.width() / 2.0, c.y - b.height() / 2.0));
            }
            changed += 1;
        }
        // Quantities follow the copies; renumber copies per piece.
        let plies = self.fabric.plies();
        for d in 0..self.pieces.len() {
            let mut k = 0;
            for x in self.instances.iter_mut().filter(|x| x.def == d) {
                x.copy = k;
                k += 1;
            }
            if map[d].is_some() || self.instances.iter().any(|x| x.def == d) {
                self.pieces[d].quantity = k * plies;
            }
        }
        (changed, missing)
    }

    /// Returns overlapping or off-fabric pieces to the chart (after an analogy or width change).
    pub fn reject_problems(&mut self) -> usize {
        let bad = self.problems();
        let mut n = 0;
        for (i, b) in bad.into_iter().enumerate() {
            if b {
                self.instances[i].pos = None;
                n += 1;
            }
        }
        n
    }

    /// Adds `other` after the end of this marker (optionally turned 180° as a whole).
    pub fn append_marker(&mut self, other: &Marker, turn180: bool) {
        let x0 = if self.placed_count() > 0 { self.length() + self.gap } else { 0.0 };
        let base = self.pieces.len();
        let group_base = self.instances.iter().filter_map(|x| x.married).max().unwrap_or(0);
        self.pieces.extend(other.pieces.iter().cloned());
        let (ol, ow) = (other.length(), other.fabric_width);
        for (i, x) in other.instances.iter().enumerate() {
            let mut y = x.clone();
            y.def += base;
            y.married = x.married.map(|m| m + group_base);
            if let Some(s) = other.placed_shape(i) {
                let b = BBox::of(&s);
                y.pos = Some(if turn180 {
                    y.rot = (y.rot + 2) % 4;
                    Pt::new(x0 + ol - b.max.x, ow - b.max.y)
                } else {
                    Pt::new(x0 + b.min.x, b.min.y)
                });
            }
            self.instances.push(y);
        }
    }

    // ---------- rules: fold and motif ----------

    /// Problems that are not overlaps: a cut-on-fold piece off the fold, or a motif mismatch.
    pub fn rule_problems(&self) -> Vec<Option<String>> {
        let (near, far) = self.fabric.folds();
        (0..self.instances.len())
            .map(|i| {
                let s = self.placed_shape(i)?;
                let def = &self.pieces[self.instances[i].def];
                if def.on_fold {
                    if !near && !far {
                        return Some("half piece (cut on fold) on open fabric".into());
                    }
                    let b = BBox::of(&s);
                    let on = (near && b.min.y <= 0.5) || (far && b.max.y >= self.fabric_width - 0.5);
                    if !on {
                        return Some("must lie against the fold".into());
                    }
                }
                if let (Some(m), Some(mp)) = (&self.motif, def.motif_point) {
                    let p = self.to_marker(i, mp)?;
                    let err = m.snap(p).dist(p);
                    if err > m.tolerance {
                        return Some(format!("motif off by {err:.1} mm"));
                    }
                }
                None
            })
            .collect()
    }

    /// Moves copy `i` (with its marriage) so its motif point sits on the repeat, trying the nearest
    /// free repeat positions. Returns false if no free position was found nearby.
    pub fn snap_to_motif(&mut self, i: usize) -> bool {
        let (Some(m), Some(mp)) = (self.motif.clone(), self.pieces[self.instances[i].def].motif_point) else { return true };
        let Some(p) = self.to_marker(i, mp) else { return false };
        let base = m.snap(p) - p;
        let set = self.members(i);
        let (rx, ry) = (if m.repeat_x > 0.0 { m.repeat_x } else { 0.0 }, if m.repeat_y > 0.0 { m.repeat_y } else { 0.0 });
        let mut cands: Vec<Pt> = Vec::new();
        for kx in -2i32..=2 {
            for ky in -2i32..=2 {
                if (rx == 0.0 && kx != 0) || (ry == 0.0 && ky != 0) {
                    continue;
                }
                cands.push(base + Pt::new(kx as f64 * rx, ky as f64 * ry));
            }
        }
        cands.sort_by(|a, b| a.dist(Pt::new(0.0, 0.0)).partial_cmp(&b.dist(Pt::new(0.0, 0.0))).unwrap_or(std::cmp::Ordering::Equal));
        for d in cands {
            if !self.collides_set(&set, d) {
                for &j in &set {
                    self.instances[j].pos = self.instances[j].pos.map(|q| q + d);
                }
                return true;
            }
        }
        false
    }

    /// Index of the placed copy nearest to copy `i` (by bounding-box centre distance).
    pub fn nearest(&self, i: usize) -> Option<usize> {
        let c = |k: usize| self.placed_shape(k).map(|s| { let b = BBox::of(&s); Pt::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0) });
        let me = c(i)?;
        (0..self.instances.len())
            .filter(|&k| k != i)
            .filter_map(|k| c(k).map(|p| (k, p.dist(me))))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(k, _)| k)
    }

    /// Distinct sizes in the order they first appear.
    pub fn sizes(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &self.pieces {
            if !out.contains(&p.size) {
                out.push(p.size.clone());
            }
        }
        out
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("marker serializes")
    }

    pub fn from_json(s: &str) -> Result<Marker, String> {
        let m: Marker = serde_json::from_str(s).map_err(|e| format!("Not a Domino marker file: {e}"))?;
        if m.instances.iter().any(|i| i.def >= m.pieces.len()) {
            return Err("Marker file is damaged (copy refers to a missing piece).".into());
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn rect_piece(name: &str, w: f64, h: f64, qty: u32) -> RawPiece {
        RawPiece {
            name: name.into(),
            size: "M".into(),
            quantity: qty,
            outline: vec![Pt::new(0.0, 0.0), Pt::new(w, 0.0), Pt::new(w, h), Pt::new(0.0, h)],
            grain: None,
        }
    }

    #[test]
    fn quantity_and_pairs_make_copies() {
        let mut m = Marker::default();
        m.add_pieces(&[rect_piece("A", 100.0, 50.0, 2)]);
        assert_eq!(m.instances.len(), 2);
        m.pieces[0].pairs = true;
        m.pieces[0].quantity = 4;
        m.sync_instances(0);
        assert_eq!(m.instances.len(), 4);
        assert_eq!(m.instances.iter().filter(|i| i.flipped).count(), 2);
    }

    #[test]
    fn grain_line_is_aligned_to_marker_length() {
        let mut r = rect_piece("A", 100.0, 50.0, 1);
        r.grain = Some([Pt::new(10.0, 5.0), Pt::new(10.0, 45.0)]); // vertical grain
        let d = PieceDef::from_raw(&r);
        let bb = BBox::of(&d.outline);
        assert!((bb.width() - 50.0).abs() < 1e-6 && (bb.height() - 100.0).abs() < 1e-6);
    }

    #[test]
    fn length_efficiency_and_problems() {
        let mut m = Marker { fabric_width: 100.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 200.0, 100.0, 2)]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].pos = Some(Pt::new(200.0, 0.0));
        assert_eq!(m.length(), 400.0);
        assert!((m.efficiency() - 100.0).abs() < 1e-9);
        assert_eq!(m.problems(), vec![false, false]);
        m.instances[1].pos = Some(Pt::new(150.0, 0.0));
        assert_eq!(m.problems(), vec![true, true]);
    }

    #[test]
    fn duplicate_and_complete_duplication() {
        let mut m = Marker::default();
        m.add_pieces(&[rect_piece("A", 10.0, 10.0, 2), rect_piece("B", 10.0, 10.0, 1)]);
        assert_eq!(m.instances.len(), 3);
        let n = m.duplicate(0);
        assert_eq!(m.instances[n].def, 0);
        assert_eq!(m.pieces[0].quantity, 3);
        // One more garment of size M: A +2, B +1.
        assert_eq!(m.complete_duplication("M"), 3);
        assert_eq!(m.instances.len(), 7);
    }

    #[test]
    fn tilt_keeps_area_and_grain_follows() {
        let mut r = rect_piece("A", 100.0, 20.0, 1);
        r.grain = Some([Pt::new(10.0, 10.0), Pt::new(90.0, 10.0)]);
        let mut m = Marker { fabric_width: 500.0, ..Default::default() };
        m.add_pieces(&[r]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[0].tilt = 10.0;
        let s = m.placed_shape(0).unwrap();
        assert!((geom::area(&s) - 2000.0).abs() < 1e-6);
        let bb = BBox::of(&s);
        assert!(bb.min.x.abs() < 1e-9 && bb.min.y.abs() < 1e-9);
        let [a, b] = m.grain_on_marker(0).unwrap();
        let ang = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        assert!((ang - 10.0).abs() < 1e-6, "{ang}");
    }

    #[test]
    fn slide_stops_at_neighbour_with_gap() {
        let mut m = Marker { fabric_width: 100.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 50.0, 50.0, 2)]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].pos = Some(Pt::new(300.0, 0.0));
        let p = m.slide(1, Pt::new(-1.0, 0.0), 2.0).unwrap();
        assert!((p.x - 52.0).abs() < 0.2, "{p:?}");
        assert_eq!(m.nearest(1), Some(0));
    }

    #[test]
    fn hairline_overlap_from_diamino_is_not_a_problem_and_still_slides() {
        let mut m = Marker { fabric_width: 100.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 50.0, 50.0, 2)]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].pos = Some(Pt::new(49.9, 0.0)); // 0.1 mm into A, as Diamino rounds
        assert_eq!(m.problems(), vec![false, false]);
        // Sliding down the fabric keeps the old hairline but does not dig deeper.
        let p = m.slide(1, Pt::new(0.0, 1.0), 0.0).unwrap();
        assert!((p.y - 50.0).abs() < 0.2 && (p.x - 49.9).abs() < 1e-9, "{p:?}");
        // Sliding into A stops where it already is.
        let p = m.slide(1, Pt::new(-1.0, 0.0), 0.0).unwrap();
        assert!((p.x - 49.9).abs() < 0.2, "{p:?}");
        m.instances[1].pos = Some(Pt::new(49.0, 0.0)); // 1 mm: a real overlap
        assert_eq!(m.problems(), vec![true, true]);
    }

    #[test]
    fn two_ply_halves_placements_and_fold_rule() {
        let mut m = Marker { fabric_width: 300.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 100.0, 50.0, 4)]);
        assert_eq!(m.instances.len(), 4);
        m.set_fabric(FabricType::Folded);
        assert_eq!(m.instances.len(), 2);
        m.pieces[0].on_fold = true;
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].pos = Some(Pt::new(0.0, 100.0));
        let r = m.rule_problems();
        assert!(r[0].is_none() && r[1].is_some());
        assert_eq!(m.cut_count(0), 4);
        m.set_fabric(FabricType::Tubular);
        m.instances[1].pos = Some(Pt::new(0.0, 250.0));
        assert!(m.rule_problems().iter().all(|p| p.is_none()));
    }

    #[test]
    fn marriage_moves_together_and_slicing() {
        let mut m = Marker { fabric_width: 100.0, gap: 0.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 50.0, 40.0, 3)]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].pos = Some(Pt::new(200.0, 0.0));
        m.instances[2].pos = Some(Pt::new(200.0, 50.0));
        m.marry(&[1, 2]);
        assert_eq!(m.members(1), vec![1, 2]);
        let d = m.slide_set(&m.members(1), Pt::new(-1.0, 0.0), 0.0).unwrap();
        assert!((d.x + 150.0).abs() < 0.2, "{d:?}");
        m.divorce(2);
        assert_eq!(m.members(1), vec![1]);
        assert_eq!(m.insert_gap(100.0, 30.0, true), 2);
        assert_eq!(m.instances[1].pos.unwrap().x, 230.0);
    }

    #[test]
    fn cut_piece_keeps_area_and_place() {
        let mut m = Marker { fabric_width: 500.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 200.0, 50.0, 1)]);
        m.instances[0].pos = Some(Pt::new(10.0, 20.0));
        let (a, b) = m.cut_piece(0, true, 80.0, 0.0).unwrap();
        assert_eq!(m.pieces.len(), 2);
        assert!((m.pieces[a].area() - 4000.0).abs() < 1e-6 && (m.pieces[b].area() - 6000.0).abs() < 1e-6);
        assert_eq!(m.placed_count(), 2);
        assert!(m.problems().iter().all(|p| !p));
        assert!((m.length() - 210.0).abs() < 1e-6);
        // With seam allowance the parts grow by it on the cut side.
        let mut m2 = Marker::default();
        m2.add_pieces(&[rect_piece("A", 200.0, 50.0, 1)]);
        let (a, b) = m2.cut_piece(0, true, 80.0, 10.0).unwrap();
        assert!((BBox::of(&m2.pieces[a].outline).width() - 90.0).abs() < 1e-6);
        assert!((BBox::of(&m2.pieces[b].outline).width() - 130.0).abs() < 1e-6);
        assert!(m2.cut_piece(0, true, 500.0, 0.0).is_err());
    }

    #[test]
    fn fuse_block_and_size_analogy_and_append() {
        let mut m = Marker { fabric_width: 500.0, ..Default::default() };
        let mut small = rect_piece("A", 100.0, 50.0, 1);
        small.size = "S".into();
        m.add_pieces(&[small, rect_piece("A", 120.0, 60.0, 0)]);
        let n = m.fuse_block(0, BlockShape::Rectangle, 5.0, 2.0, 0.0, false).unwrap();
        let bb = BBox::of(&m.pieces[n].outline);
        assert!((bb.width() - 112.0).abs() < 1e-6 && (bb.height() - 60.0).abs() < 1e-6);
        m.remove_piece(n);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        let (changed, missing) = m.size_analogy("S", "M");
        assert_eq!((changed, missing.len()), (1, 0));
        assert_eq!(m.pieces[1].quantity, 1);
        assert!((m.length() - 110.0).abs() < 1e-6, "{}", m.length());
        // Bigger size centred on the old spot sticks out of the fabric: it goes back to the chart.
        assert_eq!(m.reject_problems(), 1);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        let other = m.clone();
        m.append_marker(&other, true);
        assert_eq!(m.placed_count(), 2);
        assert!(m.problems().iter().all(|p| !p));
    }

    #[test]
    fn motif_snapping() {
        let mut m = Marker { fabric_width: 500.0, ..Default::default() };
        m.add_pieces(&[rect_piece("A", 100.0, 50.0, 1)]);
        m.pieces[0].motif_point = Some(Pt::new(50.0, 25.0));
        m.motif = Some(Motif { repeat_x: 40.0, repeat_y: 0.0, origin: Pt::new(0.0, 0.0), tolerance: 0.5 });
        m.instances[0].pos = Some(Pt::new(13.0, 7.0));
        assert!(m.rule_problems()[0].is_some());
        assert!(m.snap_to_motif(0));
        assert!(m.rule_problems()[0].is_none());
        let x = m.to_marker(0, Pt::new(50.0, 25.0)).unwrap().x;
        assert!((x / 40.0 - (x / 40.0).round()).abs() < 1e-9);
    }

    #[test]
    fn json_roundtrip() {
        let mut m = Marker::default();
        m.add_pieces(&[rect_piece("A", 10.0, 10.0, 1)]);
        let back = Marker::from_json(&m.to_json()).unwrap();
        assert_eq!(back.pieces.len(), 1);
    }
}
