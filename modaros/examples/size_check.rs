//! Compares the outlines in every size with those of the older reader, which was checked against
//! Diamino's own output. size_check FILE
use modaros::{geom::Pt, grade, import, mdl::Model, mdl_geom::smooth, model::*};

fn off(p: Pt, l: &[Vec<Pt>]) -> f64 {
    let mut best = f64::INFINITY;
    for w in l.iter().flat_map(|l| l.windows(2)) {
        let (v, u) = (w[1] - w[0], p - w[0]);
        let t = ((u.x * v.x + u.y * v.y) / (v.x * v.x + v.y * v.y).max(1e-12)).clamp(0.0, 1.0);
        best = best.min(p.dist(Pt::new(w[0].x + v.x * t, w[0].y + v.y * t)));
    }
    best
}

fn main() {
    let f = std::env::args().nth(1).expect("file");
    let b = std::sync::Arc::new(std::fs::read(f).expect("read"));
    let m = Model::parse(&b).expect("model");
    for (n, a) in grade::axes(&b, None).iter().enumerate() {
        let (mut most, mut count) = ((0.0, String::new()), 0);
        for z in &a.sizes {
            let p = import::read_size(b.clone(), a.step(z)).expect("size");
            for name in m.piece_names() {
                let mut labels = vec![""; n + 1];
                labels[n] = &z.name;
                let (Ok(o), Some(s)) = (m.outline(&name, &labels), p.sheets.iter().find(|s| s.name == name)) else { continue };
                let lines: Vec<Vec<Pt>> = s.objects.iter().filter_map(|o| if let Shape::Line { pts, closed } = &o.shape { let mut q = pts.clone(); if *closed { q.extend(pts.first().copied()) } Some(smooth(&q).0) } else { None }).collect();
                count += 1;
                let d = o.iter().map(|&q| off(q, &lines)).fold(0.0, f64::max);
                if d > most.0 {
                    most = (d, format!("{name} size {}", z.name));
                }
            }
        }
        println!("{}: {count} outlines compared, furthest apart {:.4} mm {}", a.name, most.0, most.1);
    }
}
