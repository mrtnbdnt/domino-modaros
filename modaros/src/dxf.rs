//! Reader for ASCII DXF files, with piece extraction following the DXF-AAMA / ASTM D6673
//! conventions used by pattern CAD exports (Modaris, Gerber, Optitex, etc.):
//! each piece is a BLOCK; layer 1 = cut line (boundary), layer 7 = grain line,
//! TEXT entities carry "Piece Name:", "Size:", "Quantity:".

use crate::geom::{self, BBox, Pt};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Geo {
    Poly { layer: String, pts: Vec<Pt>, closed: bool },
    Line { layer: String, a: Pt, b: Pt },
    Text { text: String },
    /// A placed copy of a block (AAMA markers place piece blocks this way).
    /// The block's points map to `at + R(angle) * (sx * x, sy * y)`, after subtracting its base point.
    Insert { block: String, at: Pt, sx: f64, sy: f64, angle_deg: f64 },
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub name: String,
    /// Base point (INSERTs place this point at their insertion point).
    pub base: Pt,
    pub items: Vec<Geo>,
}

#[derive(Clone, Debug, Default)]
pub struct DxfDoc {
    pub blocks: Vec<Block>,
    pub entities: Vec<Geo>,
    /// $INSUNITS header value, when present (1 = inch, 4 = mm, 5 = cm).
    pub insunits: Option<i32>,
    /// Drawn things this reader does not know, such as `ARC on layer 8`, and how many there are.
    pub skipped: BTreeMap<String, usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Units {
    Auto,
    Mm,
    Cm,
    Inch,
}

impl Units {
    pub fn to_mm(self) -> f64 {
        match self {
            Units::Mm | Units::Auto => 1.0,
            Units::Cm => 10.0,
            Units::Inch => 25.4,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Units::Auto => "Auto",
            Units::Mm => "mm",
            Units::Cm => "cm",
            Units::Inch => "inch",
        }
    }
}

/// A pattern piece as read from the file, already converted to millimetres.
#[derive(Clone, Debug)]
pub struct RawPiece {
    pub name: String,
    pub size: String,
    pub quantity: u32,
    pub outline: Vec<Pt>,
    pub grain: Option<[Pt; 2]>,
}

#[derive(Clone, Debug)]
pub struct ImportResult {
    pub pieces: Vec<RawPiece>,
    pub units_used: Units,
    pub warnings: Vec<String>,
    /// For each piece, the DXF block it came from (None for plain-DXF shapes).
    pub block_names: Vec<Option<String>>,
}

#[derive(Debug)]
pub struct DxfError(pub String);

impl std::fmt::Display for DxfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DxfError {}

/// Reads bytes as text. DXF files from older CAD are often Windows-1252, not UTF-8.
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn pairs(text: &str) -> Result<Vec<(i32, String)>, DxfError> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::with_capacity(lines.len() / 2);
    let mut i = 0;
    while i + 1 < lines.len() {
        let code_txt = lines[i].trim();
        if code_txt.is_empty() && i + 1 >= lines.len() {
            break;
        }
        let code: i32 = code_txt.parse().map_err(|_| {
            DxfError(format!(
                "Not an ASCII DXF file (line {}: expected a group code, found {:?}). Binary DXF is not supported.",
                i + 1,
                code_txt
            ))
        })?;
        out.push((code, lines[i + 1].trim_end_matches('\r').to_string()));
        i += 2;
    }
    Ok(out)
}

/// Collects the group codes of one entity, starting after its `0 <TYPE>` pair.
fn entity_codes(p: &[(i32, String)], mut i: usize) -> (Vec<(i32, String)>, usize) {
    let mut codes = Vec::new();
    while i < p.len() && p[i].0 != 0 {
        codes.push(p[i].clone());
        i += 1;
    }
    (codes, i)
}

fn get_str(codes: &[(i32, String)], code: i32) -> Option<&str> {
    codes.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str())
}

fn get_f(codes: &[(i32, String)], code: i32) -> f64 {
    get_str(codes, code).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0)
}

fn layer_of(codes: &[(i32, String)]) -> String {
    get_str(codes, 8).unwrap_or("0").trim().to_string()
}

