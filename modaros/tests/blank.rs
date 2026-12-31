//! Patterns that begin in Modaros: everything that works on an opened model must work on them too.
use modaros::blank;
use modaros::cloth;
use modaros::draw::Spot;
use modaros::edit::{At, Picked};
use modaros::geom::{self, Pt};
use modaros::grade::{axes, Axis, Move};
use modaros::import::read_size;
use modaros::model::*;
use modaros::store::Store;

const NEAR: f64 = 2.0;

fn names(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| s.to_string()).collect()
}
fn new(sizes: &[&str], base: usize) -> Pattern {
    let mut p = blank::model("Shirt", &names(sizes), base).unwrap();
    p.new_sheet().unwrap();
    p
}
fn line(p: &mut Pattern, pts: &[(f64, f64)]) {
    let s = p.sheets[0].id;
    let l: Vec<Spot> = pts.iter().map(|&(x, y)| p.spot(s, Pt::new(x, y), 0.5)).collect();
    p.add_line(&l).unwrap();
}
/// 200 x 100, with a curve on top.
fn drawn() -> Pattern {
    let mut p = new(&["S", "M", "L", "XL"], 1);
    line(&mut p, &[(500., 300.), (700., 300.)]);
    line(&mut p, &[(700., 300.), (700., 400.)]);
    line(&mut p, &[(700., 400.), (600., 420.), (500., 400.)]);
    line(&mut p, &[(500., 400.), (500., 300.)]);
    p
}
fn at(p: &Pattern, x: f64, y: f64) -> Picked {
    p.point_near(p.sheets[0].id, Pt::new(x, y), NEAR).unwrap()
}
fn axis(p: &Pattern) -> Axis {
    axes(&p.source.as_ref().unwrap().bytes, p.sheets[0].from).remove(0)
}
fn wider(p: &mut Pattern, x: f64, y: f64, by: f64) {
    let a = axis(p);
    let moves: Vec<Move> = a.sizes.iter().map(|z| Move { step: z.step, x: by * z.step, y: 0. }).collect();
    let k = at(p, x, y);
    p.set_grading(k, &a, &moves).unwrap();
}
fn width(p: &Pattern, sheet: &str, size: &str) -> f64 {
    let parts = cloth::parts(p, &names(&[size])).unwrap();
    let q = parts[0].1.iter().find(|q| q.name == sheet).unwrap();
    geom::BBox::of(&q.outline).width()
}

#[test]
fn a_new_model_has_its_sizes_and_no_sheets() {
    for (_, sizes, base) in blank::RANGES {
        let l = blank::read_sizes(sizes).unwrap();
        let b = l.iter().position(|s| s == base).unwrap();
        let p = blank::model("X", &l, b).unwrap();
        assert!(p.sheets.is_empty() && p.is_own_model() && p.name == "X");
        assert_eq!(cloth::sizes(&p), (l, b));
        assert!(p.source.unwrap().not_understood.is_empty());
    }
    assert!(blank::usual().is_own_model());
}

#[test]
fn sizes_are_read_with_commas_or_spaces() {
    assert_eq!(blank::read_sizes(" S, M ,L,").unwrap(), names(&["S", "M", "L"]));
    assert_eq!(blank::read_sizes("34 36 38").unwrap(), names(&["34", "36", "38"]));
    assert_eq!(blank::read_sizes("2 years, 4 years").unwrap(), names(&["2 years", "4 years"]));
    for bad in ["", "M", "S, M, s", "S, M, a much too long name", "S, 中"] {
        assert!(blank::read_sizes(bad).is_err(), "{bad}");
    }
}

#[test]
fn sheets_are_numbered_and_stay_empty() {
    let mut p = new(&["S", "M"], 0);
    p.new_sheet().unwrap();
    assert_eq!(p.sheets.iter().map(|s| (s.name.as_str(), s.objects.len(), s.from.is_some())).collect::<Vec<_>>(), [("Sheet 1", 0, true), ("Sheet 2", 0, true)]);
    // Drawing goes to its own sheet only.
    line(&mut p, &[(0., 0.), (50., 0.)]);
    assert_eq!((p.sheets[0].objects.len(), p.sheets[1].objects.len()), (1, 0));
}

