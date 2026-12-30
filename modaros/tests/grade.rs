use modaros::edit::*;
use modaros::geom::Pt;
use modaros::grade::*;
use modaros::import::{read, read_size};
use modaros::model::*;
use modaros::store::Store;
mod common;
use common::*;

fn open() -> (Pattern, Axis, [i64; 4], i64) {
    let (m, p, mid) = graded();
    let p2 = read(m.b, "t").unwrap();
    let a = axes(&p2.source.as_ref().unwrap().bytes, p2.sheets[0].from);
    assert_eq!(a.len(), 1);
    (p2, a[0].clone(), p.map(i64::from), mid as i64)
}
/// Where point `k` is in the size called `name`.
fn at(p: &Pattern, a: &Axis, name: &str, k: i64) -> Pt {
    let z = a.sizes.iter().find(|z| z.name == name).unwrap();
    let q = read_size(p.source.as_ref().unwrap().bytes.clone(), a.step(z)).unwrap();
    q.position(Picked { sheet: q.sheets[0].id, at: At::Rec(k) }).unwrap()
}
fn pick(p: &Pattern, k: i64) -> Picked { Picked { sheet: p.sheets[0].id, at: At::Rec(k) } }
fn near(a: Pt, x: f64, y: f64) -> bool { a.dist(Pt::new(x, y)) < 1e-3 }
fn moves(a: &Axis, v: [(f64, f64); 4]) -> Vec<Move> { a.sizes.iter().zip(v).map(|(z, (x, y))| Move { step: z.step, x, y }).collect() }

#[test]
fn sizes_are_listed_from_small_to_large() {
    let (_, a, ..) = open();
    assert_eq!(a.sizes.iter().map(|z| (z.name.as_str(), z.step)).collect::<Vec<_>>(), [("S", -1.), ("M", 0.), ("L", 1.), ("XL", 2.)]);
}

#[test]
fn points_move_by_their_rule_and_the_others_follow() {
    let (p, a, c, mid) = open();
    assert!(near(at(&p, &a, "M", c[1]), 100., 0.));
    assert!(near(at(&p, &a, "S", c[1]), 90., 0.));
    assert!(near(at(&p, &a, "L", c[1]), 110., 0.));
    assert!(near(at(&p, &a, "XL", c[1]), 120., 0.));
    // Halfway along a side that grows by a fifth, and as much higher.
    assert!(near(at(&p, &a, "XL", mid), 60., 62.), "{:?}", at(&p, &a, "XL", mid));
}

#[test]
fn a_changed_rule_is_kept_and_the_base_size_stays() {
    let (mut p, a, c, _) = open();
    let want = moves(&a, [(-7., 1.), (0., 0.), (12., -2.), (13.5, 0.25)]);
    let was = p.sheets[0].bounds();
    let k = p.set_grading(pick(&p, c[1]), &a, &want).unwrap();
    let At::Rec(k) = k.at else { panic!() };
    let b = p.source.as_ref().unwrap().bytes.clone();
    let got = rule(&b, k, &a).unwrap().unwrap();
    for (g, w) in got.iter().zip(&want) {
        assert!((g.x - w.x).abs() < 1e-5 && (g.y - w.y).abs() < 1e-5, "{got:?}");
    }
    assert!(near(at(&p, &a, "L", k), 112., -2.) && near(at(&p, &a, "M", k), 100., 0.));
    assert_eq!(p.sheets[0].bounds().width(), was.width());
    links_point_back(&b);
}

fn links_point_back(b: &[u8]) {
    let s = Store::parse(b).unwrap();
    for k in 1..=s.last() as i64 {
        assert!(s.users(k).iter().all(|(u, _)| *u > k), "record {k} {} is used by an earlier one", s.kind(k));
    }
    assert_eq!(s.kind(s.last() as i64), "NId");
}

#[test]
fn a_point_that_followed_can_get_a_rule() {
    let (mut p, a, _, mid) = open();
    assert_eq!(rule(&p.source.as_ref().unwrap().bytes, mid, &a), Ok(None));
    let k = p.set_grading(pick(&p, mid), &a, &moves(&a, [(0., -5.), (0., 0.), (0., 5.), (0., 10.)])).unwrap();
    let At::Rec(k) = k.at else { panic!() };
    assert!(near(at(&p, &a, "XL", k), 50., 70.));
    assert!(near(p.position(pick(&p, k)).unwrap(), 50., 60.));
    links_point_back(&p.source.as_ref().unwrap().bytes);
    // And again, on top of the new records.
    let q = p.set_grading(pick(&p, k), &a, &moves(&a, [(0., -5.), (0., 0.), (3., 5.), (0., 10.)])).unwrap();
    let At::Rec(q) = q.at else { panic!() };
    assert!(near(at(&p, &a, "L", q), 53., 65.));
}

#[test]
fn what_cannot_be_is_refused() {
    let (p, a, c, _) = open();
    let mut h = History::new(p);
    let k = pick(h.now(), c[1]);
    let base = moves(&a, [(0., 0.), (1., 0.), (0., 0.), (0., 0.)]);
    assert!(h.try_edit("g", |p| p.set_grading(k, &a, &base)).unwrap_err().contains("base size"));
    let bad = moves(&a, [(f64::NAN, 0.), (0., 0.), (0., 0.), (0., 0.)]);
    assert!(h.try_edit("g", |p| p.set_grading(k, &a, &bad)).is_err());
    assert!(!h.dirty());
    // A pattern without a model has no sizes.
    let mut o = Pattern::new("x");
    let s = o.add_sheet("s");
    let id = o.add_object(s, Shape::Point(Pt::new(0., 0.))).unwrap();
    assert!(o.set_grading(Picked { sheet: s, at: At::Own { object: id, index: 0 } }, &a, &base).is_err());
}

#[test]
fn a_point_with_a_rule_per_axis_changes_only_the_chosen_one() {
    let (m, p, _) = graded_two();
    let mut q = read(m.b, "t").unwrap();
    let b = q.source.as_ref().unwrap().bytes.clone();
    let all = axes(&b, q.sheets[0].from);
    assert_eq!(all.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Size", "Leg"]);
    let k = p as i64;
    let read_rule = |b: &[u8], k: i64, n: usize| rule(b, k, &all[n]).unwrap().unwrap().iter().map(|m| (m.x, m.y)).collect::<Vec<_>>();
    assert_eq!(read_rule(&b, k, 0), [(0., 0.), (4., 0.)]);
    assert_eq!(read_rule(&b, k, 1), [(0., 0.), (0., 9.)]);
    let want = [Move { step: 0., x: 0., y: 0. }, Move { step: 1., x: 0., y: 11. }];
    let At::Rec(k) = q.set_grading(pick(&q, k), &all[1], &want).unwrap().at else { panic!() };
    let b = q.source.as_ref().unwrap().bytes.clone();
    assert_eq!(read_rule(&b, k, 0), [(0., 0.), (4., 0.)]);
    assert_eq!(read_rule(&b, k, 1), [(0., 0.), (0., 11.)]);
}
