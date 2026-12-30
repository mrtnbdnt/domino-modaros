//! AAMA / ASTM D6673 style DXF markers: each piece is a BLOCK (layer 1 boundary, layer 7 grain,
//! "Piece Name:", "Size:", "Quantity:" text) and every placed copy is an INSERT of its block with
//! a position, rotation and mirror. This is the exchange format CAD systems such as Diamino,
//! Gerber AccuMark and Optitex read for pieces and markers.
//!
//! Coordinates are millimetres ("Units: METRIC" and `$INSUNITS` 4).

use crate::dxf::{self, DxfDoc, DxfError, Geo, Units};
use crate::geom::{self, BBox, Pt};
use crate::model::Marker;
use std::fmt::Write;

fn pair(out: &mut String, code: i32, val: impl std::fmt::Display) {
    let _ = writeln!(out, "{code:>3}\n{val}");
}

fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    if s == "-0.0000" { "0.0000".into() } else { s }
}

fn text(out: &mut String, layer: &str, at: Pt, height: f64, s: &str) {
    pair(out, 0, "TEXT");
    pair(out, 8, layer);
    pair(out, 10, num(at.x));
    pair(out, 20, num(at.y));
    pair(out, 30, "0.0");
    pair(out, 40, num(height));
    pair(out, 1, s);
}

fn polyline(out: &mut String, layer: &str, pts: &[Pt], closed: bool) {
    pair(out, 0, "POLYLINE");
    pair(out, 8, layer);
    pair(out, 66, 1);
    pair(out, 10, "0.0");
    pair(out, 20, "0.0");
    pair(out, 30, "0.0");
    pair(out, 70, if closed { 1 } else { 0 });
    for p in pts {
        pair(out, 0, "VERTEX");
        pair(out, 8, layer);
        pair(out, 10, num(p.x));
        pair(out, 20, num(p.y));
        pair(out, 30, "0.0");
    }
    pair(out, 0, "SEQEND");
    pair(out, 8, layer);
}

/// Block names: letters, digits, '-' and '_' only, unique per file.
fn block_names(m: &Marker) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in &m.pieces {
        let raw = if p.size.is_empty() { p.name.clone() } else { format!("{}-{}", p.name, p.size) };
        let mut base: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        if base.is_empty() {
            base = "PIECE".into();
        }
        let mut name = base.clone();
        let mut n = 2;
        while out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            name = format!("{base}_{n}");
            n += 1;
        }
        out.push(name);
    }
    out
}

/// Writes the marker as an AAMA-style DXF: piece blocks plus one INSERT per placed copy.
pub fn export_marker(m: &Marker) -> String {
    let names = block_names(m);
    let mut out = String::new();
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "HEADER");
    pair(&mut out, 9, "$ACADVER");
    pair(&mut out, 1, "AC1009");
    pair(&mut out, 9, "$INSUNITS");
    pair(&mut out, 70, 4);
    pair(&mut out, 9, "$MEASUREMENT");
    pair(&mut out, 70, 1);
    pair(&mut out, 0, "ENDSEC");

    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "BLOCKS");
    for (d, p) in m.pieces.iter().enumerate() {
        pair(&mut out, 0, "BLOCK");
        pair(&mut out, 8, "0");
        pair(&mut out, 2, &names[d]);
        pair(&mut out, 70, 0);
        pair(&mut out, 10, "0.0");
        pair(&mut out, 20, "0.0");
        pair(&mut out, 30, "0.0");
        pair(&mut out, 3, &names[d]);
        polyline(&mut out, "1", &p.outline, true);
        if let Some([a, b]) = p.grain {
            pair(&mut out, 0, "LINE");
            pair(&mut out, 8, "7");
            pair(&mut out, 10, num(a.x));
            pair(&mut out, 20, num(a.y));
            pair(&mut out, 30, "0.0");
            pair(&mut out, 11, num(b.x));
            pair(&mut out, 21, num(b.y));
            pair(&mut out, 31, "0.0");
        }
        let bb = BBox::of(&p.outline);
        let at = Pt::new(bb.min.x + bb.width() * 0.1, bb.min.y + bb.height() * 0.5);
        let h = 5.0;
        text(&mut out, "1", at, h, &format!("Piece Name: {}", p.name));
        text(&mut out, "1", at - Pt::new(0.0, h * 1.6), h, &format!("Size: {}", p.size));
        text(&mut out, "1", at - Pt::new(0.0, h * 3.2), h, &format!("Quantity: {}", p.quantity));
        pair(&mut out, 0, "ENDBLK");
        pair(&mut out, 8, "0");
    }
    pair(&mut out, 0, "ENDSEC");

    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "ENTITIES");
    let len = m.length();
    let w = m.fabric_width;
    let top = Pt::new(0.0, w + 20.0);
    text(&mut out, "1", top + Pt::new(0.0, 48.0), 8.0, &format!("Style Name: {}", m.name));
    text(&mut out, "1", top + Pt::new(0.0, 36.0), 8.0, &format!("Marker Name: {}", m.name));
    text(&mut out, "1", top + Pt::new(0.0, 24.0), 8.0, "Units: METRIC");
    text(&mut out, "1", top + Pt::new(0.0, 12.0), 8.0, &format!("Fabric Width: {}", num(w)));
    text(&mut out, "1", top, 8.0, &format!("Marker Length: {}", num(len)));
    polyline(&mut out, "MARKER", &[Pt::new(0.0, 0.0), Pt::new(len, 0.0), Pt::new(len, w), Pt::new(0.0, w)], true);
    for i in 0..m.instances.len() {
        let Some((at, sy, angle)) = insert_params(m, i) else { continue };
        pair(&mut out, 0, "INSERT");
        pair(&mut out, 8, "0");
        pair(&mut out, 2, &names[m.instances[i].def]);
        pair(&mut out, 10, num(at.x));
        pair(&mut out, 20, num(at.y));
        pair(&mut out, 30, "0.0");
        pair(&mut out, 41, "1.0");
        pair(&mut out, 42, num(sy));
        pair(&mut out, 43, "1.0");
        pair(&mut out, 50, num(angle));
    }
    pair(&mut out, 0, "ENDSEC");
    pair(&mut out, 0, "EOF");
    out
}

