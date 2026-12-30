//! Automatic nesting: raster bottom-left fill.
//!
//! Pieces are rasterised onto a grid (default 4 mm cells), largest first. Each piece goes to the
//! left-most, then lowest, position where it fits in any allowed orientation. Rasterisation is
//! conservative (every cell the outline touches is occupied), so results never overlap.

use crate::geom::{BBox, Pt};
use crate::model::Marker;
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct NestOptions {
    /// Grid cell size in mm. Smaller = tighter markers but slower.
    pub resolution: f64,
    /// Keep pieces already on the marker and only nest the ones in the tray.
    pub keep_placed: bool,
    /// Which pieces go down first.
    pub order: Order,
}

/// Placement order for automatic nesting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Largest area first (the usual choice).
    Area,
    /// Longest (along the grain) first.
    Length,
    /// Widest (across the grain) first.
    Width,
}

impl Default for NestOptions {
    fn default() -> Self {
        NestOptions { resolution: 4.0, keep_placed: true, order: Order::Area }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NestReport {
    pub placed: usize,
    /// Copies that do not fit the fabric width in any allowed orientation.
    pub not_placed: Vec<usize>,
    pub millis: u128,
}

#[derive(Clone, Debug)]
struct Mask {
    w: usize,
    h: usize,
    rows: Vec<Vec<u64>>,
}

impl Mask {
    fn from_bools(cells: &[Vec<bool>], w: usize) -> Mask {
        let words = w.div_ceil(64).max(1);
        let rows = cells
            .iter()
            .map(|r| {
                let mut v = vec![0u64; words];
                for (c, &on) in r.iter().enumerate() {
                    if on {
                        v[c / 64] |= 1 << (c % 64);
                    }
                }
                v
            })
            .collect();
        Mask { w, h: cells.len(), rows }
    }
}

/// Conservative rasterisation of a polygon whose bounding box starts at (0, 0).
fn rasterize(poly: &[Pt], res: f64) -> (Vec<Vec<bool>>, usize, usize) {
    let bb = BBox::of(poly);
    let w = ((bb.width() / res) - 1e-9).ceil().max(1.0) as usize;
    let h = ((bb.height() / res) - 1e-9).ceil().max(1.0) as usize;
    let mut cells = vec![vec![false; w]; h];
    let n = poly.len();
    // Interior: scanlines through cell centres.
    for (r, row) in cells.iter_mut().enumerate() {
        let y = (r as f64 + 0.5) * res;
        let mut xs = Vec::new();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            if (a.y > y) != (b.y > y) {
                xs.push(a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in xs.chunks(2) {
            if let [x0, x1] = pair {
                let c0 = (x0 / res).floor().max(0.0) as usize;
                let c1 = ((x1 / res).floor() as usize).min(w - 1);
                for cell in row.iter_mut().take(c1 + 1).skip(c0) {
                    *cell = true;
                }
            }
        }
    }
    // Boundary: every cell an edge passes through.
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let steps = ((a.dist(b) / (res / 4.0)).ceil() as usize).max(1);
        for s in 0..=steps {
            let t = s as f64 / steps as f64;
            let p = Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            let c = ((p.x / res).floor().max(0.0) as usize).min(w - 1);
            let r = ((p.y / res).floor().max(0.0) as usize).min(h - 1);
            cells[r][c] = true;
        }
    }
    (cells, w, h)
}

/// Grows occupied cells by `g` in every direction; the result's origin is shifted by (-g, -g).
fn dilate(cells: &[Vec<bool>], w: usize, h: usize, g: usize) -> Mask {
    if g == 0 {
        return Mask::from_bools(cells, w);
    }
    let (dw, dh) = (w + 2 * g, h + 2 * g);
    // Horizontal pass, then vertical pass.
    let mut horiz = vec![vec![false; dw]; h];
    for r in 0..h {
        for c in 0..w {
            if cells[r][c] {
                for cell in horiz[r].iter_mut().skip(c).take(2 * g + 1) {
                    *cell = true;
                }
            }
        }
    }
    let mut out = vec![vec![false; dw]; dh];
    for (r, hrow) in horiz.iter().enumerate() {
        for (c, &on) in hrow.iter().enumerate() {
            if on {
                for row in out.iter_mut().skip(r).take(2 * g + 1) {
                    row[c] = true;
                }
            }
        }
    }
    Mask::from_bools(&out, dw)
}

struct Grid {
    rows: Vec<Vec<u64>>,
    /// Empty border so dilated masks never index below zero.
    pad: usize,
    /// Fabric width in cells.
    height: usize,
    /// Marker length capacity in cells.
    length: usize,
}

impl Grid {
    fn new(height: usize, length: usize, pad: usize) -> Grid {
        let words = (length + 2 * pad + 128).div_ceil(64);
        Grid { rows: vec![vec![0; words]; height + 2 * pad], pad, height, length }
    }

    fn fits(&self, m: &Mask, x0: usize, y0: usize) -> bool {
        for (r, mrow) in m.rows.iter().enumerate() {
            let grow = &self.rows[y0 + r];
            for (k, &word) in mrow.iter().enumerate() {
                if word == 0 {
                    continue;
                }
                let start = x0 + 64 * k;
                let (wi, sh) = (start / 64, start % 64);
                if grow[wi] & (word << sh) != 0 {
                    return false;
                }
                if sh > 0 && grow[wi + 1] & (word >> (64 - sh)) != 0 {
                    return false;
                }
            }
        }
        true
    }

    fn set(&mut self, m: &Mask, x0: usize, y0: usize) {
        for (r, mrow) in m.rows.iter().enumerate() {
            let grow = &mut self.rows[y0 + r];
            for (k, &word) in mrow.iter().enumerate() {
                let start = x0 + 64 * k;
                let (wi, sh) = (start / 64, start % 64);
                grow[wi] |= word << sh;
                if sh > 0 {
                    grow[wi + 1] |= word >> (64 - sh);
                }
            }
        }
    }

    /// Left-most, then lowest, position for a piece. Returns fabric cell coordinates.
    /// Left-most, then lowest free spot. `edges` limits rows to the near (y = 0) and/or far edge.
    fn find(&self, core: &Mask, dil: &Mask, g: usize, edges: Option<(bool, bool)>) -> Option<(usize, usize)> {
        if core.h > self.height {
            return None;
        }
        let last = self.height - core.h;
        let rows: Vec<usize> = match edges {
            None => (0..=last).collect(),
            Some((near, far)) => {
                let mut r = Vec::new();
                if near {
                    r.push(0);
                }
                if far && last > 0 {
                    r.push(last);
                }
                r
            }
        };
        for px in 0..self.length.saturating_sub(core.w) {
            for &py in &rows {
                if self.fits(dil, self.pad + px - g, self.pad + py - g) {
                    return Some((px, py));
                }
            }
        }
        None
    }
}

struct Candidate {
    turns: u8,
    core: Mask,
    dil: Mask,
}

pub fn auto_nest(marker: &mut Marker, opts: NestOptions) -> NestReport {
    let started = Instant::now();
    let res = opts.resolution.max(0.5);
    let g = (marker.gap.max(0.0) / res).ceil() as usize;
    let height = ((marker.fabric_width / res) + 1e-9).floor() as usize;

    if !opts.keep_placed {
        for i in &mut marker.instances {
            i.pos = None;
        }
    }
    // Pieces with a motif point go first, exactly on the stripe/check repeat.
    let mut report = NestReport::default();
    if marker.motif.is_some() {
        let mut motif_todo: Vec<usize> = (0..marker.instances.len())
            .filter(|&i| marker.instances[i].pos.is_none() && marker.pieces[marker.instances[i].def].motif_point.is_some())
            .collect();
        motif_todo.sort_by(|&a, &b| {
            let (da, db) = (&marker.pieces[marker.instances[a].def], &marker.pieces[marker.instances[b].def]);
            db.area().partial_cmp(&da.area()).unwrap_or(std::cmp::Ordering::Equal)
        });
        for i in motif_todo {
            if place_on_motif(marker, i) {
                report.placed += 1;
            } else {
                report.not_placed.push(i);
            }
        }
    }
    let placed_before: Vec<usize> = (0..marker.instances.len()).filter(|&i| marker.instances[i].pos.is_some()).collect();
    let mut todo: Vec<usize> = (0..marker.instances.len()).filter(|&i| marker.instances[i].pos.is_none() && !report.not_placed.contains(&i)).collect();
    let key = |i: usize| {
        let d = &marker.pieces[marker.instances[i].def];
        match opts.order {
            Order::Area => d.area(),
            Order::Length => BBox::of(&d.outline).width(),
            Order::Width => BBox::of(&d.outline).height(),
        }
    };
    todo.sort_by(|&a, &b| key(b).partial_cmp(&key(a)).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(&b)));

    // Capacity: everything laid end to end, plus what is already placed.
    let mut cap_mm = marker.length();
    for &i in &todo {
        let bb = BBox::of(&marker.pieces[marker.instances[i].def].outline);
        cap_mm += bb.width().max(bb.height()) + marker.gap;
    }
    let length = (cap_mm / res).ceil() as usize + 2 * g + 8;
    let mut grid = Grid::new(height, length, g + 1);

    for &i in &placed_before {
        let shape = marker.shape(i);
        let (cells, w, h) = rasterize(&shape, res);
        let pos = marker.instances[i].pos.unwrap();
        let (px, py) = ((pos.x / res).floor().max(0.0) as usize, (pos.y / res).floor().max(0.0) as usize);
        // Pieces placed by hand may sit off-grid; mark one extra cell so we never overlap them.
        let m = dilate(&cells, w, h, 1);
        // Pieces sticking off the fabric are already flagged red in the editor; skip them here.
        if py + h <= height && px + w < length {
            grid.set(&m, grid.pad + px - 1, grid.pad + py - 1);
        }
    }

    let folds = marker.fabric.folds();
    for &i in &todo {
        let turns = marker.rotation.turns();
        let flipped = marker.instances[i].flipped;
        let def = &marker.pieces[marker.instances[i].def];
        let edges = (def.on_fold && (folds.0 || folds.1)).then_some(folds);
        let cands: Vec<Candidate> = turns
            .iter()
            .map(|&t| {
                let shape = crate::geom::orient(&def.outline, t, flipped);
                let (cells, w, h) = rasterize(&shape, res);
                Candidate { turns: t, core: Mask::from_bools(&cells, w), dil: dilate(&cells, w, h, g) }
            })
            .collect();

        let grid_ref = &grid;
        let found: Vec<Option<(usize, usize)>> = std::thread::scope(|s| {
            let handles: Vec<_> = cands.iter().map(|c| s.spawn(move || grid_ref.find(&c.core, &c.dil, g, edges))).collect();
            handles.into_iter().map(|h| h.join().unwrap_or(None)).collect()
        });

        let best = cands
            .iter()
            .zip(found)
            .filter_map(|(c, f)| f.map(|(px, py)| (c, px, py)))
            .min_by_key(|(c, px, py)| (px + c.core.w, *px, *py));

        match best {
            Some((c, px, py)) => {
                grid.set(&c.core, grid.pad + px, grid.pad + py);
                let inst = &mut marker.instances[i];
                inst.rot = c.turns;
                inst.tilt = 0.0;
                inst.pos = Some(Pt::new(px as f64 * res, py as f64 * res));
                // A fold piece on the far edge: close the sub-cell gap to the fold exactly.
                if edges.is_some() && py > 0 {
                    let h = BBox::of(&marker.shape(i)).height();
                    marker.instances[i].pos = Some(Pt::new(px as f64 * res, marker.fabric_width - h));
                }
                report.placed += 1;
            }
            None => report.not_placed.push(i),
        }
    }
    report.millis = started.elapsed().as_millis();
    report
}

/// Places copy `i` so its motif point lies on the repeat: scans repeat positions from the start
/// of the marker in every allowed orientation and keeps the one ending earliest.
fn place_on_motif(marker: &mut Marker, i: usize) -> bool {
    let Some(m) = marker.motif.clone() else { return false };
    let def = marker.instances[i].def;
    let Some(mp) = marker.pieces[def].motif_point else { return false };
    let gap = marker.gap;
    let (near, far) = marker.fabric.folds();
    let fold = marker.pieces[def].on_fold && (near || far);
    let limit = marker.length() + marker.pieces.iter().map(|p| BBox::of(&p.outline).width()).sum::<f64>() * 2.0 + 1000.0;
    let step = |r: f64| if r > 0.0 { r } else { 5.0 };
    let saved = marker.instances[i].clone();
    let mut best: Option<(f64, u8, Pt)> = None;
    for &t in marker.rotation.turns() {
        marker.instances[i].rot = t;
        marker.instances[i].tilt = 0.0;
        marker.instances[i].pos = Some(Pt::new(0.0, 0.0));
        let shape = marker.shape(i);
        let b = BBox::of(&shape);
        let q = marker.to_marker(i, mp).unwrap();
        let (sx, sy) = (step(m.repeat_x), step(m.repeat_y));
        // First repeat line at or after the piece's motif offset.
        let x_start = if m.repeat_x > 0.0 { m.origin.x + ((q.x - m.origin.x) / sx).ceil() * sx } else { q.x };
        let y_start = if m.repeat_y > 0.0 { m.origin.y + ((q.y - m.origin.y) / sy).ceil() * sy } else { q.y };
        let mut x = x_start;
        'scan: while x - q.x + b.width() < limit {
            if let Some((end, _, _)) = best {
                if x - q.x + b.width() >= end {
                    break;
                }
            }
            let mut y = y_start;
            while y - q.y + b.height() <= marker.fabric_width + 1e-6 {
                let pos = Pt::new(x - q.x, y - q.y);
                let edge_ok = !fold || (near && pos.y.abs() < 0.5) || (far && (pos.y + b.height() - marker.fabric_width).abs() < 0.5);
                if edge_ok {
                    let free = !marker.collides_at(i, pos)
                        && (gap <= 0.0 || [Pt::new(gap, 0.0), Pt::new(-gap, 0.0), Pt::new(0.0, gap), Pt::new(0.0, -gap)].iter().all(|&d| {
                            let p2 = pos + d;
                            // Moving into the fabric edge is fine; only other pieces need the gap.
                            p2.x < 0.0 || p2.y < 0.0 || p2.y + b.height() > marker.fabric_width || !marker.collides_at(i, p2)
                        }));
                    if free {
                        let end = pos.x + b.width();
                        if best.is_none_or(|(e, _, _)| end < e) {
                            best = Some((end, t, pos));
                        }
                        break 'scan;
                    }
                }
                y += sy;
            }
            x += sx;
        }
    }
    match best {
        Some((_, t, pos)) => {
            let inst = &mut marker.instances[i];
            inst.rot = t;
            inst.tilt = 0.0;
            inst.pos = Some(pos);
            true
        }
        None => {
            marker.instances[i] = saved;
            false
        }
    }
}

/// Tries several placement orders and grid sizes and keeps the shortest complete marker.
/// `budget_ms` limits the total time (at least one try always runs).
pub fn optimize(marker: &mut Marker, opts: NestOptions, budget_ms: u128) -> NestReport {
    let started = Instant::now();
    let mut best: Option<(Marker, NestReport)> = None;
    let fine = (opts.resolution * 0.75).max(1.0);
    'tries: for res in [opts.resolution, fine] {
        for order in [Order::Area, Order::Length, Order::Width] {
            if best.is_some() && started.elapsed().as_millis() > budget_ms {
                break 'tries;
            }
            let mut m = marker.clone();
            let r = auto_nest(&mut m, NestOptions { resolution: res, order, ..opts });
            compact(&mut m, 1);
            let better = match &best {
                None => true,
                Some((bm, br)) => (r.not_placed.len(), m.length()) < (br.not_placed.len(), bm.length() - 1e-6),
            };
            if better {
                best = Some((m, r));
            }
        }
    }
    let (m, mut r) = best.expect("at least one try");
    *marker = m;
    r.millis = started.elapsed().as_millis();
    r
}

