//! Two-way bridge with Lectra Diamino through its own marker file (`.PLX`).
//!
//! Diamino cannot open a placed DXF/AAMA marker, but its `.PLX` marker file is text and holds every
//! placement. The piece shapes come from:
//! - **Diamino's model files** (`.MDL`, read by [`crate::mdl`]) next to the `.PLX`: [`import_models`].
//!   Nothing has to be done in Diamino, and pieces still in Diamino's chart (an order) work too.
//! - or, as a fallback, the DXF from Diamino's *Edit > Export as DXF* (placed pieces only): [`import`].
//!
//! **Domino → Diamino**: [`export`] writes the original `.PLX` back with Domino's placements; Diamino
//! takes the shapes from its own models, so it shows exactly the marker made in Domino.
//!
//! What the records mean (found by comparing Diamino's own files and DXF exports, Dec 2026):
//! - `IBA`: one line per piece copy (INUM, size variant VNUM, piece name INAM, ...). `IFLG = 7` marks a
//!   copy that is still in the chart.
//! - `IGEO`: the copy's placement. `IXOR, IYOR` = corner of its bounding box (1/10 mm, x along the
//!   marker, y across the fabric from the edge Diamino draws at the bottom), `IXDI, IYDI` = box size,
//!   `ISRF` = area in mm², `IGRS` = orientation code (below), `IGRF` = 1 when the code includes a
//!   rotation. `IFRS / IFRF` repeat `IGRS / IGRF`. Copies in the chart sit centred on (0, 0).
//! - Orientation code: bit 0 mirrors y, bit 1 mirrors x, bit 2 then turns 90° counter-clockwise.
//! - Every data line starts with the 1-based number of its header line, so record numbers differ between
//!   file versions (V6R2 writes version 108 with extra records); everything here goes by field name.

use crate::dxf::{self, Geo};
use crate::geom::{self, BBox, Pt};
use crate::model::{DiaminoLink, Instance, Marker, PieceDef, RotationRule};
use std::collections::HashMap;

// ---------- the PLX document ----------

/// A `.PLX` file kept line for line, so writing it back changes only the fields that were set.
#[derive(Clone, Debug)]
pub struct PlxDoc {
    lines: Vec<String>,
    /// Header lines: record kind followed by its field names.
    headers: Vec<Vec<String>>,
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'|' => {
                    out.push(b':');
                    i += 2;
                    continue;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                    continue;
                }
                _ if i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) => {
                    out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
                    i += 4;
                    continue;
                }
                _ => {}
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            ':' => out.push_str("\\|"),
            '\\' => out.push_str("\\\\"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c => {
                let mut buf = [0u8; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("\\{b:03o}"));
                }
            }
        }
    }
    out
}

impl PlxDoc {
    pub fn parse(text: &str) -> Result<PlxDoc, String> {
        let lines: Vec<String> = text.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
        if !crate::plx::looks_like_plx(text) {
            return Err("Not a Diamino marker file (.PLX).".into());
        }
        let mut headers = Vec::new();
        for l in &lines {
            let l = l.trim_end();
            if l.is_empty() || l.starts_with('#') || l == "EOF" {
                continue;
            }
            let first = l.split(':').next().unwrap_or("");
            if first.parse::<usize>().is_err() {
                headers.push(l.split(':').map(str::to_string).collect());
            }
        }
        if headers.is_empty() {
            return Err("The .PLX file has no record definitions.".into());
        }
        Ok(PlxDoc { lines, headers })
    }

    fn kind_number(&self, kind: &str) -> Option<usize> {
        self.headers.iter().position(|h| h[0] == kind).map(|k| k + 1)
    }

    fn field_index(&self, kind: &str, field: &str) -> Option<usize> {
        let h = self.headers.iter().find(|h| h[0] == kind)?;
        h.iter().skip(1).position(|f| f == field).map(|k| k + 1)
    }

    /// Line numbers of every record of `kind`, in file order.
    pub fn records(&self, kind: &str) -> Vec<usize> {
        let Some(n) = self.kind_number(kind) else { return Vec::new() };
        let tag = n.to_string();
        (1..self.lines.len()).filter(|&i| self.lines[i].split(':').next() == Some(tag.as_str())).collect()
    }

    /// A field of the record on line `line` (unescaped; empty when missing).
    pub fn get(&self, line: usize, kind: &str, field: &str) -> String {
        let Some(k) = self.field_index(kind, field) else { return String::new() };
        self.lines[line].trim_end().split(':').nth(k).map(unescape).unwrap_or_default()
    }

    pub fn get_i(&self, line: usize, kind: &str, field: &str) -> i64 {
        self.get(line, kind, field).trim().parse().unwrap_or(0)
    }

    /// Sets a field of the record on line `line`; fields this file version does not have are skipped.
    pub fn set(&mut self, line: usize, kind: &str, field: &str, value: &str) {
        let Some(k) = self.field_index(kind, field) else { return };
        let trailing_space = self.lines[line].ends_with(' ');
        let mut f: Vec<String> = self.lines[line].trim_end().split(':').map(str::to_string).collect();
        while f.len() <= k {
            f.push(String::new());
        }
        f[k] = escape(value);
        self.lines[line] = f.join(":") + if trailing_space { " " } else { "" };
    }

    pub fn set_i(&mut self, line: usize, kind: &str, field: &str, value: i64) {
        self.set(line, kind, field, &value.to_string());
    }

