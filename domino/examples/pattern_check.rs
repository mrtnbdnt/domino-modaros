//! Opens patterns as Domino does, takes one garment in every size of each cloth, places everything and looks for
//! overlaps. pattern_check FILE...
use domino::{export, model::Marker, nest, pattern};

fn main() {
    let want_picture = std::env::var_os("PICTURE");
    for f in std::env::args().skip(1) {
        let mut s = match pattern::open(f.as_ref()) {
            Ok(s) => s,
            Err(e) => {
                println!("{f}: {e}");
                continue;
            }
        };
        s.sizes.iter_mut().for_each(|z| z.garments = 1);
        for cloth in s.fabrics.clone() {
            s.fabric = cloth.clone();
            let mut m = Marker { fabric_width: 1500.0, ..Default::default() };
            let said = match s.add_to(&mut m) {
                Err(e) => e,
                Ok(n) => {
                    let t = std::time::Instant::now();
                    nest::auto_nest(&mut m, Default::default());
                    let bad = m.problems().iter().filter(|b| **b).count();
                    format!("{n} of {} pieces, {} placed, {bad} overlap, {:.2} m, {:.0}% used, {:.1} s", s.copies(), m.placed_count(), m.length() / 1000.0, m.efficiency(), t.elapsed().as_secs_f32())
                }
            };
            println!("{} cloth {cloth}: {said} {}", s.name, s.warnings.join("; "));
            if let Some(p) = &want_picture {
                std::fs::write(p, export::to_dxf(&m)).expect("written");
            }
        }
    }
}