pub fn parse(text: &str) -> Result<DxfDoc, DxfError> {
    let p = pairs(text)?;
    let mut doc = DxfDoc::default();
    let mut i = 0;
    let mut section = String::new();
    let mut current_block: Option<Block> = None;

    while i < p.len() {
        let (code, val) = (&p[i].0, p[i].1.trim());
        if *code == 9 && val == "$INSUNITS" {
            if let Some((70, v)) = p.get(i + 1) {
                doc.insunits = v.trim().parse().ok();
            }
            i += 2;
            continue;
        }
        if *code != 0 {
            i += 1;
            continue;
        }
        match val {
            "SECTION" => {
                section = p.get(i + 1).map(|x| x.1.trim().to_string()).unwrap_or_default();
                i += 2;
            }
            "ENDSEC" => {
                section.clear();
                i += 1;
            }
            "EOF" => break,
            "BLOCK" => {
                let (codes, next) = entity_codes(&p, i + 1);
                current_block = Some(Block {
                    name: get_str(&codes, 2).unwrap_or("").trim().to_string(),
                    base: Pt::new(get_f(&codes, 10), get_f(&codes, 20)),
                    items: Vec::new(),
                });
                i = next;
            }
            "ENDBLK" => {
                if let Some(b) = current_block.take() {
                    doc.blocks.push(b);
                }
                let (_, next) = entity_codes(&p, i + 1);
                i = next;
            }
            kind => {
                let (codes, mut next) = entity_codes(&p, i + 1);
                let geo = match kind {
                    "LINE" => Some(Geo::Line {
                        layer: layer_of(&codes),
                        a: Pt::new(get_f(&codes, 10), get_f(&codes, 20)),
                        b: Pt::new(get_f(&codes, 11), get_f(&codes, 21)),
                    }),
                    "LWPOLYLINE" => {
                        let xs: Vec<f64> = codes.iter().filter(|c| c.0 == 10).filter_map(|c| c.1.trim().parse().ok()).collect();
                        let ys: Vec<f64> = codes.iter().filter(|c| c.0 == 20).filter_map(|c| c.1.trim().parse().ok()).collect();
                        let mut pts: Vec<(Pt, f64)> = xs.iter().zip(ys.iter()).map(|(&x, &y)| (Pt::new(x, y), 0.0)).collect();
                        // A bulge follows the point it belongs to.
                        let mut n = 0;
                        for (c, v) in &codes {
                            match c {
                                10 => n += 1,
                                42 if n > 0 && n <= pts.len() => pts[n - 1].1 = v.trim().parse().unwrap_or(0.0),
                                _ => {}
                            }
                        }
                        let closed = get_f(&codes, 70) as i64 & 1 == 1;
                        Some(Geo::Poly { layer: layer_of(&codes), pts: with_arcs(&pts, closed), closed })
                    }
                    "POLYLINE" => {
                        let layer = layer_of(&codes);
                        let flags = get_f(&codes, 70) as i64;
                        let mut pts = Vec::new();
                        // Following VERTEX entities until SEQEND.
                        while next < p.len() && p[next].0 == 0 && p[next].1.trim() == "VERTEX" {
                            let (vc, n2) = entity_codes(&p, next + 1);
                            pts.push((Pt::new(get_f(&vc, 10), get_f(&vc, 20)), get_f(&vc, 42)));
                            next = n2;
                        }
                        if next < p.len() && p[next].0 == 0 && p[next].1.trim() == "SEQEND" {
                            let (_, n2) = entity_codes(&p, next + 1);
                            next = n2;
                        }
                        let closed = flags & 1 == 1;
                        Some(Geo::Poly { layer, pts: with_arcs(&pts, closed), closed })
                    }
                    "INSERT" => {
                        let or_one = |c| get_str(&codes, c).and_then(|v| v.trim().parse().ok()).unwrap_or(1.0);
                        Some(Geo::Insert {
                            block: get_str(&codes, 2).unwrap_or("").trim().to_string(),
                            at: Pt::new(get_f(&codes, 10), get_f(&codes, 20)),
                            sx: or_one(41),
                            sy: or_one(42),
                            angle_deg: get_f(&codes, 50),
                        })
                    }
                    "TEXT" | "MTEXT" | "ATTRIB" | "ATTDEF" => get_str(&codes, 1).map(|t| Geo::Text { text: t.trim().to_string() }),
                    _ => {
                        if (current_block.is_some() || section == "ENTITIES") && !matches!(kind, "SEQEND" | "VIEWPORT") {
                            *doc.skipped.entry(format!("{kind} on layer {}", layer_of(&codes))).or_default() += 1;
                        }
                        None
                    }
                };
                if let Some(g) = geo {
                    if let Some(b) = current_block.as_mut() {
                        b.items.push(g);
                    } else if section == "ENTITIES" {
                        doc.entities.push(g);
                    }
                }
                i = next;
            }
        }
    }
    Ok(doc)
}