#[test]
fn the_first_line_stays_under_the_mouse() {
    let mut p = new(&["S", "M"], 0);
    let on_desk = |p: &Pattern| p.sheets[0].at + Pt::new(120., 80.) - p.sheets[0].bounds().min;
    let was = on_desk(&p);
    line(&mut p, &[(120., 80.), (200., 90.)]);
    assert!(on_desk(&p).dist(was) < 1e-9);
}

#[test]
fn everything_can_be_done_with_a_new_pattern() {
    let mut p = drawn();
    let s = p.sheets[0].id;
    // The lines share their corners.
    let store = |p: &Pattern| Store::parse(&p.source.as_ref().unwrap().bytes).unwrap();
    let own = p.sheets[0].from.unwrap();
    assert_eq!(store(&p).of_kind("Lieu").iter().filter(|&&k| store(&p).int(k, "Geom") == own).count(), 5);

    p.move_point(at(&p, 500., 300.), Pt::new(-10., 0.)).unwrap();
    p.move_point(at(&p, 490., 300.), Pt::new(10., 0.)).unwrap();
    p.insert_point(s, Pt::new(700., 350.), NEAR).unwrap();
    assert_eq!(p.delete_at(s, Pt::new(700., 350.), NEAR), Ok("Point"));
    p.add_notch(s, Pt::new(600., 300.), NEAR).unwrap();
    wider(&mut p, 700., 300., 10.);
    wider(&mut p, 700., 400., 10.);
    p.set_seam(s, Pt::new(600., 300.), NEAR, (10., 10.)).unwrap();
    p.set_seam(s, Pt::new(700., 350.), NEAR, (15., 15.)).unwrap();
    assert_eq!(p.seam_at(s, Pt::new(500., 350.), NEAR), Ok((0., 0.)));

    p.cut_out(s, &[Pt::new(600., 350.)], "front").unwrap();
    assert_eq!(p.sheets.iter().map(|s| (s.name.as_str(), s.piece.is_some())).collect::<Vec<_>>(), [("Sheet 1", false), ("front", true)]);
    assert!(p.sheets[1].objects.iter().any(|o| matches!(o.shape, Shape::Notch { .. })), "the notch goes along");
    for (size, w) in [("S", 205.), ("M", 215.), ("XL", 235.)] {
        assert!((width(&p, "front", size) - w).abs() < 0.01, "{size}: {}", width(&p, "front", size));
    }
    // The piece follows its drawing.
    p.move_point(at(&p, 700., 300.), Pt::new(20., 0.)).unwrap();
    p.move_point(at(&p, 700., 400.), Pt::new(20., 0.)).unwrap();
    assert!((width(&p, "front", "M") - 235.).abs() < 0.01);

    // A second piece, and more drawing after it, change nothing in the first.
    line(&mut p, &[(500., 350.), (720., 350.)]);
    p.cut_out(s, &[Pt::new(600., 320.)], "hem").unwrap();
    assert_eq!(p.sheets.len(), 3);
    assert!((width(&p, "front", "M") - 235.).abs() < 0.01);
    assert_eq!(p.sheets[1].objects.iter().filter(|o| matches!(o.shape, Shape::Line { .. })).count(), 1);
    assert!(p.source.as_ref().unwrap().not_understood.is_empty(), "{:?}", p.source.as_ref().unwrap().not_understood);
    assert_eq!(store(&p).forward_links(), 0);
    assert!(p.is_own_model());
}

