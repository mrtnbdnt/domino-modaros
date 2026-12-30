//! Opens models, writes them back unchanged, then moves every point that can be moved, one at a time.
//! Nothing is saved. edit_check FILE...
use modaros::{edit::*, geom::Pt, import, model::*, store::Store};
use std::collections::BTreeMap;

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    std::thread::scope(|t| {
        for part in files.chunks(files.len().div_ceil(6).max(1)) {
            t.spawn(move || part.iter().for_each(|f| check(f)));
        }
    });
}

fn check(f: &str) {
    let b = std::fs::read(f).expect("read");
    let same = Store::parse(&b).map(|s| s.bytes() == b);
    let p = import::read(b, "t").expect("open");
    let mut said: BTreeMap<String, usize> = BTreeMap::new();
    let (mut ok, mut wrong, mut slow) = (0, 0, 0.0f64);
    let mut seen = std::collections::HashSet::new();
    for s in &p.sheets {
        for o in &s.objects {
            let Shape::Line { pts, .. } = &o.shape else { continue };
            for q in pts {
                let Some(k) = q.rec.filter(|k| seen.insert(*k)) else { continue };
                let mut e = p.clone();
                let t = std::time::Instant::now();
                let pick = Picked { sheet: s.id, at: At::Rec(k) };
                match e.move_point(pick, Pt::new(1.0, 0.5)) {
                    Ok(()) => {
                        ok += 1;
                        let to = e.position(pick);
                        wrong += usize::from(to.is_none_or(|to| to.dist(q.at + Pt::new(1.0, 0.5)) > 1e-3));
                    }
                    Err(w) => *said.entry(w.chars().take(60).collect()).or_default() += 1,
                }
                slow = slow.max(t.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }
    println!("{f}: same {same:?}, moved {ok}, in the wrong place {wrong}, slowest {slow:.0} ms, refused {said:?}");
}