/// The points of a line, with its round edges (DXF calls them bulges) drawn out in steps of 5 degrees.
fn with_arcs(p: &[(Pt, f64)], closed: bool) -> Vec<Pt> {
    let mut out = Vec::with_capacity(p.len());
    for (i, &(a, bulge)) in p.iter().enumerate() {
        out.push(a);
        let next = if i + 1 < p.len() { p[i + 1].0 } else { p[0].0 };
        if bulge == 0.0 || !bulge.is_finite() || (i + 1 == p.len() && !closed) {
            continue;
        }
        // The bulge is the tangent of a quarter of the angle of the arc; positive turns left.
        let angle = 4.0 * bulge.atan();
        let (dx, dy) = (next.x - a.x, next.y - a.y);
        let up = (1.0 - bulge * bulge) / (4.0 * bulge);
        let c = Pt::new((a.x + next.x) / 2.0 - dy * up, (a.y + next.y) / 2.0 + dx * up);
        let n = (angle.abs() / 5f64.to_radians()).ceil() as i32;
        for k in 1..n {
            let (s, co) = (angle * k as f64 / n as f64).sin_cos();
            let (x, y) = (a.x - c.x, a.y - c.y);
            out.push(Pt::new(c.x + x * co - y * s, c.y + x * s + y * co));
        }
    }
    out
}

/// Joins loose segments end-to-end into closed loops (tolerance in file units).
fn chain_segments(segs: &[(Pt, Pt)], tol: f64) -> Vec<Vec<Pt>> {
    let mut used = vec![false; segs.len()];
    let mut loops = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut path = vec![segs[start].0, segs[start].1];
        loop {
            let end = *path.last().unwrap();
            if path.len() > 2 && end.dist(path[0]) <= tol {
                break;
            }
            let found = (0..segs.len()).find(|&k| !used[k] && (segs[k].0.dist(end) <= tol || segs[k].1.dist(end) <= tol));
            match found {
                Some(k) => {
                    used[k] = true;
                    let next = if segs[k].0.dist(end) <= tol { segs[k].1 } else { segs[k].0 };
                    path.push(next);
                }
                None => break,
            }
        }
        loops.push(path);
    }
    loops
}

fn boundary_from(items: &[Geo], layer_filter: Option<&str>) -> Option<Vec<Pt>> {
    let on_layer = |l: &str| layer_filter.is_none_or(|f| l == f);
    let mut candidates: Vec<Vec<Pt>> = Vec::new();
    let mut segs = Vec::new();
    for g in items {
        match g {
            Geo::Poly { layer, pts, .. } if on_layer(layer) => {
                // AAMA boundaries are sometimes split into several open polylines.
                if pts.len() >= 3 && (pts[0].dist(*pts.last().unwrap()) < 1e-6 || layer_filter.is_some()) {
                    candidates.push(pts.clone());
                }
                for w in pts.windows(2) {
                    segs.push((w[0], w[1]));
                }
            }
            Geo::Line { layer, a, b } if on_layer(layer) => segs.push((*a, *b)),
            _ => {}
        }
    }
    // Pieces drawn as many segments / partial polylines: chain them.
    let bb_all = BBox::of(&segs.iter().flat_map(|s| [s.0, s.1]).collect::<Vec<_>>());
    let tol = (bb_all.width().max(bb_all.height()) * 1e-4).max(1e-4);
    candidates.extend(chain_segments(&segs, tol));
    candidates
        .into_iter()
        .map(|c| geom::clean(&c))
        .filter(|c| c.len() >= 3)
        .max_by(|a, b| geom::area(a).partial_cmp(&geom::area(b)).unwrap_or(std::cmp::Ordering::Equal))
}

fn grain_from(items: &[Geo]) -> Option<[Pt; 2]> {
    items.iter().find_map(|g| match g {
        Geo::Line { layer, a, b } if layer == "7" => Some([*a, *b]),
        Geo::Poly { layer, pts, .. } if layer == "7" && pts.len() >= 2 => Some([pts[0], *pts.last().unwrap()]),
        _ => None,
    })
}

fn text_field(items: &[Geo], key: &str) -> Option<String> {
    items.iter().find_map(|g| match g {
        Geo::Text { text } => {
            let lower = text.to_ascii_lowercase();
            let k = key.to_ascii_lowercase();
            lower.strip_prefix(&k).map(|_| text[key.len()..].trim_start_matches([':', ' ']).trim().to_string())
        }
        _ => None,
    })
}