    /// The first record of `kind` by field value, e.g. the IGEO line whose INUM is 12.
    pub fn find(&self, kind: &str, field: &str, value: &str) -> Option<usize> {
        self.records(kind).into_iter().find(|&l| self.get(l, kind, field) == value)
    }

    pub fn to_text(&self) -> String {
        let mut s = self.lines.join("\n");
        s.push('\n');
        s
    }
}

// ---------- orientation ----------

/// A 2×2 integer matrix: (x, y) → (m[0][0]·x + m[0][1]·y, m[1][0]·x + m[1][1]·y).
type M2 = [[i64; 2]; 2];

fn mul(a: M2, b: M2) -> M2 {
    let mut c = [[0; 2]; 2];
    for (r, row) in c.iter_mut().enumerate() {
        for (k, cell) in row.iter_mut().enumerate() {
            *cell = a[r][0] * b[0][k] + a[r][1] * b[1][k];
        }
    }
    c
}

const MIRROR_Y: M2 = [[1, 0], [0, -1]];

/// The transform behind a Diamino orientation code (applied to the piece as stored in the model).
fn code_matrix(code: u8) -> M2 {
    let mut m: M2 = [[1, 0], [0, 1]];
    if code & 1 != 0 {
        m = mul(MIRROR_Y, m);
    }
    if code & 2 != 0 {
        m = mul([[-1, 0], [0, 1]], m);
    }
    if code & 4 != 0 {
        m = mul([[0, -1], [1, 0]], m);
    }
    m
}

/// Domino's own transform for (quarter turns, mirrored), read off `geom::turn` itself.
fn turn_matrix(rot: u8, flipped: bool) -> M2 {
    let a = geom::turn(Pt::new(1.0, 0.0), rot, flipped, 0.0);
    let b = geom::turn(Pt::new(0.0, 1.0), rot, flipped, 0.0);
    [[a.x.round() as i64, b.x.round() as i64], [a.y.round() as i64, b.y.round() as i64]]
}

/// Domino's y runs down the screen and Diamino's up, so Domino sees every piece mirrored in y:
/// a Diamino code `c` is the Domino turn equal to `MIRROR_Y · c · MIRROR_Y`.
pub fn code_to_turn(code: u8) -> (u8, bool) {
    let want = mul(mul(MIRROR_Y, code_matrix(code & 7)), MIRROR_Y);
    for rot in 0..4 {
        for flipped in [false, true] {
            if turn_matrix(rot, flipped) == want {
                return (rot, flipped);
            }
        }
    }
    unreachable!("all 8 orientations are covered")
}

pub fn turn_to_code(rot: u8, flipped: bool) -> u8 {
    (0..8).find(|&c| code_to_turn(c) == (rot % 4, flipped)).unwrap_or(0)
}

fn apply(m: M2, pts: &[Pt]) -> Vec<Pt> {
    pts.iter().map(|p| Pt::new(m[0][0] as f64 * p.x + m[0][1] as f64 * p.y, m[1][0] as f64 * p.x + m[1][1] as f64 * p.y)).collect()
}

/// Inverse of an orientation matrix (they are orthogonal, so the transpose).
fn inverse(m: M2) -> M2 {
    [[m[0][0], m[1][0]], [m[0][1], m[1][1]]]
}

// ---------- import ----------

