//! Opens models and tries every kind of drawing on their lines: adds a point, a notch and a straight line, deletes
//! them again, and deletes the points that are there. Nothing is saved. draw_check FILE...
use modaros::{geom::Pt, grade, import, model::*, store::Store};
use std::collections::BTreeMap;

/// At most this many lines of a model are tried.
const LINES: usize = 40;

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    std::thread::scope(|t| {
        for n in 0..6 {
            let files = &files;
            t.spawn(move || files.iter().skip(n).step_by(6).for_each(|f| check(f)));
        }
    });
}

/// Largest distance between the outlines and notches of two versions of a model, over the smallest and largest size.
fn apart(a: &Pattern, b: &Pattern) -> f64 {
    let bytes = |p: &Pattern| p.source.as_ref().unwrap().bytes.clone();
    let mut worst = shapes_apart(a, b);
    for axis in grade::axes(&bytes(a), a.sheets[0].from) {
        for z in axis.sizes.iter().take(1).chain(axis.sizes.last()) {
            let read = |p: &Pattern| import::read_size(bytes(p), axis.step(z)).unwrap();
            worst = worst.max(shapes_apart(&read(a), &read(b)));
        }
    }
    worst
}

fn shapes_apart(a: &Pattern, b: &Pattern) -> f64 {
    let mut worst = 0.0f64;
    for (s, t) in a.sheets.iter().zip(&b.sheets) {
        let spots = |s: &Sheet| s.objects.iter().filter_map(|o| match o.shape { Shape::Notch { at, .. } => Some(at), Shape::Point(at) => Some(at), _ => None }).collect::<Vec<_>>();
        let (p, q) = (spots(s), spots(t));
        worst = worst.max(if p.len() == q.len() { p.iter().zip(&q).map(|(p, q)| p.dist(*q)).fold(0.0, f64::max) } else { f64::INFINITY });
    }
    if a.sheets.len() == b.sheets.len() { worst } else { f64::INFINITY }
}

fn check(f: &str) {
    let b = std::fs::read(f).expect("read");
    let p = import::read(b.clone(), "t").expect("open");
    let mut said: BTreeMap<String, usize> = BTreeMap::new();
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    let mut worst: BTreeMap<&str, f64> = BTreeMap::new();
    let now = |p: &Pattern| p.source.as_ref().unwrap().bytes.to_vec();
    let forward = Store::parse(&b).unwrap().forward_links();
    let lines: Vec<(Id, Vec<LinePt>)> = p.sheets.iter().flat_map(|s| s.objects.iter().filter_map(move |o| match &o.shape {
        Shape::Line { pts, .. } if pts.iter().all(|q| q.rec.is_some()) => Some((s.id, pts.clone())),
        _ => None,
    })).collect();
    let few = lines.len().div_ceil(LINES).max(1);
    let mut no = |what: &str, e: String| *said.entry(format!("{what}: {}", e.chars().take(70).collect::<String>())).or_default() += 1;
    for (sheet, pts) in lines.iter().step_by(few) {
        let (a, z) = (pts[0].at, pts[1].at);
        let m = Pt::new((a.x + z.x) / 2.0, (a.y + z.y) / 2.0);
        let reach = a.dist(z) / 4.0;
        let mut e = p.clone();
        match e.insert_point(*sheet, m, reach) {
            Err(w) => no("add point", w),
            Ok(k) => {
                *n.entry("points added").or_default() += 1;
                if Store::parse(&now(&e)).unwrap().forward_links() > forward { *n.entry("FORWARD LINKS").or_default() += 1; }
                let w = worst.entry("others moved by adding").or_default();
                *w = w.max(apart(&p, &e));
                let at = e.position(k).expect("new point");
                match e.delete_at(*sheet, at, 1e-3) {
                    Err(w) => no("take it back", w),
                    Ok(_) => {
                        *n.entry(if now(&e) == b { "same bytes after" } else { "other bytes after" }).or_default() += 1;
                        let w = worst.entry("after taking it back").or_default();
                        *w = w.max(apart(&p, &e));
                    }
                }
            }
        }
        let mut e = p.clone();
        match e.add_notch(*sheet, m, reach) {
            Err(w) => no("add notch", w),
            Ok(()) => {
                *n.entry("notches added").or_default() += 1;
                if Store::parse(&now(&e)).unwrap().forward_links() > forward { *n.entry("FORWARD LINKS").or_default() += 1; }
                let old: Vec<_> = p.sheet(*sheet).unwrap().objects.iter().filter_map(|o| if let Shape::Notch { at, .. } = o.shape { Some(at) } else { None }).collect();
                let new = e.sheet(*sheet).unwrap().objects.iter().filter_map(|o| match o.shape { Shape::Notch { at, angle, depth } if !old.contains(&at) => Some(Pt::new(at.x + angle.cos() * depth / 2.0, at.y + angle.sin() * depth / 2.0)), _ => None }).next();
                match new.ok_or("new notch not found".to_string()).and_then(|at| e.delete_at(*sheet, at, 1e-3)) {
                    Err(w) => no("take notch back", w),
                    Ok(_) if now(&e) == b => *n.entry("notch: same bytes after").or_default() += 1,
                    Ok(w) => no("other bytes after deleting", w.into()),
                }
            }
        }
        let mut e = p.clone();
        let from = e.spot(*sheet, a, 1e-3);
        let to = e.spot(*sheet, m + Pt::new(3.0, 7.0), 1e-3);
        match e.add_line(&[from, to]) {
            Err(w) => no("add line", w),
            Ok(()) => {
                *n.entry("lines added").or_default() += 1;
                if Store::parse(&now(&e)).unwrap().forward_links() > forward { *n.entry("FORWARD LINKS").or_default() += 1; }
                let q = Pt::new(a.x * 0.1 + to.at.x * 0.9, a.y * 0.1 + to.at.y * 0.9);
                match e.delete_at(*sheet, q, 1e-3) {
                    Err(w) => no("take line back", w),
                    Ok(_) if now(&e) == b => *n.entry("line: same bytes after").or_default() += 1,
                    Ok(w) => no("other bytes after deleting", w.into()),
                }
            }
        }
        for q in pts.iter().take(6) {
            match p.clone().delete_at(*sheet, q.at, 1e-3) {
                Ok(_) => *n.entry("old points deleted").or_default() += 1,
                Err(w) => no("delete", w),
            }
        }
    }
    println!("{f}: {n:?}\n   furthest mm {worst:.3?}\n   refused {said:#?}");
}