/// "Shaker": pushes every placed piece towards the start of the marker, then towards the
/// nearer fabric edge, for `passes` rounds. Never creates overlaps. Returns how many moves were made.
pub fn compact(marker: &mut Marker, passes: usize) -> usize {
    compact_where(marker, passes, &|_, _| true)
}

/// The shaker for some pieces only: those `pick` accepts (by copy index and current outline box)
/// before anything moves. The rest stay where they are.
pub fn compact_where(marker: &mut Marker, passes: usize, pick: &dyn Fn(usize, &BBox) -> bool) -> usize {
    let chosen: Vec<bool> = (0..marker.instances.len()).map(|i| marker.placed_shape(i).is_some_and(|s| pick(i, &BBox::of(&s)))).collect();
    let mut moves = 0;
    for _ in 0..passes {
        let mut order: Vec<usize> = (0..marker.instances.len()).filter(|&i| chosen[i]).collect();
        order.sort_by(|&a, &b| {
            let pa = marker.instances[a].pos.unwrap();
            let pb = marker.instances[b].pos.unwrap();
            pa.x.partial_cmp(&pb.x).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut moved_this_pass = false;
        for i in order {
            // Motif pieces are locked to the stripe repeat; married pieces move as a group elsewhere.
            if (marker.motif.is_some() && marker.pieces[marker.instances[i].def].motif_point.is_some()) || marker.instances[i].married.is_some() {
                continue;
            }
            let gap = marker.gap;
            let cy = {
                let b = BBox::of(&marker.placed_shape(i).unwrap());
                (b.min.y + b.max.y) / 2.0
            };
            let toward_edge = if cy < marker.fabric_width / 2.0 { Pt::new(0.0, -1.0) } else { Pt::new(0.0, 1.0) };
            for dir in [Pt::new(-1.0, 0.0), toward_edge, Pt::new(-1.0, 0.0)] {
                let before = marker.instances[i].pos.unwrap();
                if let Some(p) = marker.slide(i, dir, gap) {
                    if before.dist(p) > 0.05 {
                        marker.instances[i].pos = Some(p);
                        moves += 1;
                        moved_this_pass = true;
                    }
                }
            }
        }
        if !moved_this_pass {
            break;
        }
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::RawPiece;

    fn piece(name: &str, outline: Vec<Pt>, qty: u32) -> RawPiece {
        RawPiece { name: name.into(), size: "M".into(), quantity: qty, outline, grain: None }
    }

    fn rect(w: f64, h: f64) -> Vec<Pt> {
        vec![Pt::new(0.0, 0.0), Pt::new(w, 0.0), Pt::new(w, h), Pt::new(0.0, h)]
    }

    #[test]
    fn shaker_by_zone_leaves_other_pieces_alone() {
        let mut m = Marker { fabric_width: 1000.0, gap: 0.0, ..Default::default() };
        m.add_pieces(&[piece("A", rect(100.0, 1000.0), 3)]);
        for (i, x) in [50.0, 300.0, 700.0].into_iter().enumerate() {
            m.instances[i].pos = Some(Pt::new(x, 0.0));
        }
        assert!(compact_where(&mut m, 4, &|_, b| b.min.x >= 500.0) > 0);
        let xs: Vec<f64> = m.instances.iter().map(|x| x.pos.unwrap().x).collect();
        assert_eq!((xs[0], xs[1]), (50.0, 300.0));
        assert!((xs[2] - 400.0).abs() < 0.1, "{xs:?}");
        assert!(m.problems().iter().all(|p| !p));
    }

    #[test]
    fn nests_without_overlap_inside_width() {
        let mut m = Marker { fabric_width: 1000.0, gap: 2.0, ..Default::default() };
        let tri = vec![Pt::new(0.0, 0.0), Pt::new(400.0, 0.0), Pt::new(0.0, 300.0)];
        m.add_pieces(&[piece("A", rect(300.0, 200.0), 4), piece("B", tri, 6), piece("C", rect(120.0, 80.0), 5)]);
        let r = auto_nest(&mut m, NestOptions::default());
        assert_eq!(r.placed, 15);
        assert!(r.not_placed.is_empty());
        assert!(m.problems().iter().all(|b| !b), "no overlaps or pieces off the fabric");
        assert!(m.efficiency() > 50.0, "efficiency {}", m.efficiency());
    }

    #[test]
    fn too_wide_piece_is_reported() {
        let mut m = Marker { fabric_width: 100.0, rotation: crate::model::RotationRule::Fixed, ..Default::default() };
        m.add_pieces(&[piece("Big", rect(50.0, 300.0), 1)]);
        let r = auto_nest(&mut m, NestOptions::default());
        assert_eq!(r.not_placed.len(), 1);
    }

    #[test]
    fn keeps_hand_placed_pieces() {
        let mut m = Marker { fabric_width: 500.0, ..Default::default() };
        m.add_pieces(&[piece("A", rect(200.0, 200.0), 3)]);
        m.instances[0].pos = Some(Pt::new(13.0, 7.0));
        auto_nest(&mut m, NestOptions::default());
        assert_eq!(m.instances[0].pos, Some(Pt::new(13.0, 7.0)));
        assert!(m.problems().iter().all(|b| !b));
    }

    #[test]
    fn fold_pieces_go_on_the_fold_and_motif_pieces_on_the_repeat() {
        use crate::model::{FabricType, Motif};
        let mut m = Marker { fabric_width: 600.0, gap: 2.0, fabric: FabricType::Tubular, ..Default::default() };
        m.add_pieces(&[piece("F", rect(200.0, 100.0), 8), piece("P", rect(80.0, 60.0), 6)]);
        m.pieces[0].on_fold = true;
        m.sync_instances(0);
        m.sync_instances(1);
        assert_eq!(m.instances.len(), 7); // two plies: 4 + 3 placements
        let r = auto_nest(&mut m, NestOptions::default());
        assert!(r.not_placed.is_empty());
        assert!(m.problems().iter().all(|b| !b));
        assert!(m.rule_problems().iter().all(|p| p.is_none()), "{:?}", m.rule_problems());

        let mut s = Marker { fabric_width: 500.0, gap: 2.0, ..Default::default() };
        s.add_pieces(&[piece("S", rect(150.0, 90.0), 5), piece("N", rect(60.0, 40.0), 4)]);
        s.pieces[0].motif_point = Some(Pt::new(30.0, 20.0));
        s.motif = Some(Motif { repeat_x: 37.0, repeat_y: 23.0, origin: Pt::new(5.0, 3.0), tolerance: 0.5 });
        let r = auto_nest(&mut s, NestOptions::default());
        assert!(r.not_placed.is_empty(), "{:?}", r.not_placed);
        assert!(s.problems().iter().all(|b| !b));
        assert!(s.rule_problems().iter().all(|p| p.is_none()), "{:?}", s.rule_problems());
    }

    #[test]
    fn optimizer_is_never_worse_and_shaker_keeps_it_clean() {
        let mut m = Marker { fabric_width: 1000.0, gap: 2.0, ..Default::default() };
        let tri = vec![Pt::new(0.0, 0.0), Pt::new(400.0, 0.0), Pt::new(0.0, 300.0)];
        m.add_pieces(&[piece("A", rect(300.0, 200.0), 4), piece("B", tri, 6), piece("C", rect(120.0, 80.0), 5)]);
        let mut plain = m.clone();
        auto_nest(&mut plain, NestOptions::default());
        let r = optimize(&mut m, NestOptions::default(), 10_000);
        assert!(r.not_placed.is_empty());
        assert!(m.length() <= plain.length() + 1e-6, "{} > {}", m.length(), plain.length());
        assert!(m.problems().iter().all(|b| !b));

        // Shaker on a loose layout pulls pieces left without creating overlaps.
        let mut loose = Marker { fabric_width: 500.0, gap: 0.0, ..Default::default() };
        loose.add_pieces(&[piece("A", rect(100.0, 100.0), 2)]);
        loose.instances[0].pos = Some(Pt::new(300.0, 50.0));
        loose.instances[1].pos = Some(Pt::new(600.0, 300.0));
        assert!(compact(&mut loose, 3) > 0);
        assert!(loose.length() < 150.0, "{}", loose.length());
        assert!(loose.problems().iter().all(|b| !b));
    }
}