/// INSERT parameters (insertion point, y scale, rotation in degrees) that reproduce copy `i`.
fn insert_params(m: &Marker, i: usize) -> Option<(Pt, f64, f64)> {
    let inst = &m.instances[i];
    let outline = &m.pieces[inst.def].outline;
    let first = *outline.first()?;
    // The model maps p -> R(angle) * F(p) + offset; F mirrors y when flipped.
    let angle = m.angle_deg(i);
    let sy = if inst.flipped { -1.0 } else { 1.0 };
    let placed_first = m.to_marker(i, first)?;
    let moved_first = geom::turn(first, 0, inst.flipped, angle);
    Some((placed_first - moved_first, sy, angle))
}

/// Reads an AAMA-style marker (piece blocks placed with INSERT). Returns `Ok(None)` when the file
/// has pieces but no placements (a plain pattern file), so the caller can import pieces instead.
pub fn import_marker(doc: &DxfDoc, units: Units) -> Result<Option<(Marker, Vec<String>)>, DxfError> {
    let inserts: Vec<(&str, Pt, f64, f64, f64)> = doc
        .entities
        .iter()
        .filter_map(|g| match g {
            Geo::Insert { block, at, sx, sy, angle_deg } => Some((block.as_str(), *at, *sx, *sy, *angle_deg)),
            _ => None,
        })
        .collect();
    // Pattern files also INSERT each piece once just to display it, so placements alone do not
    // make a marker: require marker text fields or a block placed more than once.
    let marker_text = ["Marker Name", "Fabric Width", "Marker Width", "Marker Length"].iter().any(|k| entity_text(doc, k).is_some());
    let repeated = inserts.iter().enumerate().any(|(n, a)| inserts[..n].iter().any(|b| b.0.eq_ignore_ascii_case(a.0)));
    if inserts.is_empty() || !(marker_text || repeated) {
        return Ok(None);
    }
    let r = dxf::extract_pieces(doc, units)?;
    let k = r.units_used.to_mm();
    let block_of = |name: &str| r.block_names.iter().position(|b| b.as_deref().is_some_and(|b| b.eq_ignore_ascii_case(name)));
    if !inserts.iter().any(|ins| block_of(ins.0).is_some()) {
        return Ok(None);
    }

    let mut warnings = r.warnings.clone();
    let mut m = Marker::default();
    if let Some(n) = entity_text(doc, "Marker Name").or_else(|| entity_text(doc, "Style Name")) {
        m.name = n;
    }
    for (d, raw) in r.pieces.iter().enumerate() {
        let placed = inserts.iter().filter(|ins| block_of(ins.0) == Some(d)).count() as u32;
        let mut raw = raw.clone();
        raw.quantity = raw.quantity.max(placed).max(1);
        m.add_pieces(&[raw]);
    }

    let mut next_copy = vec![0u32; m.pieces.len()];
    let mut skipped = 0;
    for (name, at, sx, sy, angle) in &inserts {
        let Some(d) = block_of(name) else {
            skipped += 1;
            continue;
        };
        let bname = r.block_names[d].as_deref().unwrap_or_default();
        let base = doc.blocks.iter().find(|b| b.name == bname).map(|b| b.base).unwrap_or_default();
        let base = Pt::new(base.x * k, base.y * k);
        let at = Pt::new(at.x * k, at.y * k);
        let (s, c) = angle.to_radians().sin_cos();
        let place = |p: Pt| {
            let q = Pt::new((p.x - base.x) * sx, (p.y - base.y) * sy);
            at + Pt::new(q.x * c - q.y * s, q.x * s + q.y * c)
        };
        let raw_outline = &r.pieces[d].outline;
        let placed: Vec<Pt> = raw_outline.iter().map(|&p| place(p)).collect();

        // Match the placed outline with the stored outline (same point order) to recover the
        // orientation: mirror from the scale signs, angle from the longest chord.
        let def_outline = &m.pieces[d].outline;
        let flipped = sx * sy < 0.0;
        let j = (1..def_outline.len())
            .max_by(|&a, &b| def_outline[a].dist(def_outline[0]).partial_cmp(&def_outline[b].dist(def_outline[0])).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(1);
        let v = geom::turn(def_outline[j], 0, flipped, 0.0) - geom::turn(def_outline[0], 0, flipped, 0.0);
        let w = placed[j] - placed[0];
        let theta = (v.x * w.y - v.y * w.x).atan2(v.x * w.x + v.y * w.y).to_degrees();
        let quarter = (theta / 90.0).round();
        let mut tilt = theta - quarter * 90.0;
        if tilt.abs() < 1e-6 {
            tilt = 0.0;
        }
        let rot = quarter.rem_euclid(4.0) as u8;

        let copy = next_copy[d];
        next_copy[d] += 1;
        if let Some(inst) = m.instances.iter_mut().find(|x| x.def == d && x.copy == copy) {
            inst.flipped = flipped;
            inst.rot = rot;
            inst.tilt = tilt;
            inst.pos = Some(BBox::of(&placed).min);
        }
    }
    if skipped > 0 {
        warnings.push(format!("{skipped} placements refer to blocks that are not pieces and were skipped."));
    }

    let width_text = entity_text(doc, "Fabric Width").or_else(|| entity_text(doc, "Marker Width")).and_then(|t| t.parse::<f64>().ok());
    let border = doc.entities.iter().find_map(|g| match g {
        Geo::Poly { pts, closed: true, .. } if pts.len() >= 4 => Some(BBox::of(pts).height()),
        _ => None,
    });
    let max_y = (0..m.instances.len()).filter_map(|i| m.placed_shape(i)).map(|s| BBox::of(&s).max.y).fold(0.0, f64::max);
    m.fabric_width = width_text.or(border).map(|w| w * k).unwrap_or(max_y).max(max_y);
    Ok(Some((m, warnings)))
}

fn entity_text(doc: &DxfDoc, key: &str) -> Option<String> {
    doc.entities.iter().find_map(|g| match g {
        Geo::Text { text } if text.to_ascii_lowercase().starts_with(&key.to_ascii_lowercase()) => {
            Some(text[key.len()..].trim_start_matches([':', ' ']).trim().to_string())
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::RawPiece;

    fn sample() -> Marker {
        let mut m = Marker { name: "Test marker".into(), fabric_width: 800.0, allow_flip: true, ..Default::default() };
        let l_shape = vec![Pt::new(0.0, 0.0), Pt::new(300.0, 0.0), Pt::new(300.0, 80.0), Pt::new(120.0, 80.0), Pt::new(120.0, 200.0), Pt::new(0.0, 200.0)];
        m.add_pieces(&[
            RawPiece { name: "FRONT".into(), size: "M".into(), quantity: 4, outline: l_shape, grain: Some([Pt::new(20.0, 20.0), Pt::new(60.0, 120.0)]) },
            RawPiece { name: "CUFF".into(), size: "M".into(), quantity: 2, outline: vec![Pt::new(0.0, 0.0), Pt::new(90.0, 0.0), Pt::new(90.0, 40.0), Pt::new(0.0, 40.0)], grain: None },
        ]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].flipped = true;
        m.instances[1].pos = Some(Pt::new(400.0, 0.0));
        m.instances[2].rot = 2;
        m.instances[2].tilt = 3.5;
        m.instances[2].pos = Some(Pt::new(0.0, 400.0));
        m.instances[4].rot = 1;
        m.instances[4].pos = Some(Pt::new(800.0, 10.0));
        // instances[3] and [5] stay in the chart.
        m
    }

    #[test]
    fn marker_round_trips_through_aama_dxf() {
        let m = sample();
        let text = export_marker(&m);
        assert!(text.contains("Piece Name: FRONT") && text.contains("INSERT"));
        let doc = dxf::parse(&text).unwrap();
        let (back, warnings) = import_marker(&doc, Units::Auto).unwrap().expect("is a marker");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.pieces.len(), 2);
        assert_eq!(back.name, "Test marker");
        assert!((back.fabric_width - 800.0).abs() < 1e-3);
        assert_eq!(back.instances.len(), m.instances.len());
        assert_eq!(back.placed_count(), m.placed_count());
        assert!((back.length() - m.length()).abs() < 1e-3, "{} vs {}", back.length(), m.length());
        assert!((back.efficiency() - m.efficiency()).abs() < 1e-3);

        // Every placed copy lands on exactly the same outline.
        for d in 0..2 {
            let a: Vec<usize> = (0..m.instances.len()).filter(|&i| m.instances[i].def == d && m.instances[i].pos.is_some()).collect();
            let b: Vec<usize> = (0..back.instances.len()).filter(|&i| back.instances[i].def == d && back.instances[i].pos.is_some()).collect();
            assert_eq!(a.len(), b.len());
            for (&i, &j) in a.iter().zip(&b) {
                let (sa, sb) = (m.placed_shape(i).unwrap(), back.placed_shape(j).unwrap());
                let worst = sa.iter().map(|p| sb.iter().map(|q| q.dist(*p)).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
                assert!(worst < 1e-2, "copy {i}: off by {worst}");
                assert_eq!(m.instances[i].flipped, back.instances[j].flipped);
                let (ga, gb) = (m.grain_on_marker(i), back.grain_on_marker(j));
                if let (Some([a0, a1]), Some([b0, b1])) = (ga, gb) {
                    assert!(a0.dist(b0) < 1e-2 && a1.dist(b1) < 1e-2, "grain differs");
                }
            }
        }
    }

    #[test]
    fn pattern_file_without_inserts_is_not_a_marker() {
        let mut m = sample();
        for i in &mut m.instances {
            i.pos = None;
        }
        let doc = dxf::parse(&export_marker(&m)).unwrap();
        assert!(import_marker(&doc, Units::Auto).unwrap().is_none());
        // ...but its pieces still import as a pattern.
        let r = dxf::extract_pieces(&doc, Units::Auto).unwrap();
        assert_eq!(r.pieces.len(), 2);
        assert_eq!(r.units_used, Units::Mm);
    }

    #[test]
    fn pattern_file_that_displays_each_piece_once_is_not_a_marker() {
        // Typical AAMA pattern: every block inserted once, no marker fields.
        let m = sample();
        let text = export_marker(&m);
        let mut doc = dxf::parse(&text).unwrap();
        doc.entities.retain(|g| !matches!(g, Geo::Text { .. }));
        let mut seen = Vec::new();
        doc.entities.retain(|g| match g {
            Geo::Insert { block, .. } if seen.contains(block) => false,
            Geo::Insert { block, .. } => {
                seen.push(block.clone());
                true
            }
            _ => true,
        });
        assert!(import_marker(&doc, Units::Auto).unwrap().is_none());
        // The shipped sample pattern opens as pieces too.
        let sample_path = concat!(env!("CARGO_MANIFEST_DIR"), "/samples/demo-shirt-aama.dxf");
        if let Ok(bytes) = std::fs::read(sample_path) {
            let doc = dxf::parse(&dxf::decode(&bytes)).unwrap();
            assert!(import_marker(&doc, Units::Auto).unwrap().is_none());
        }
    }

    #[test]
    fn block_names_are_unique_and_safe() {
        let mut m = sample();
        m.pieces[1].name = "FRONT".into();
        let n = block_names(&m);
        assert_eq!(n, vec!["FRONT-M".to_string(), "FRONT-M_2".to_string()]);
    }
}