/// The outline of every piece in a Diamino DXF export, in file units and marker position.
fn dxf_outlines(text: &str) -> Result<Vec<Vec<Pt>>, String> {
    let doc = dxf::parse(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for b in &doc.blocks {
        let mut pts: Vec<Pt> = Vec::new();
        for g in &b.items {
            if let Geo::Poly { layer, pts: p, .. } = g {
                if layer == "1" {
                    for &q in p {
                        if pts.last().is_none_or(|l| l.dist(q) > 1e-6) {
                            pts.push(q);
                        }
                    }
                }
            }
        }
        if pts.len() > 2 && pts[0].dist(*pts.last().unwrap()) < 1e-6 {
            pts.pop();
        }
        if pts.len() < 3 {
            continue;
        }
        // Blocks are placed with INSERTs (at 0,0 in Diamino's exports, but honour them anyway).
        let ins = doc.entities.iter().find_map(|g| match g {
            Geo::Insert { block, at, sx, sy, angle_deg } if *block == b.name => Some((*at, *sx, *sy, *angle_deg)),
            _ => None,
        });
        if let Some((at, sx, sy, ang)) = ins {
            let (s, c) = ang.to_radians().sin_cos();
            pts = pts
                .iter()
                .map(|p| {
                    let (x, y) = ((p.x - b.base.x) * sx, (p.y - b.base.y) * sy);
                    Pt::new(at.x + x * c - y * s, at.y + x * s + y * c)
                })
                .collect();
        }
        out.push(geom::clean(&pts));
    }
    if out.is_empty() {
        return Err("The DXF has no piece outlines (layer 1). Export it from Diamino with Edit > Export as DXF.".into());
    }
    Ok(out)
}

/// One piece copy as listed in the PLX.
struct Copy {
    inum: u32,
    vnum: String,
    name: String,
    placed: bool,
    code: u8,
    /// Bounding box corner and size, 1/10 mm, Diamino frame.
    xo: f64,
    yo: f64,
    xd: f64,
    yd: f64,
}

pub struct Imported {
    pub marker: Marker,
    pub warnings: Vec<String>,
}

/// Where the piece shapes come from.
pub enum Shapes<'a> {
    /// The DXF that Diamino's *Edit > Export as DXF* wrote for this marker (placed pieces only).
    Dxf(&'a str),
    /// Diamino's model files (`.MDL`), loaded by file name (e.g. `PANTALON.MDL`); `None` if missing.
    Models(&'a dyn Fn(&str) -> Option<Vec<u8>>),
}

/// Opens a Diamino marker: the `.PLX` with the DXF that Diamino exported from it.
pub fn import(plx_text: &str, dxf_text: &str) -> Result<Imported, String> {
    import_from(plx_text, Shapes::Dxf(dxf_text))
}

/// Opens a Diamino marker or order (`.PLX`) taking the shapes from Diamino's model files, so
/// nothing has to be exported in Diamino first. Pieces still in Diamino's chart work too.
pub fn import_models(plx_text: &str, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Imported, String> {
    import_from(plx_text, Shapes::Models(load))
}

/// Model files a `.PLX` needs, as (file name, alternative file name).
pub fn model_files(plx_text: &str) -> Result<Vec<(String, String)>, String> {
    let doc = PlxDoc::parse(plx_text)?;
    let mut out: Vec<(String, String)> = Vec::new();
    for l in doc.records("VMDL") {
        let vnum = doc.get(l, "VMDL", "VNUM");
        let art = doc.find("VART", "VNUM", &vnum);
        let ext = art.map(|a| doc.get(a, "VART", "VEXT")).filter(|e| !e.trim().is_empty()).unwrap_or_else(|| "MDL".into());
        let main = format!("{}.{}", doc.get(l, "VMDL", "VNMD").trim(), ext.trim());
        let alt = art.map(|a| format!("{}.{}", doc.get(a, "VART", "VGFN").trim(), ext.trim())).unwrap_or_default();
        if !out.iter().any(|(m, _)| *m == main) {
            out.push((main, alt));
        }
    }
    Ok(out)
}

/// Loads model files from `dir`, matching file names without regard to case (Diamino writes
/// `PANTALON.MDL`, Windows folders may hold `Pantalon.mdl`).
pub fn models_in(dir: &std::path::Path) -> impl Fn(&str) -> Option<Vec<u8>> + '_ {
    move |name: &str| {
        let direct = dir.join(name);
        if direct.is_file() {
            return std::fs::read(direct).ok();
        }
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
            .and_then(|e| std::fs::read(e.path()).ok())
    }
}

fn import_from(plx_text: &str, shapes: Shapes) -> Result<Imported, String> {
    let doc = PlxDoc::parse(plx_text)?;
    let mut warnings = Vec::new();
    let plc = doc.records("PLC").first().copied();
    let name = plc.map(|l| doc.get(l, "PLC", "PNAM")).unwrap_or_default();
    let lez = doc.records("LEZ").first().copied().ok_or("The .PLX has no fabric width (LEZ record).")?;
    let width = doc.get_i(lez, "LEZ", "LLEZ") as f64 / 10.0;
    if width <= 0.0 {
        return Err("The .PLX has no fabric width.".into());
    }
    let spacing = doc.records("PGEO").first().map(|&l| doc.get_i(l, "PGEO", "PESP") as f64 / 10.0).unwrap_or(0.0);
    let sizes: HashMap<String, String> = doc.records("VMDL").into_iter().map(|l| (doc.get(l, "VMDL", "VNUM"), doc.get(l, "VMDL", "VTAN"))).collect();

    let mut copies = Vec::new();
    for l in doc.records("IBA") {
        let inum = doc.get(l, "IBA", "INUM");
        let Some(g) = doc.find("IGEO", "INUM", &inum) else {
            warnings.push(format!("piece {inum} has no placement record"));
            continue;
        };
        let geo = |f: &str| doc.get_i(g, "IGEO", f) as f64;
        let (xo, yo) = (geo("IXOR"), geo("IYOR"));
        copies.push(Copy {
            inum: inum.trim().parse().unwrap_or(0),
            vnum: doc.get(l, "IBA", "VNUM"),
            name: doc.get(l, "IBA", "INAM"),
            placed: doc.get_i(l, "IBA", "IFLG") != 7 && xo >= 0.0 && yo >= 0.0,
            code: (doc.get_i(g, "IGEO", "IGRS") & 7) as u8,
            xo,
            yo,
            xd: geo("IXDI"),
            yd: geo("IYDI"),
        });
    }
    if copies.is_empty() {
        return Err("The .PLX lists no pieces.".into());
    }

    let mut base: HashMap<(String, String), Vec<Pt>> = HashMap::new();
    let mut found: Vec<Option<usize>> = vec![None; copies.len()];
    let mut outlines: Vec<Vec<Pt>> = Vec::new();
    let mut taken: Vec<bool> = Vec::new();
    let mut unit = 1.0;
    match shapes {
        Shapes::Dxf(dxf_text) => {
        // Match each placed copy to a DXF outline by bounding box.
            outlines = dxf_outlines(dxf_text)?;
            let boxes: Vec<BBox> = outlines.iter().map(|o| BBox::of(o)).collect();
            taken = vec![false; outlines.len()];
        // DXF units → tenths of a millimetre. Diamino writes tenths; check it against the PLX extent anyway.
        let plx_end = copies.iter().filter(|c| c.placed).map(|c| c.xo + c.xd).fold(0.0, f64::max);
        let dxf_end = boxes.iter().map(|b| b.max.x).fold(0.0, f64::max);
        let ratio = if dxf_end > 0.0 && plx_end > 0.0 { plx_end / dxf_end } else { 1.0 };
            unit = [1.0, 10.0, 0.1, 100.0, 254.0].into_iter().min_by(|a, b| (a / ratio - 1.0).abs().partial_cmp(&(b / ratio - 1.0).abs()).unwrap()).unwrap();

        // Base shape (as stored in Diamino's model, mm) for every (size, piece name).
        for (k, c) in copies.iter().enumerate().filter(|(_, c)| c.placed) {
            let tol = 3.0 + 0.002 * c.xd.max(c.yd);
            let best = (0..outlines.len()).filter(|&j| !taken[j]).min_by(|&a, &b| {
                let e = |j: usize| {
                    let bb = boxes[j];
                    (bb.min.x * unit - c.xo).abs() + (bb.min.y * unit - c.yo).abs() + (bb.width() * unit - c.xd).abs() + (bb.height() * unit - c.yd).abs()
                };
                e(a).partial_cmp(&e(b)).unwrap()
            });
            let Some(j) = best else { break };
            let bb = boxes[j];
            let err = (bb.min.x * unit - c.xo).abs() + (bb.min.y * unit - c.yo).abs() + (bb.width() * unit - c.xd).abs() + (bb.height() * unit - c.yd).abs();
            if err > tol {
                warnings.push(format!("{} (piece {}): no matching shape in the DXF", c.name, c.inum));
                continue;
            }
            taken[j] = true;
            found[k] = Some(j);
            let mm: Vec<Pt> = outlines[j].iter().map(|p| Pt::new(p.x * unit / 10.0, p.y * unit / 10.0)).collect();
            let stored = geom::normalize(&apply(inverse(code_matrix(c.code)), &geom::normalize(&mm)));
            base.entry((c.vnum.clone(), c.name.clone())).or_insert(stored);
        }

        }
        Shapes::Models(load) => {
            base = model_shapes(&doc, &copies, load, &mut warnings)?;
        }
    }

    // Piece definitions in PLX order.
    let mut m = Marker { name: if name.trim().is_empty() { "Diamino marker".into() } else { name.clone() }, fabric_width: width, gap: spacing, ..Default::default() };
    let mut def_of: HashMap<(String, String), usize> = HashMap::new();
    let mut missing: Vec<String> = Vec::new();
    for c in &copies {
        let key = (c.vnum.clone(), c.name.clone());
        if def_of.contains_key(&key) {
            m.pieces[def_of[&key]].quantity += 1;
            continue;
        }
        let Some(stored) = base.get(&key) else {
            missing.push(format!("{} size {}", c.name, sizes.get(&c.vnum).cloned().unwrap_or_default()));
            continue;
        };
        // Domino's frame is Diamino's mirrored in y (see code_to_turn).
        let outline = geom::normalize(&apply(MIRROR_Y, stored));
        def_of.insert(key, m.pieces.len());
        m.pieces.push(PieceDef {
            name: c.name.clone(),
            size: sizes.get(&c.vnum).cloned().unwrap_or_default(),
            quantity: 1,
            pairs: false,
            per_garment: 1,
            outline,
            grain: None,
            on_fold: false,
            motif_point: None,
            group: String::new(),
        });
    }
    if !missing.is_empty() {
        missing.sort();
        missing.dedup();
        return Err(format!(
            "These pieces are not placed in the Diamino marker, so the DXF has no shape for them:\n{}\n\nPlace at least one copy of each in Diamino, save, export the DXF again.",
            missing.join("\n")
        ));
    }

    let mut copy_no: HashMap<usize, u32> = HashMap::new();
    let mut codes_used = [false; 8];
    for c in &copies {
        let d = def_of[&(c.vnum.clone(), c.name.clone())];
        let n = copy_no.entry(d).or_insert(0);
        let (rot, flipped) = code_to_turn(c.code);
        codes_used[c.code as usize] = true;
        let pos = c.placed.then(|| Pt::new(c.xo / 10.0, width - (c.yo + c.yd) / 10.0));
        m.instances.push(Instance { def: d, copy: *n, flipped, rot, tilt: 0.0, married: None, pos, diamino: Some(c.inum) });
        *n += 1;
    }
    for p in &mut m.pieces {
        p.per_garment = 1;
    }
    m.rotation = if codes_used[4..].iter().any(|&u| u) { RotationRule::Quarter } else { RotationRule::Half };
    m.allow_flip = codes_used[1] || codes_used[2] || codes_used[5] || codes_used[6];
    m.diamino = Some(DiaminoLink { plx: plx_text.to_string(), folder: String::new() });

    // Self-check: every placed copy must land on its DXF shape.
    for (k, c) in copies.iter().enumerate() {
        let (Some(j), Some(i)) = (found[k], m.instances.iter().position(|x| x.diamino == Some(c.inum))) else { continue };
        let ours = geom::translate(&m.shape(i), m.instances[i].pos.unwrap());
        let theirs: Vec<Pt> = outlines[j].iter().map(|p| Pt::new(p.x * unit / 10.0, width - p.y * unit / 10.0)).collect();
        let (a, b) = (BBox::of(&ours), BBox::of(&theirs));
        if a.min.dist(b.min) > 1.0 || (a.width() - b.width()).abs() > 1.0 || (a.height() - b.height()).abs() > 1.0 {
            warnings.push(format!("{} (piece {}): shape differs from the other copies of the same piece", c.name, c.inum));
        }
    }
    let unplaced = copies.iter().filter(|c| !c.placed).count();
    if unplaced > 0 {
        warnings.push(format!("{unplaced} pieces are still in the chart"));
    }
    let extra = taken.iter().filter(|&&t| !t).count();
    if extra > 0 {
        warnings.push(format!("{extra} shapes in the DXF were not used (is it the DXF of this marker?)"));
    }
    Ok(Imported { marker: m, warnings })
}

/// Base shapes (Diamino's frame, mm, normalised) from the model files, per (size variant, piece).
fn model_shapes(doc: &PlxDoc, copies: &[Copy], load: &dyn Fn(&str) -> Option<Vec<u8>>, warnings: &mut Vec<String>) -> Result<HashMap<(String, String), Vec<Pt>>, String> {
    let mut models: HashMap<String, crate::mdl::Model> = HashMap::new();
    let mut base = HashMap::new();
    let mut problems: Vec<String> = Vec::new();
    for c in copies {
        let key = (c.vnum.clone(), c.name.clone());
        if base.contains_key(&key) {
            continue;
        }
        let Some(vm) = doc.find("VMDL", "VNUM", &c.vnum) else {
            problems.push(format!("{}: size variant {} is not described in the .PLX", c.name, c.vnum));
            continue;
        };
        let art = doc.find("VART", "VNUM", &c.vnum);
        let ext = art.map(|a| doc.get(a, "VART", "VEXT")).filter(|e| !e.trim().is_empty()).unwrap_or_else(|| "MDL".into());
        let names = [doc.get(vm, "VMDL", "VNMD"), art.map(|a| doc.get(a, "VART", "VGFN")).unwrap_or_default()];
        let files: Vec<String> = names.iter().filter(|n| !n.trim().is_empty()).map(|n| format!("{}.{}", n.trim(), ext.trim())).collect();
        let file = match files.iter().find(|f| models.contains_key(*f)) {
            Some(f) => f.clone(),
            None => {
                let Some((f, bytes)) = files.iter().find_map(|f| load(f).map(|b| (f.clone(), b))) else {
                    problems.push(format!("model file {} not found", files.first().cloned().unwrap_or_default()));
                    continue;
                };
                let m = crate::mdl::Model::parse(&bytes).map_err(|e| format!("{f}: {e}"))?;
                models.insert(f.clone(), m);
                f
            }
        };
        let size = doc.get(vm, "VMDL", "VTAN");
        let conf = art.map(|a| doc.get(a, "VART", "VCNF")).unwrap_or_default();
        let conf = if conf.trim() == "0" { String::new() } else { conf };
        match models[&file].outline(&c.name, &[size.as_str(), conf.as_str()]) {
            Ok(o) => {
                let stored = geom::normalize(&o);
                // The PLX box of a placed copy should match the model shape turned by its code.
                if let Some(p) = copies.iter().find(|p| p.placed && p.vnum == c.vnum && p.name == c.name) {
                    let bb = BBox::of(&apply(code_matrix(p.code), &stored));
                    if (bb.width() * 10.0 - p.xd).abs() > 20.0 || (bb.height() * 10.0 - p.yd).abs() > 20.0 {
                        warnings.push(format!(
                            "{} size {}: the model gives {:.1} x {:.1} mm but the .PLX box is {:.1} x {:.1} mm",
                            c.name,
                            size,
                            bb.width(),
                            bb.height(),
                            p.xd / 10.0,
                            p.yd / 10.0
                        ));
                    }
                }
                base.insert(key, stored);
            }
            Err(e) => problems.push(format!("{file}: {e}")),
        }
    }
    problems.sort();
    problems.dedup();
    if !problems.is_empty() {
        return Err(format!("Some pieces could not be read from Diamino's models:\n{}", problems.join("\n")));
    }
    Ok(base)
}

// ---------- export ----------

/// Days since 1970-01-01 → (year, month, day) (Howard Hinnant's civil-from-days).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Writes the marker back into its Diamino `.PLX`. Returns the file text and notes for the user.
pub fn export(m: &Marker, now_unix: i64) -> Result<(String, Vec<String>), String> {
    let link = m.diamino.as_ref().ok_or("This marker did not come from Diamino. Open the Diamino marker (.PLX with its DXF export) first.")?;
    let mut doc = PlxDoc::parse(&link.plx)?;
    let mut notes = Vec::new();
    let w = m.fabric_width;

    // Pieces of the PLX with no copy in Domino any more go back to the chart.
    let mut written: Vec<u32> = Vec::new();
    for (i, inst) in m.instances.iter().enumerate() {
        let Some(inum) = inst.diamino else { continue };
        if inst.tilt.abs() > 1e-9 {
            return Err(format!(
                "{} {} has a fine rotation ({:.1}°). Diamino markers store quarter turns only: set it back to a quarter turn first.",
                m.pieces[inst.def].name, m.pieces[inst.def].size, inst.tilt
            ));
        }
        let key = inum.to_string();
        let (Some(g), Some(b)) = (doc.find("IGEO", "INUM", &key), doc.find("IBA", "INUM", &key)) else {
            notes.push(format!("piece {inum} is not in the .PLX any more"));
            continue;
        };
        let shape = m.shape(i);
        let bb = BBox::of(&shape);
        let mut xd = (bb.width() * 10.0).round() as i64;
        let mut yd = (bb.height() * 10.0).round() as i64;
        let code = turn_to_code(inst.rot, inst.flipped) as i64;
        // Diamino's own box size (from its true curves) is in the file, also for pieces in its
        // chart; a quarter turn more or less swaps it. Mirroring does not change it.
        let (oxd, oyd, ocode) = (doc.get_i(g, "IGEO", "IXDI"), doc.get_i(g, "IGEO", "IYDI"), doc.get_i(g, "IGEO", "IGRS") & 7);
        if oxd > 0 && oyd > 0 {
            (xd, yd) = if (ocode >= 4) != (code >= 4) { (oyd, oxd) } else { (oxd, oyd) };
        }
        // A copy that was not moved or turned keeps its original line byte for byte
        // (the PLX box is rounded to 0.1 mm, so allow one unit either way).
        if let Some(p) = inst.pos {
            let (xo, yo) = ((p.x * 10.0).round() as i64, ((w - p.y) * 10.0).round() as i64 - yd);
            let old = |f: &str| doc.get_i(g, "IGEO", f);
            let same = old("IGRS") & 7 == code
                && doc.get_i(b, "IBA", "IFLG") != 7
                && [("IXOR", xo), ("IYOR", yo), ("IXDI", xd), ("IYDI", yd)].iter().all(|&(f, v)| (old(f) - v).abs() <= 1);
            if same {
                written.push(inum);
                continue;
            }
        } else if doc.get_i(b, "IBA", "IFLG") == 7 && ocode == code {
            // Still in the chart, same turn: leave Diamino's line as it is.
            written.push(inum);
            continue;
        }
        doc.set_i(g, "IGEO", "IXDI", xd);
        doc.set_i(g, "IGEO", "IYDI", yd);
        // Turning or moving does not change the area: keep Diamino's (it measures the true curves).
        if doc.get_i(g, "IGEO", "ISRF") <= 0 {
            doc.set_i(g, "IGEO", "ISRF", geom::area(&shape).abs().round() as i64);
        }
        doc.set_i(g, "IGEO", "IGRS", code);
        doc.set_i(g, "IGEO", "IFRS", code);
        match inst.pos {
            Some(p) => {
                let (xo, yo) = ((p.x * 10.0).round() as i64, ((w - p.y) * 10.0).round() as i64 - yd);
                let flag = i64::from(code >= 3);
                for (f, v) in [("IXOR", xo), ("IXOD", xo), ("IYOR", yo), ("IYOD", yo), ("IGRF", flag), ("IFRF", flag)] {
                    doc.set_i(g, "IGEO", f, v);
                }
                if doc.get_i(b, "IBA", "IFLG") == 7 {
                    doc.set_i(b, "IBA", "IFLG", 0);
                }
            }
            None => {
                for (f, v) in [("IXOR", -xd / 2), ("IXOD", -xd / 2), ("IYOR", -yd / 2), ("IYOD", -yd / 2), ("IGRF", 0), ("IFRF", 0)] {
                    doc.set_i(g, "IGEO", f, v);
                }
                doc.set_i(b, "IBA", "IFLG", 7);
            }
        }
        written.push(inum);
    }
    for b in doc.records("IBA") {
        let inum = doc.get_i(b, "IBA", "INUM") as u32;
        if written.contains(&inum) {
            continue;
        }
        if let Some(g) = doc.find("IGEO", "INUM", &inum.to_string()) {
            let (xd, yd) = (doc.get_i(g, "IGEO", "IXDI"), doc.get_i(g, "IGEO", "IYDI"));
            for (f, v) in [("IXOR", -xd / 2), ("IXOD", -xd / 2), ("IYOR", -yd / 2), ("IYOD", -yd / 2), ("IGRF", 0), ("IFRF", 0)] {
                doc.set_i(g, "IGEO", f, v);
            }
        }
        doc.set_i(b, "IBA", "IFLG", 7);
        notes.push(format!("{} (piece {inum}) was removed in Domino: back in Diamino's chart", doc.get(b, "IBA", "INAM")));
    }
    let extra = m.instances.iter().filter(|x| x.diamino.is_none()).count();
    if extra > 0 {
        notes.push(format!("{extra} copies added in Domino are not in the Diamino order and were left out"));
    }

    if let Some(l) = doc.records("LEZ").first().copied() {
        doc.set_i(l, "LEZ", "LLEZ", (w * 10.0).round() as i64);
    }
    if let Some(l) = doc.records("PSTA").first().copied() {
        doc.set_i(l, "PSTA", "PLGR", (m.length() * 10.0).round() as i64);
        // Efficiency from Diamino's own piece areas (true curves), as Diamino computes it.
        let used: i64 = doc
            .records("IBA")
            .into_iter()
            .filter(|&b| doc.get_i(b, "IBA", "IFLG") != 7)
            .filter_map(|b| doc.find("IGEO", "INUM", &doc.get(b, "IBA", "INUM")))
            .map(|g| doc.get_i(g, "IGEO", "ISRF"))
            .sum();
        let len = (m.length() * 10.0).round() / 10.0;
        let eff = if used > 0 && len > 0.0 && w > 0.0 { used as f64 / (len * w) * 100.0 } else { m.efficiency() };
        doc.set_i(l, "PSTA", "PEFR", (eff * 100.0).round() as i64);
    }
    if let Some(l) = doc.records("PLC").first().copied() {
        doc.set(l, "PLC", "PNAM", &m.name);
        let (y, mo, d) = civil(now_unix.div_euclid(86_400));
        doc.set_i(l, "PLC", "PTMT", now_unix);
        doc.set(l, "PLC", "PDAT", &format!("{d:02}{mo:02}{y:04}"));
    }
    Ok((doc.to_text(), notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_diamino() {
        // Measured with Diamino V6R2 (see module docs): code → transform of (3, 1), Diamino's y-up frame.
        let t = |c: u8| {
            let m = code_matrix(c);
            (m[0][0] * 3 + m[0][1], m[1][0] * 3 + m[1][1])
        };
        assert_eq!(t(0), (3, 1));
        assert_eq!(t(1), (3, -1)); // mirror y
        assert_eq!(t(2), (-3, 1)); // mirror x
        assert_eq!(t(3), (-3, -1)); // 180°
        assert_eq!(t(4), (-1, 3)); // +90° (ccw)
        assert_eq!(t(5), (1, 3)); // transpose
        // Every code maps to a distinct Domino turn and back.
        let mut seen = std::collections::HashSet::new();
        for c in 0..8 {
            let (r, f) = code_to_turn(c);
            assert!(seen.insert((r, f)));
            assert_eq!(turn_to_code(r, f), c);
        }
    }

    #[test]
    fn escapes_round_trip() {
        for s in ["A:B", "C:\\X\\y", "plain", "é"] {
            assert_eq!(unescape(&escape(s)), s);
        }
    }

    const PLX: &str = "#!/usr/lectra/bin/lanceplx
UNT:UPOS:USRF:UANG:CVER:UVER:UKEY
PLC:PNUM:TNUM:PNAM:PCOD:PTMC:PDAC:PTMT:PDAT:PCOM
PGEO:PNUM:PESP:PDEP:PROT:PEFD:PVEC
PSTA:PNUM:PNCP:PLGR:PEFR:PPER:PLID:PLIC:PPSV:PAIR:PANG:PCRA:PNPT
LEZ:TNUM:LLEZ:LLNG:LLIS:LLPX:LLNX:LLPY:LLNY
VART:VNUM:PNUM:VQTY:VGRP:VGEN:VSNS:VGFN:VEXT:VCAN:VCOD:VCNF:VSTA:VCOM
VMDL:VNUM:VNMD:VTAN
IBA:INUM:VNUM:INLV:INAM:IEXT:IART:ICAN:ISIG:IFLG:IFLP:ISSS:IFI1
IGEO:INUM:IXOR:IYOR:IXDI:IYDI:ISRF:IPER:IGRS:IGRF:IIRS:IIRF:IFRS:IFRF:IVRS:IVRF
#
1::::101:102:key
2:1:1:TEST:A:1:01011998:1:01011998:note
3:1:0:0:0:0:0
4:1:0:3000:5000:0:0:0:0:0:0:0:0
5:1:10000:1500000:0:0:0:0:0
6:1:1:1:1:0:0:M:MDL::X:1
7:1:MODEL:38
8:1:1:0:L::L:A::0:0:0:0
8:2:1:0:L::L:A::0:0:0:0
8:3:1:0:R::R:A::0:0:0:0
9:1:0:0:2000:1000:11600:0:0:0:0:0:0:0:0:0
9:2:2500:0:1000:2000:11600:0:4:1:0:0:4:1:0:0
9:3:0:2000:1000:1000:6500:0:3:1:0:0:3:1:0:0
#
EOF
";

    /// A Diamino V6R2 order (comment header, no `#!` line) with one piece still in the chart,
    /// opened from a model file and placed in Domino.
    #[test]
    fn order_opens_from_models_and_saves_placed() {
        let plx = "# 00:11:22:33:44:55
# File generated with Diamino V6R2
#
UNT:UPOS:USRF:UANG:CVER:UVER:UKEY
PLC:PNUM:TNUM:PNAM:PCOD:PTMC:PDAC:PTMT:PDAT:PCOM
PGEO:PNUM:PESP:PDEP:PROT:PEFD:PVEC
PSTA:PNUM:PNCP:PLGR:PEFR:PPER:PLID:PLIC:PPSV:PAIR:PANG:PCRA:PNPT
LEZ:TNUM:LLEZ:LLNG:LLIS:LLPX:LLNX:LLPY:LLNY
VART:VNUM:PNUM:VQTY:VGRP:VGEN:VSNS:VGFN:VEXT:VCAN:VCOD:VCNF:VSTA:VCOM
VMDL:VNUM:VNMD:VTAN
IBA:INUM:VNUM:INLV:INAM:IEXT:IART:ICAN:ISIG:IFLG:IFLP:ISSS:IFI1
IGEO:INUM:IXOR:IYOR:IXDI:IYDI:ISRF:IPER:IGRS:IGRF:IIRS:IIRF:IFRS:IFRF:IVRS:IVRF
#
1::::101:108:key
2:1:1:ORDER:A:1:01011998:1:01011998:note
3:1:0:0:0:0:0
4:1:0:0:0:0:0:0:0:0:0:0:0
5:1:10000:1500000:0:0:0:0:0
6:1:1:1:1:0:0:OTHER:MDL::X:0
7:1:SQM:3
8:1:1:0:SQ::SQ:A::7:0:0:0:0
9:1:-550:-250:1100:500:5500:0:0:0:0:0:0:0:0:0
#
";
        let load = |name: &str| name.eq_ignore_ascii_case("SQM.MDL").then(crate::mdl::tests::sample);
        let im = import_models(plx, &load).unwrap();
        let mut m = im.marker;
        assert_eq!(m.instances.len(), 1);
        assert!(m.instances[0].pos.is_none(), "still in the chart");
        let bb = BBox::of(&m.pieces[0].outline);
        assert!((bb.width() - 110.0).abs() < 1e-3 && (bb.height() - 50.0).abs() < 1e-3, "size 3 of the graded square");
        m.instances[0].pos = Some(Pt::new(10.0, 20.0));
        let (text, _) = export(&m, 0).unwrap();
        let back = PlxDoc::parse(&text).unwrap();
        let g = back.find("IGEO", "INUM", "1").unwrap();
        let b = back.find("IBA", "INUM", "1").unwrap();
        assert_eq!(back.get_i(b, "IBA", "IFLG"), 0, "now placed");
        assert_eq!(back.get_i(g, "IGEO", "IXOR"), 100);
        assert_eq!(back.get_i(g, "IGEO", "IYOR"), 9300, "y counted from Diamino's bottom edge");
        assert_eq!((back.get_i(g, "IGEO", "IXDI"), back.get_i(g, "IGEO", "IYDI")), (1100, 500));
        assert!(text.starts_with("# 00:11:22"), "header kept as Diamino wrote it");
        // A missing model is reported, not guessed.
        assert!(import_models(plx, &|_: &str| None).is_err());
    }

    /// The DXF Diamino would export for PLX: an L-shaped piece, a square with a notch... in tenths.
    fn dxf_for(plx: &str) -> String {
        // Base shapes (Diamino model frame, tenths): L is an L, R a right triangle-ish quad.
        let l: Vec<Pt> = vec![Pt::new(0.0, 0.0), Pt::new(2000.0, 0.0), Pt::new(2000.0, 400.0), Pt::new(600.0, 400.0), Pt::new(600.0, 1000.0), Pt::new(0.0, 1000.0)];
        let r: Vec<Pt> = vec![Pt::new(0.0, 0.0), Pt::new(1000.0, 0.0), Pt::new(1000.0, 300.0), Pt::new(0.0, 1000.0)];
        let doc = PlxDoc::parse(plx).unwrap();
        let mut s = String::from("0\nSECTION\n2\nBLOCKS\n");
        for (k, g) in doc.records("IGEO").into_iter().enumerate() {
            let inum = doc.get(g, "IGEO", "INUM");
            let b = doc.find("IBA", "INUM", &inum).unwrap();
            let shape = if doc.get(b, "IBA", "INAM") == "R" { &r } else { &l };
            let code = doc.get_i(g, "IGEO", "IGRS") as u8;
            let o = Pt::new(doc.get_i(g, "IGEO", "IXOR") as f64, doc.get_i(g, "IGEO", "IYOR") as f64);
            let placed = geom::translate(&geom::normalize(&apply(code_matrix(code), shape)), o);
            s += &format!("0\nBLOCK\n8\n0\n2\nPCE_{k:03}\n10\n0\n20\n0\n0\nPOLYLINE\n8\n1\n66\n1\n");
            for p in placed.iter().chain(std::iter::once(&placed[0])) {
                s += &format!("0\nVERTEX\n8\n1\n10\n{}\n20\n{}\n", p.x, p.y);
            }
            s += "0\nSEQEND\n0\nENDBLK\n";
        }
        s + "0\nENDSEC\n0\nEOF\n"
    }

    #[test]
    fn import_then_export_is_unchanged() {
        let im = import(PLX, &dxf_for(PLX)).unwrap();
        assert!(im.warnings.is_empty(), "{:?}", im.warnings);
        let m = &im.marker;
        assert_eq!(m.fabric_width, 1000.0);
        assert_eq!(m.pieces.len(), 2);
        assert_eq!(m.pieces[0].quantity, 2);
        assert_eq!(m.instances.len(), 3);
        // Piece 1 sits at Diamino (0,0) with height 100 mm: Domino y = 1000 - 100.
        assert_eq!(m.instances[0].pos, Some(Pt::new(0.0, 900.0)));
        let (text, notes) = export(m, 0).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let igeo = |t: &str| t.lines().filter(|l| l.starts_with("9:")).map(str::to_string).collect::<Vec<_>>();
        assert_eq!(igeo(&text), igeo(PLX));
    }

    #[test]
    fn moves_and_turns_reach_the_plx() {
        let mut m = import(PLX, &dxf_for(PLX)).unwrap().marker;
        // Move piece 3 (code 3) and turn it a quarter; reject piece 2.
        let i = m.instances.iter().position(|x| x.diamino == Some(3)).unwrap();
        m.instances[i].pos = Some(Pt::new(400.0, 100.0));
        m.instances[i].rot = (m.instances[i].rot + 1) % 4;
        let j = m.instances.iter().position(|x| x.diamino == Some(2)).unwrap();
        m.instances[j].pos = None;
        let (text, _) = export(&m, 1_798_089_110).unwrap();
        let back = PlxDoc::parse(&text).unwrap();
        let g = back.find("IGEO", "INUM", "3").unwrap();
        let code = back.get_i(g, "IGEO", "IGRS") as u8;
        assert_eq!(code_to_turn(code), (m.instances[i].rot, m.instances[i].flipped));
        assert_eq!(back.get_i(g, "IGEO", "IXOR"), 4000);
        // Domino y 100 mm from the top edge, 100 mm tall: Diamino y = (1000 - 100 - 100) mm.
        assert_eq!(back.get_i(g, "IGEO", "IYOR"), 8000);
        let b = back.find("IBA", "INUM", "2").unwrap();
        assert_eq!(back.get_i(b, "IBA", "IFLG"), 7);
        let p = back.records("PLC")[0];
        assert_eq!(back.get(p, "PLC", "PDAT"), "24122026");
        // A round trip through Diamino's reader again gives the same marker.
        let again = import(&text, &dxf_for(&text)).unwrap().marker;
        let k = again.instances.iter().position(|x| x.diamino == Some(3)).unwrap();
        assert_eq!(again.instances[k].pos, m.instances[i].pos);
        assert!(again.instances[k].pos.is_some());
        assert!(again.instances.iter().find(|x| x.diamino == Some(2)).unwrap().pos.is_none());
    }
}
