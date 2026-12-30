//! Reads a Modaris / Diamino model file and, optionally, compares its pieces with outlines dumped
//! from Diamino (`diamino_check ... dump FILE`):
//! `cargo run --example mdl_check -- MODEL.MDL [DUMP.tsv SIZE=LABEL,LABEL ...]`
//! e.g. `... PANTALON.MDL dump.tsv 38=38,10 42=42,5` (size 38 is size 38, conformation 10).

use domino::geom::{normalize, BBox, Pt};
use domino::mdl::Model;

fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p.x - a.x) * dx + (p.y - a.y) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(Pt::new(a.x + t * dx, a.y + t * dy))
}

fn poly_dist(p: Pt, q: &[Pt]) -> f64 {
    (0..q.len()).map(|k| seg_dist(p, q[k], q[(k + 1) % q.len()])).fold(f64::MAX, f64::min)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read model");
    let m = Model::parse(&bytes).unwrap_or_else(|e| panic!("{e}"));
    println!("pieces: {:?}", m.piece_names());
    let Some(dump) = args.get(2) else { return };
    let sizes: Vec<(String, Vec<String>)> = args[3..]
        .iter()
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.to_string(), v.split(',').map(str::to_string).collect())))
        .collect();
    let mut worst = 0.0f64;
    for line in std::fs::read_to_string(dump).expect("read dump").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let Some((_, labels)) = sizes.iter().find(|(k, _)| k == f[1]) else { continue };
        let theirs: Vec<Pt> = f[2..]
            .iter()
            .filter_map(|p| p.split_once(' ').map(|(x, y)| Pt::new(x.parse().unwrap(), y.parse().unwrap())))
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        match m.outline(f[0], &labels) {
            Ok(o) => {
                let ours = normalize(&o);
                let theirs = normalize(&theirs);
                let d = theirs.iter().map(|&p| poly_dist(p, &ours)).chain(ours.iter().map(|&p| poly_dist(p, &theirs))).fold(0.0, f64::max);
                let (a, b) = (BBox::of(&ours), BBox::of(&theirs));
                worst = worst.max(d);
                println!(
                    "{:10} {:3}: {:4} points, {:7.1} x {:6.1} mm (Diamino {:7.1} x {:6.1}), largest gap {:.2} mm",
                    f[0],
                    f[1],
                    ours.len(),
                    a.width(),
                    a.height(),
                    b.width(),
                    b.height(),
                    d
                );
            }
            Err(e) => println!("{:10} {:3}: {e}", f[0], f[1]),
        }
    }
    println!("largest gap overall: {worst:.2} mm");
}
