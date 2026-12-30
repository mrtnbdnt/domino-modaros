//! Output for the cutting room: HPGL for pen/inkjet plotters, DXF for cutters and other CAD.

use crate::geom::{BBox, Pt};
use crate::model::Marker;
use std::fmt::Write;

/// HPGL plotter units per millimetre.
const HPGL_PER_MM: f64 = 40.0;

fn hp(v: f64) -> i64 {
    (v * HPGL_PER_MM).round() as i64
}

fn label(m: &Marker, i: usize) -> String {
    let inst = &m.instances[i];
    let d = &m.pieces[inst.def];
    let mut s = d.name.clone();
    if !d.size.is_empty() {
        s.push_str(&format!(" {}", d.size));
    }
    if inst.flipped {
        s.push_str(" (R)");
    }
    s
}

/// HPGL/2 marker: fabric edges, piece outlines, grain lines and labels.
/// Plotter x = marker length, plotter y = fabric width.
pub fn to_hpgl(m: &Marker) -> String {
    let mut out = String::new();
    let len = m.length();
    let _ = write!(out, "IN;SP1;");
    // Fabric edges and marker end.
    let _ = write!(out, "PU0,0;PD{},0;PU0,{};PD{},{};", hp(len), hp(m.fabric_width), hp(len), hp(m.fabric_width));
    let _ = write!(out, "PU{},0;PD{},{};", hp(len), hp(len), hp(m.fabric_width));
    for i in 0..m.instances.len() {
        let Some(shape) = m.placed_shape(i) else { continue };
        let first = shape[0];
        let _ = write!(out, "PU{},{};PD", hp(first.x), hp(first.y));
        let pts: Vec<String> = shape.iter().skip(1).chain(std::iter::once(&first)).map(|p| format!("{},{}", hp(p.x), hp(p.y))).collect();
        let _ = write!(out, "{};", pts.join(","));
        if let Some([a, b]) = m.grain_on_marker(i) {
            let _ = write!(out, "PU{},{};PD{},{};", hp(a.x), hp(a.y), hp(b.x), hp(b.y));
        }
        let bb = BBox::of(&shape);
        let c = Pt::new((bb.min.x + bb.max.x) / 2.0, (bb.min.y + bb.max.y) / 2.0);
        let text: String = label(m, i).chars().filter(|ch| ch.is_ascii() && *ch != ';' && *ch != '\u{3}').collect();
        let _ = write!(out, "PU{},{};SI0.25,0.35;LB{}\u{3};", hp(c.x - 20.0), hp(c.y), text);
    }
    let _ = write!(out, "PU0,0;SP0;");
    out
}

fn dxf_pair(out: &mut String, code: i32, val: impl std::fmt::Display) {
    let _ = writeln!(out, "{code}\n{val}");
}

