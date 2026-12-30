//! Changes the grading of every point of the models, one at a time, and reads it back. Nothing is saved.
//! grade_check FILE...
use modaros::{edit::*, grade, import, model::*, store::Store};
use std::collections::BTreeMap;

fn forward(b: &[u8]) -> usize {
    let s = Store::parse(b).expect("parse");
    s.forward_links()
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    std::thread::scope(|t| {
        for part in files.chunks(files.len().div_ceil(8).max(1)) {
            t.spawn(move || part.iter().for_each(|f| check(f)));
        }
    });
}

fn check(f: &str) {
    let b = std::fs::read(f).expect("read");
    let fwd = forward(&b);
    let p = import::read(b.clone(), "t").expect("open");
    let mut said: BTreeMap<String, usize> = BTreeMap::new();
    let (mut ok, mut new, mut wrong, mut seen) = (0, 0, 0, std::collections::HashSet::new());
    let base: Vec<f64> = p.sheets.iter().map(|s| s.bounds().width()).collect();
    for s in &p.sheets {
        let axes = grade::axes(&b, s.from);
        for q in s.objects.iter().filter_map(|o| if let Shape::Line { pts, .. } = &o.shape { Some(pts) } else { None }).flatten() {
            let Some(k) = q.rec.filter(|k| seen.insert(*k)) else { continue };
            let mut last = String::from("no sizes");
            for a in &axes {
                let old = match grade::rule(&b, k, a) {
                    Ok(r) => r,
                    Err(e) => {
                        last = e;
                        continue;
                    }
                };
                last.clear();
                new += usize::from(old.is_none());
                let mut want = old.unwrap_or_else(|| a.sizes.iter().map(|z| grade::Move { step: z.step, x: 0.0, y: 0.0 }).collect());
                let n = want.iter().rposition(|m| m.step != 0.0).expect("a size");
                want[n].x += 3.0;
                want[n].y -= 1.5;
                let mut e = p.clone();
                match e.set_grading(Picked { sheet: s.id, at: At::Rec(k) }, a, &want) {
                    Err(w) => last = w,
                    Ok(g) => {
                        ok += 1;
                        let (nb, nk) = e.record(g).expect("record");
                        let got = grade::rule(&nb, nk, a).ok().flatten().unwrap_or_default();
                        let same = got.len() == want.len() && got.iter().zip(&want).all(|(g, w)| (g.x - w.x).abs() < 2e-3 && (g.y - w.y).abs() < 2e-3);
                        let still = e.sheets.iter().zip(&base).all(|(s, w)| (s.bounds().width() - w).abs() < 1e-9);
                        let clean = ok % 20 != 0 || forward(&nb) == fwd;
                        if !(same && still && clean) {
                            wrong += 1;
                            if wrong < 3 {
                                println!("  {f} record {k}: same {same} base still {still} order {clean}\n   {want:?}\n   {got:?}");
                            }
                        }
                    }
                }
                break;
            }
            if !last.is_empty() {
                *said.entry(last.chars().take(70).collect()).or_default() += 1;
            }
        }
    }
    println!("{f}: changed {ok} ({new} new rules), wrong {wrong}, refused {said:?}");
}
