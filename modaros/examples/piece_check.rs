//! Gives every piece of a model a new grain line, new quantities and a notch, one after the other, and checks that
//! this piece has them and that all others stay as they were.
use modaros::cloth;
use modaros::geom::Pt;
use modaros::model::*;

type Seen = (String, Vec<Shape>, Lies, u32, u32, String);

fn all(p: &Pattern) -> Vec<Seen> {
    let q = p.quantities().unwrap_or_default();
    p.sheets
        .iter()
        .filter_map(|s| {
            let c = q.iter().find(|q| q.sheet == s.id)?;
            let shapes = s.objects.iter().filter(|o| matches!(o.shape, Shape::Grain { .. } | Shape::Notch { .. })).map(|o| o.shape.clone()).collect();
            Some((s.name.clone(), shapes, s.piece.as_ref()?.lies, c.single, c.pairs, c.fabric.clone()))
        })
        .collect()
}

fn main() {
    for f in std::env::args().skip(1) {
        let p = modaros::import::open(f.as_ref()).expect("opens");
        let was = all(&p);
        let (mut good, mut said, mut wrong) = (0, std::collections::BTreeMap::<String, usize>::new(), Vec::new());
        let pieces: Vec<Id> = p.quantities().unwrap_or_default().iter().map(|q| q.sheet).collect();
        for (n, &id) in pieces.iter().enumerate() {
            let side = p.sheet(id).and_then(|s| s.piece.clone()).expect("piece").sides[0].clone();
            let (a, b) = (side[0], side[side.len() - 1]);
            let mid = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            let mut q = p.clone();
            if let Err(e) = q.set_grain(id, mid, Pt::new(mid.x + 30.0, mid.y + 80.0)) {
                *said.entry(format!("grain: {e}")).or_default() += 1;
                continue;
            }
            let mut l = q.quantities().expect("quantities");
            (l[n].single, l[n].pairs, l[n].fabric) = (3, 2, "TST".into());
            if let Err(e) = q.set_quantities(&l) {
                *said.entry(format!("quantity: {e}")).or_default() += 1;
                continue;
            }
            let now = all(&q);
            let turn = 80f64.atan2(30.0);
            let mut ok = now.len() == was.len() && (now[n].3, now[n].4, now[n].5.as_str()) == (3, 2, "TST") && (now[n].2.grain - turn).abs() < 1e-4;
            ok &= now.iter().zip(&was).enumerate().all(|(k, (a, b))| k == n || a == b);
            // What is written must read back the same in every size.
            ok &= modaros::mdl_file::check(&q, q.source.as_ref().expect("model").bytes.to_vec()).is_ok();
            let at = side[side.len() / 2];
            let at = if side.len() == 2 { mid } else { at };
            match q.add_notch(id, at, 2.0) {
                Ok(()) => {
                    let then = all(&q);
                    let more = |k: usize| then[k].1.len() - now[k].1.len();
                    ok &= more(n) == 1 && (0..now.len()).all(|k| k == n || p.sheets.iter().any(|s| s.name == now[k].0 && s.from != s.piece.as_ref().map(|q| q.rec)) || more(k) == 0);
                }
                Err(e) => *said.entry(format!("notch: {e}")).or_default() += 1,
            }
            if ok { good += 1 } else { wrong.push(now[n].0.clone()) }
        }
        let markers = cloth::parts(&p, &[]).is_ok();
        println!("{}: {} pieces, {good} right, {} WRONG {wrong:?} {said:?} {markers}", f.rsplit('/').next().unwrap_or(&f), pieces.len(), wrong.len());
    }
}