fn detect_units(doc: &DxfDoc) -> Option<Units> {
    let all_text = doc.entities.iter().chain(doc.blocks.iter().flat_map(|b| b.items.iter()));
    for g in all_text {
        if let Geo::Text { text } = g {
            let t = text.to_ascii_uppercase();
            if t.starts_with("UNITS") {
                if t.contains("ENGLISH") || t.contains("INCH") {
                    return Some(Units::Inch);
                }
                if t.contains("METRIC") || t.contains("MM") {
                    return Some(Units::Mm);
                }
                if t.contains("CM") {
                    return Some(Units::Cm);
                }
            }
        }
    }
    match doc.insunits {
        Some(1) => Some(Units::Inch),
        Some(4) => Some(Units::Mm),
        Some(5) => Some(Units::Cm),
        _ => None,
    }
}

/// Extracts pattern pieces from a parsed DXF. `units` overrides detection unless `Auto`.
pub fn extract_pieces(doc: &DxfDoc, units: Units) -> Result<ImportResult, DxfError> {
    let mut warnings = Vec::new();
    // (name, size, quantity, outline, grain) in file units.
    type Found = (String, String, u32, Vec<Pt>, Option<[Pt; 2]>);
    let mut raw: Vec<Found> = Vec::new();
    let mut block_names: Vec<Option<String>> = Vec::new();

    for b in &doc.blocks {
        if b.name.starts_with('*') {
            continue; // *Model_Space / *Paper_Space
        }
        let outline = boundary_from(&b.items, Some("1")).or_else(|| boundary_from(&b.items, None));
        let Some(outline) = outline else { continue };
        let name = text_field(&b.items, "Piece Name").unwrap_or_else(|| b.name.clone());
        let size = text_field(&b.items, "Size").unwrap_or_default();
        let quantity = text_field(&b.items, "Quantity").and_then(|q| q.parse().ok()).unwrap_or(1);
        raw.push((name, size, quantity, outline, grain_from(&b.items)));
        block_names.push(Some(b.name.clone()));
    }

    if raw.is_empty() {
        // Plain DXF without blocks: every closed shape is a piece.
        for (n, g) in doc.entities.iter().enumerate() {
            if let Geo::Poly { pts, closed, .. } = g {
                let c = geom::clean(pts);
                if c.len() >= 3 && (*closed || pts[0].dist(*pts.last().unwrap()) < 1e-6) {
                    raw.push((format!("Piece {}", n + 1), String::new(), 1, c, None));
                }
            }
        }
        if raw.is_empty() {
            let mut segs = Vec::new();
            for g in &doc.entities {
                if let Geo::Line { a, b, .. } = g {
                    segs.push((*a, *b));
                }
            }
            for (n, l) in chain_segments(&segs, 1e-3).into_iter().enumerate() {
                let c = geom::clean(&l);
                if c.len() >= 3 {
                    raw.push((format!("Piece {}", n + 1), String::new(), 1, c, None));
                }
            }
        }
        if !raw.is_empty() {
            warnings.push("No DXF-AAMA piece blocks found; each closed shape was imported as a piece.".into());
        }
    }

    // What was read but is not part of an outline or a grain line.
    let mut left: BTreeMap<String, usize> = doc.skipped.clone();
    let blocks = !block_names.is_empty();
    let mut count = |g: &Geo| {
        if let Geo::Line { layer, .. } | Geo::Poly { layer, .. } = g {
            *left.entry(format!("line on layer {layer}")).or_default() += 1;
        }
    };
    for b in doc.blocks.iter().filter(|b| blocks && !b.name.starts_with('*')) {
        let marked = boundary_from(&b.items, Some("1")).is_some();
        b.items.iter().filter(|g| !matches!(g, Geo::Line { layer, .. } | Geo::Poly { layer, .. } if layer == "7" || (marked && layer == "1"))).for_each(&mut count);
        if boundary_from(&b.items, None).is_none() {
            warnings.push(format!("Block {} has no outline and is left out", b.name));
        } else if !marked {
            warnings.push(format!("Block {} has no cut line on layer 1; its largest shape was taken as the piece", b.name));
        }
    }
    if blocks {
        doc.entities.iter().for_each(&mut count);
    } else {
        let whole = |g: &&Geo| matches!(g, Geo::Poly { pts, closed, .. } if pts.len() > 2 && (*closed || pts[0].dist(pts[pts.len() - 1]) < 1e-6));
        let joined = !doc.entities.iter().any(|g| whole(&g));
        doc.entities.iter().filter(|g| !(whole(g) || joined && matches!(g, Geo::Line { .. }))).for_each(&mut count);
    }
    warnings.extend(left.iter().map(|(what, n)| format!("Left out: {n} {what}")));

    if raw.is_empty() {
        return Err(DxfError("No pattern pieces found in this file.".into()));
    }
    block_names.resize(raw.len(), None);

    let units_used = if units != Units::Auto {
        units
    } else if let Some(u) = detect_units(doc) {
        u
    } else {
        // Heuristic: garment pieces are rarely under 60 mm but often under 60 inches.
        let biggest = raw.iter().map(|r| { let bb = BBox::of(&r.3); bb.width().max(bb.height()) }).fold(0.0, f64::max);
        let guess = if biggest < 60.0 { Units::Inch } else { Units::Mm };
        warnings.push(format!("File does not state its units; guessed {}. Change 'DXF units' and re-import if sizes look wrong.", guess.label()));
        guess
    };
    let k = units_used.to_mm();

    let pieces = raw
        .into_iter()
        .map(|(name, size, quantity, outline, grain)| RawPiece {
            name,
            size,
            quantity: quantity.max(1),
            outline: outline.iter().map(|p| Pt::new(p.x * k, p.y * k)).collect(),
            grain: grain.map(|[a, b]| [Pt::new(a.x * k, a.y * k), Pt::new(b.x * k, b.y * k)]),
        })
        .collect();
    Ok(ImportResult { pieces, units_used, warnings, block_names })
}

