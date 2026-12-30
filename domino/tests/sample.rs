//! End-to-end: import the demo DXF-AAMA shirt, auto-nest it, export it.

use domino::{dxf, export, model::Marker, nest};

#[test]
fn demo_shirt_imports_nests_and_exports() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/demo-shirt-aama.dxf");
    let r = dxf::import_file(&path, dxf::Units::Auto).expect("import");
    assert_eq!(r.units_used, dxf::Units::Mm);
    assert_eq!(r.pieces.len(), 21, "7 pieces x 3 sizes");

    let mut m = Marker { fabric_width: 1500.0, ..Default::default() };
    m.add_pieces(&r.pieces);
    assert_eq!(m.instances.len(), 14 * 3);

    let rep = nest::auto_nest(&mut m, nest::NestOptions::default());
    println!("nested {} copies in {} ms, length {:.0} mm, efficiency {:.1} %", rep.placed, rep.millis, m.length(), m.efficiency());
    assert!(rep.not_placed.is_empty());
    assert!(m.problems().iter().all(|b| !b), "no overlaps");
    assert!(m.efficiency() > 60.0);

    assert!(export::to_hpgl(&m).contains("LBFRONT M"));
    assert!(export::to_dxf(&m).contains("PIECES"));
}