/// AutoCAD R12 DXF in millimetres. Layers: MARKER (fabric), PIECES, GRAIN, LABELS.
pub fn to_dxf(m: &Marker) -> String {
    let mut out = String::new();
    dxf_pair(&mut out, 0, "SECTION");
    dxf_pair(&mut out, 2, "HEADER");
    dxf_pair(&mut out, 9, "$INSUNITS");
    dxf_pair(&mut out, 70, 4);
    dxf_pair(&mut out, 0, "ENDSEC");
    dxf_pair(&mut out, 0, "SECTION");
    dxf_pair(&mut out, 2, "ENTITIES");

    let poly = |out: &mut String, layer: &str, pts: &[Pt], closed: bool| {
        dxf_pair(out, 0, "POLYLINE");
        dxf_pair(out, 8, layer);
        dxf_pair(out, 66, 1);
        dxf_pair(out, 70, if closed { 1 } else { 0 });
        for p in pts {
            dxf_pair(out, 0, "VERTEX");
            dxf_pair(out, 8, layer);
            dxf_pair(out, 10, format!("{:.3}", p.x));
            dxf_pair(out, 20, format!("{:.3}", p.y));
        }
        dxf_pair(out, 0, "SEQEND");
    };

    let len = m.length();
    let w = m.fabric_width;
    poly(&mut out, "MARKER", &[Pt::new(0.0, 0.0), Pt::new(len, 0.0), Pt::new(len, w), Pt::new(0.0, w)], true);
    for i in 0..m.instances.len() {
        let Some(shape) = m.placed_shape(i) else { continue };
        poly(&mut out, "PIECES", &shape, true);
        if let Some([a, b]) = m.grain_on_marker(i) {
            poly(&mut out, "GRAIN", &[a, b], false);
        }
        let bb = BBox::of(&shape);
        dxf_pair(&mut out, 0, "TEXT");
        dxf_pair(&mut out, 8, "LABELS");
        dxf_pair(&mut out, 10, format!("{:.3}", (bb.min.x + bb.max.x) / 2.0 - 20.0));
        dxf_pair(&mut out, 20, format!("{:.3}", (bb.min.y + bb.max.y) / 2.0));
        dxf_pair(&mut out, 40, 8);
        dxf_pair(&mut out, 1, label(m, i));
    }
    dxf_pair(&mut out, 0, "ENDSEC");
    dxf_pair(&mut out, 0, "EOF");
    out
}

/// Plain-text cutting summary.
pub fn summary(m: &Marker) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Marker: {}", m.name);
    let _ = writeln!(s, "Fabric width: {:.1} mm", m.fabric_width);
    let _ = writeln!(s, "Marker length: {:.1} mm ({:.3} m)", m.length(), m.length() / 1000.0);
    let _ = writeln!(s, "Efficiency: {:.2} %", m.efficiency());
    let _ = writeln!(s, "Lay-up: {} ({} ply per spread)", m.fabric.label(), m.fabric.plies());
    let _ = writeln!(s, "Pieces placed: {} / {}", m.placed_count(), m.instances.len());
    let mut total_cut = 0.0;
    let _ = writeln!(s, "\nPiece\tSize\tQty\tPlaced\tCut\tPerimeter (mm)");
    for (d, p) in m.pieces.iter().enumerate() {
        let placed = m.instances.iter().filter(|i| i.def == d && i.pos.is_some()).count();
        let cut = m.cut_count(d);
        let per = crate::geom::perimeter(&p.outline);
        total_cut += per * placed as f64;
        let _ = writeln!(s, "{}\t{}\t{}\t{}\t{}\t{:.1}", p.name, p.size, p.quantity, placed, cut, per);
    }
    let _ = writeln!(s, "\nCutting length per spread: {:.2} m", total_cut / 1000.0);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::{self, RawPiece, Units};

    fn marker() -> Marker {
        let mut m = Marker { fabric_width: 500.0, ..Default::default() };
        m.add_pieces(&[RawPiece {
            name: "BACK".into(),
            size: "L".into(),
            quantity: 2,
            outline: vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0), Pt::new(100.0, 50.0), Pt::new(0.0, 50.0)],
            grain: Some([Pt::new(10.0, 25.0), Pt::new(90.0, 25.0)]),
        }]);
        m.instances[0].pos = Some(Pt::new(0.0, 0.0));
        m.instances[1].pos = Some(Pt::new(100.0, 0.0));
        m
    }

    #[test]
    fn hpgl_has_pieces_and_labels() {
        let h = to_hpgl(&marker());
        assert!(h.starts_with("IN;"));
        assert_eq!(h.matches("LBBACK L").count(), 2);
        assert!(h.contains("PU4000,0;PD8000,0,8000,2000,4000,2000,4000,0;"));
    }

    #[test]
    fn exported_dxf_reads_back() {
        let d = to_dxf(&marker());
        let doc = dxf::parse(&d).unwrap();
        let r = dxf::extract_pieces(&doc, Units::Mm).unwrap();
        // Marker border + 2 pieces are closed shapes.
        assert_eq!(r.pieces.len(), 3);
    }
}
