//! Cutting a piece out of a drawing, and Attach and Detach, in made-up models.
use modaros::{edit::{At, Picked}, geom::{self, Pt}, import, model::*, store::Store};
mod common;
use common::*;

/// The square of `common::square` (100 x 50) with a line across it at x = 60.
fn drawing() -> Pattern {
    let mut m = square();
    let (a, b) = (m.pt(2, 60., 0.), m.pt(2, 60., 50.));
    m.line(2, &[a, b]);
    m.rec("NId", &[("id", N(&[])), ("ref", L(&[]))]);
    import::read(m.b, "m").unwrap()
}

fn area(p: &Pattern, name: &str) -> f64 {
    let q = p.sheets.iter().find(|s| s.name == name).and_then(|s| s.piece.as_ref()).unwrap_or_else(|| panic!("no piece {name}: {:?}", p.sheets.iter().map(|s| (&s.name, s.piece.is_some())).collect::<Vec<_>>()));
    geom::area(&q.sides.iter().flat_map(|s| s[..s.len() - 1].to_vec()).collect::<Vec<_>>())
}

#[test]
fn a_piece_follows_the_lines_it_was_cut_from() {
    let mut p = drawing();
    let id = p.sheets[0].id;
    p.cut_out(id, &[Pt::new(80., 40.)], "right").unwrap();
    assert!((area(&p, "right") - 2000.).abs() < 1e-3);
    // The first piece now has a sheet of its own as well.
    assert!(p.sheets.len() == 3 && (area(&p, "SQ") - 5000.).abs() < 1e-3);
    // Moving a corner of the square moves the new piece too.
    let k = p.point_near(id, Pt::new(100., 50.), 1.).unwrap();
    p.move_point(k, Pt::new(10., 0.)).unwrap();
    assert!(area(&p, "right") > 2200.);
    // It is still there when the model is read again.
    let again = import::read(p.source.as_ref().unwrap().bytes.to_vec(), "m").unwrap();
    assert!(again.sheets.iter().any(|s| s.name == "right"));
}

#[test]
fn areas_can_be_joined_and_names_must_be_free() {
    let mut p = drawing();
    let id = p.sheets[0].id;
    p.cut_out(id, &[Pt::new(80., 40.), Pt::new(5., 45.)], "both").unwrap();
    assert!((area(&p, "both") - 5000.).abs() < 1e-3);
    let was = p.clone();
    assert!(p.clone().cut_out(id, &[Pt::new(80., 40.)], "both").is_err());
    assert!(p.clone().cut_out(id, &[Pt::new(80., 40.)], "  ").is_err());
    assert!(p.clone().cut_out(id, &[Pt::new(500., 40.)], "outside").is_err());
    assert_eq!(p, was);
}

#[test]
fn a_sheet_without_a_model_gives_a_piece_too() {
    let mut p = Pattern::new("t");
    let s = p.add_sheet("drawing");
    for l in [[(0., 0.), (90., 0.)], [(80., -10.), (80., 60.)], [(90., 50.), (-10., 50.)], [(0., 60.), (0., -5.)]] {
        p.add_object(s, Shape::Line { pts: l.map(|(x, y)| LinePt { at: Pt::new(x, y), corner: true, rec: None }).to_vec(), closed: false });
    }
    p.cut_out(s, &[Pt::new(40., 20.)], "front").unwrap();
    let new = p.sheets.last().unwrap();
    let edge = new.objects.iter().find_map(|o| if let Shape::Line { closed: true, .. } = &o.shape { Some(o.shape.points()) } else { None }).unwrap();
    assert!(new.name == "front" && (geom::area(&edge) - 4000.).abs() < 1e-6);
    assert!(new.objects.iter().any(|o| matches!(o.shape, Shape::Grain { .. })));
}

#[test]
fn attach_joins_two_lines_and_detach_parts_them() {
    let mut m = square();
    let (a, b, c, d) = (m.pt(2, 10., 70.), m.pt(2, 50., 70.), m.pt(2, 55., 75.), m.pt(2, 90., 90.));
    m.line(2, &[a, b]);
    m.line(2, &[c, d]);
    m.rec("NId", &[("id", N(&[])), ("ref", L(&[]))]);
    let mut p = import::read(m.b, "m").unwrap();
    let id = p.sheets[0].id;
    let at = |p: &Pattern, x: f64, y: f64| p.point_near(id, Pt::new(x, y), 1.);
    let count = |p: &Pattern| Store::parse(&p.source.as_ref().unwrap().bytes).unwrap().of_kind("Lieu").len();
    let before = count(&p);
    p.attach(at(&p, 55., 75.).unwrap(), at(&p, 50., 70.).unwrap()).unwrap();
    assert!(at(&p, 55., 75.).is_none() && count(&p) == before - 1);
    // Both lines now move with the one point.
    p.move_point(at(&p, 50., 70.).unwrap(), Pt::new(0., 5.)).unwrap();
    let ends = |p: &Pattern| p.sheets[0].objects.iter().filter(|o| matches!(o.shape, Shape::Line { .. }) && o.shape.points().iter().any(|q| q.dist(Pt::new(50., 75.)) < 1e-6)).count();
    assert_eq!(ends(&p), 2);
    // Apart again: moving one leaves the other.
    p.detach_point(at(&p, 50., 75.).unwrap(), Pt::new(70., 82.5)).unwrap();
    let k = at(&p, 50., 75.).unwrap();
    p.move_point(k, Pt::new(0., -5.)).unwrap();
    assert_eq!(ends(&p), 1);
    // What is not possible is said, and changes nothing.
    let was = p.clone();
    let own = Picked { sheet: id, at: At::Rec(a as i64) };
    assert!(p.clone().attach(own, own).is_err());
    assert!(p.clone().detach_point(at(&p, 10., 70.).unwrap(), Pt::new(10., 70.)).is_err());
    assert_eq!(p, was);
}
