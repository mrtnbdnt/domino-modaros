//! Cuts every piece of a model out again, from the drawing it was cut from, and compares the new outline with the
//! old one in every size. cut_check FILE...
use modaros::{geom, import, mdl_file, model::*};
use std::collections::HashMap;

fn main() {
    for f in std::env::args().skip(1) {
        let p = import::open(f.as_ref()).expect("model");
        let (mut same, mut other, mut differ, mut said) = (0, 0, Vec::new(), HashMap::<String, usize>::new());
        for piece in p.sheets.iter().filter(|s| s.piece.is_some()) {
            let q = piece.piece.as_ref().unwrap();
            let path: Vec<geom::Pt> = q.sides.iter().flat_map(|s| s[..s.len() - 1].to_vec()).collect();
            // The drawing holds the lines of the sides.
            let has = |s: &&Sheet| {
                let l: Vec<_> = s.objects.iter().filter(|o| o.rec.is_some()).filter_map(|o| if let Shape::Line { pts, .. } = &o.shape { Some(pts) } else { None }).collect();
                q.sides.iter().all(|d| [d[0], d[d.len() - 1]].iter().all(|e| l.iter().any(|l| modaros::mdl_geom::smooth(l).0.windows(2).any(|w| geom::segment_distance(*e, w[0], w[1]) < 0.2))))
            };
            let Some(sheet) = p.sheets.iter().filter(|s| s.from != Some(q.rec)).chain([piece]).find(has) else { continue };
            // Every area of the drawing that lies in the piece.
            let places: Vec<geom::Pt> = p.areas(sheet.id).iter().filter_map(|a| geom::interior_point(a)).filter(|q| geom::point_in_polygon(*q, &path)).collect();
            let whole = p.area_around(sheet.id, &places).map(|s| geom::area(&s.iter().flat_map(|s| s.1.pts[..s.1.pts.len() - 1].to_vec()).collect::<Vec<_>>()));
            if !whole.as_ref().is_ok_and(|a| (a - geom::area(&path)).abs() < 0.0003 * geom::area(&path)) {
                // The drawing does not hold this outline: a side is cut by hand, or a line stops short.
                other += 1;
                continue;
            }
            let mut n = p.clone();
            match n.cut_out(sheet.id, &places, "cut again") {
                Err(e) => *said.entry(e).or_default() += 1,
                Ok(()) => {
                    let sew = |p: &Pattern, name: &str| p.sheets.iter().filter_map(|s| s.piece.as_ref().filter(|_| s.name == name)).map(|q| geom::area(&q.sides.iter().flat_map(|s| s[..s.len() - 1].to_vec()).collect::<Vec<_>>())).next();
                    let src = n.source.as_ref().unwrap().bytes.clone();
                    let axis = modaros::grade::axes(&src, None).remove(0);
                    let mut most: f64 = 0.0;
                    for z in &axis.sizes {
                        let r = import::read_size(src.clone(), axis.step(z)).expect("size");
                        most = most.max(sew(&r, "cut again").zip(sew(&r, &piece.name)).map_or(1.0, |(a, b)| (a - b).abs() / b));
                    }
                    let read = mdl_file::check(&n, src.to_vec());
                    if most < 0.005 && read.is_ok() { same += 1 } else { differ.push(format!("{} {:.1}% {read:?}", piece.name, most * 100.0)) }
                }
            }
        }
        println!("{f}: {same} the same in every size, {other} not in the drawing, {} WRONG: {differ:?} {said:?}", differ.len());
    }
}
