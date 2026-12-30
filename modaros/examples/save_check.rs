//! Opens models, draws a curve on each, and runs the check that comes before an `.MDL` is saved. Nothing is
//! written. save_check FILE...
use modaros::{geom::Pt, import, mdl_file, model::*};

fn main() {
    for f in std::env::args().skip(1) {
        let mut p = import::read(std::fs::read(&f).expect("read"), "t").expect("open");
        let bytes = |p: &Pattern| p.source.as_ref().unwrap().bytes.to_vec();
        let t = std::time::Instant::now();
        let plain = mdl_file::check(&p, bytes(&p));
        let ms = t.elapsed().as_millis();
        let s = p.sheets[0].id;
        let q = p.sheets[0].objects.iter().find_map(|o| match &o.shape { Shape::Line { pts, .. } if pts[0].rec.is_some() => Some(pts[0].at), _ => None }).expect("a line");
        let through = [(0., 0.), (30., 20.), (70., 25.), (110., 0.)].map(|(x, y)| p.spot(s, q + Pt::new(x, y), 1e-3));
        let drawn = p.add_line(&through).and_then(|()| mdl_file::check(&p, bytes(&p)));
        println!("{f}: unchanged {plain:?} ({ms} ms), with a curve {drawn:?}, left out {:?}, outlines compared with the older reader {}", mdl_file::left_out(&p), mdl_file::covered(&bytes(&p)));
    }
}
