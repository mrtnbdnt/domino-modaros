//! Gives lines of a model another seam allowance and checks that only that changed, in every size.
//! seam_check FILE...
use modaros::{import, mdl_file, model::*};

fn main() {
    for f in std::env::args().skip(1) {
        let p = import::open(f.as_ref()).expect("model");
        let lines: Vec<(Id, modaros::geom::Pt)> = p
            .sheets
            .iter()
            .filter_map(|s| s.objects.iter().find_map(|o| match &o.shape {
                Shape::Line { pts, .. } if o.rec.is_some() => Some((s.id, pts[0].at)),
                _ => None,
            }))
            .collect();
        let (mut done, mut wrong) = (0, Vec::new());
        for &(sheet, at) in lines.iter().step_by((lines.len() / 4).max(1)) {
            let mut q = p.clone();
            match q.set_seam(sheet, at, 0.5, (12.5, 17.5)) {
                Err(e) => wrong.push(e),
                Ok(()) => {
                    done += 1;
                    if q.seam_at(sheet, at, 0.5) != Ok((12.5, 17.5)) {
                        wrong.push("not read back".into());
                    }
                    if p.sheets.iter().zip(&q.sheets).any(|(a, b)| a.objects.len() != b.objects.len() || a.objects.iter().zip(&b.objects).any(|(a, b)| a.shape.points() != b.shape.points())) {
                        wrong.push("a line moved".into());
                    }
                    if let Err(e) = q.source.as_ref().map_or(Ok(()), |s| mdl_file::check(&q, s.bytes.to_vec())) {
                        wrong.push(e);
                    }
                }
            }
        }
        println!("{f}: {done} set, wrong {} {wrong:?}", wrong.len());
    }
}