pub fn import_file(path: &std::path::Path, units: Units) -> Result<ImportResult, DxfError> {
    let bytes = std::fs::read(path).map_err(|e| DxfError(format!("Cannot read {}: {e}", path.display())))?;
    let doc = parse(&decode(&bytes))?;
    extract_pieces(&doc, units)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AAMA: &str = "0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n8\n1\n2\nFRONT_M\n70\n0\n10\n0\n20\n0\n\
0\nPOLYLINE\n8\n1\n66\n1\n70\n1\n\
0\nVERTEX\n8\n1\n10\n0\n20\n0\n\
0\nVERTEX\n8\n1\n10\n20\n20\n0\n\
0\nVERTEX\n8\n1\n10\n20\n20\n10\n\
0\nVERTEX\n8\n1\n10\n0\n20\n10\n\
0\nSEQEND\n8\n1\n\
0\nLINE\n8\n7\n10\n2\n20\n5\n11\n18\n21\n5\n\
0\nTEXT\n8\n1\n10\n1\n20\n1\n40\n1\n1\nPiece Name: FRONT\n\
0\nTEXT\n8\n1\n10\n1\n20\n1\n40\n1\n1\nSize: M\n\
0\nTEXT\n8\n1\n10\n1\n20\n1\n40\n1\n1\nQuantity: 2\n\
0\nENDBLK\n8\n1\n\
0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
0\nINSERT\n8\n1\n2\nFRONT_M\n10\n0\n20\n0\n\
0\nTEXT\n8\n1\n10\n0\n20\n0\n40\n1\n1\nUnits: ENGLISH\n\
0\nENDSEC\n0\nEOF\n";

    #[test]
    fn reads_aama_block_piece() {
        let doc = parse(AAMA).unwrap();
        let r = extract_pieces(&doc, Units::Auto).unwrap();
        assert_eq!(r.units_used, Units::Inch);
        assert_eq!(r.pieces.len(), 1);
        let p = &r.pieces[0];
        assert_eq!((p.name.as_str(), p.size.as_str(), p.quantity), ("FRONT", "M", 2));
        assert_eq!(p.outline.len(), 4);
        assert!((geom::area(&p.outline) - 200.0 * 25.4 * 25.4).abs() < 1e-6);
        assert!(p.grain.is_some());
    }

    #[test]
    fn chains_loose_lines_into_boundary() {
        let txt = "0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\n0\n10\n0\n20\n0\n11\n100\n21\n0\n\
0\nLINE\n8\n0\n10\n100\n20\n50\n11\n0\n21\n50\n\
0\nLINE\n8\n0\n10\n100\n20\n0\n11\n100\n21\n50\n\
0\nLINE\n8\n0\n10\n0\n20\n50\n11\n0\n21\n0\n\
0\nENDSEC\n0\nEOF\n";
        let r = extract_pieces(&parse(txt).unwrap(), Units::Mm).unwrap();
        assert_eq!(r.pieces.len(), 1);
        assert!((geom::area(&r.pieces[0].outline) - 5000.0).abs() < 1e-6);
    }

    #[test]
    fn rejects_binary() {
        assert!(parse("AutoCAD Binary DXF\r\n\x1a\0").is_err());
    }
}