#[test]
fn lines_can_be_detached_and_attached() {
    let mut p = drawn();
    let k = at(&p, 700., 300.);
    p.detach_point(k, Pt::new(690., 300.)).unwrap();
    p.move_point(at(&p, 700., 300.), Pt::new(30., 0.)).unwrap();
    let (a, b) = (at(&p, 700., 300.), at(&p, 730., 300.));
    p.attach(b, a).unwrap();
    p.cut_out(p.sheets[0].id, &[Pt::new(600., 350.)], "again").unwrap();
    assert!((width(&p, "again", "M") - 200.).abs() < 0.01);
}

#[test]
fn it_is_saved_and_opened_again() {
    let mut p = drawn();
    p.cut_out(p.sheets[0].id, &[Pt::new(600., 350.)], "front").unwrap();
    let d = std::env::temp_dir().join(format!("modaros-blank-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("a.mdro");
    modaros::file::save(&p, &f).unwrap();
    let mut q = modaros::import::open(&f).unwrap();
    assert_eq!(q, p);
    line(&mut q, &[(500., 350.), (700., 350.)]);
    q.new_sheet().unwrap();
    assert_eq!(q.sheets.len(), 3);
    // A deleted sheet does not come back.
    let gone = q.sheets[1].id;
    q.sheets.retain(|s| s.id != gone);
    line(&mut q, &[(500., 360.), (700., 360.)]);
    assert_eq!(q.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sheet 1", "Sheet 2"]);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn sizes_can_change_later() {
    let mut p = drawn();
    wider(&mut p, 700., 300., 10.);
    wider(&mut p, 700., 400., 10.);
    p.cut_out(p.sheets[0].id, &[Pt::new(600., 350.)], "front").unwrap();
    p.set_sizes(&names(&["XS", "S", "M", "L"]), 2).unwrap();
    assert_eq!(cloth::sizes(&p), (names(&["XS", "S", "M", "L"]), 2));
    assert!((width(&p, "front", "XS") - 180.).abs() < 0.01);
    assert!((width(&p, "front", "L") - 210.).abs() < 0.01);
    // Another base would make all grading count from the wrong size.
    assert!(p.clone().set_sizes(&names(&["XS", "S", "M", "L"]), 1).unwrap_err().contains("base size"));
    assert!(p.clone().set_sizes(&names(&["S", "M", "L"]), 2).is_err());
    // Other names for the same sizes, and more of them.
    p.set_sizes(&names(&["34", "36", "38", "40", "42"]), 2).unwrap();
    assert_eq!(cloth::sizes(&p).0.len(), 5);
    assert!((width(&p, "front", "42") - 220.).abs() < 0.01);
    p.set_sizes(&names(&["36", "38"]), 1).unwrap();
    assert_eq!(cloth::sizes(&p), (names(&["36", "38"]), 1));
    // Nothing graded yet: any base will do.
    let mut q = drawn();
    q.set_sizes(&names(&["1", "2"]), 0).unwrap();
    assert_eq!(cloth::sizes(&q), (names(&["1", "2"]), 0));
}

#[test]
fn every_size_reads_without_faults() {
    let mut p = drawn();
    wider(&mut p, 700., 400., 5.);
    p.cut_out(p.sheets[0].id, &[Pt::new(600., 350.)], "front").unwrap();
    let a = axis(&p);
    for z in &a.sizes {
        let q = read_size(p.source.as_ref().unwrap().bytes.clone(), a.step(z)).unwrap();
        assert_eq!(q.sheets.len(), 2);
        assert!(q.source.unwrap().not_understood.is_empty());
    }
}

#[test]
fn an_opened_model_keeps_its_own_ways() {
    let b = p_bytes();
    let mut p = modaros::import::read(b, "t").unwrap();
    assert!(!p.is_own_model());
    assert!(p.set_sizes(&names(&["S", "M"]), 0).is_err());
    p.new_sheet().unwrap();
    assert_eq!(p.sheets.last().unwrap().from, None);
}

mod common;
fn p_bytes() -> Vec<u8> {
    common::graded().0.b
}

#[test]
fn a_picked_point_is_a_record() {
    assert!(matches!(at(&drawn(), 500., 300.).at, At::Rec(_)));
}
