use modaros::draw::Spot;
use modaros::edit::At;
use modaros::geom::Pt;
use modaros::import::read;
use modaros::model::*;
use modaros::store::Store;
mod common;
use common::*;

const NEAR: f64 = 2.0;

fn store(p: &Pattern) -> Store {
    Store::parse(&p.source.as_ref().unwrap().bytes).unwrap()
}
fn notches(p: &Pattern) -> Vec<(Pt, f64, f64)> {
    p.sheets[0].objects.iter().filter_map(|o| if let Shape::Notch { at, angle, depth } = o.shape { Some((at, angle, depth)) } else { None }).collect()
}
fn free_points(p: &Pattern) -> Vec<Pt> {
    p.sheets[0].objects.iter().filter_map(|o| if let Shape::Point(at) = o.shape { Some(at) } else { None }).collect()
}
fn lines(p: &Pattern) -> usize {
    p.sheets[0].objects.iter().filter(|o| matches!(o.shape, Shape::Line { .. })).count()
}

#[test]
fn a_new_point_leaves_the_others_where_they_are_and_can_be_deleted_again() {
    let p = read(listed().b, "t").unwrap();
    let before = store(&p).bytes();
    let (s, old, free) = (p.sheets[0].id, notches(&p), free_points(&p));
    let mut q = p.clone();
    // On the straight right side, and on the curve on either side of a point that lies on it.
    for at in [Pt::new(100., 20.), Pt::new(15., -4.), Pt::new(30., -8.)] {
        let k = q.insert_point(s, at, NEAR).unwrap();
        assert!(q.position(k).unwrap().dist(at) < NEAR);
        // A curve through so few points changes its shape a little.
        let most = if at.x == 100. { 1e-3 } else { 2.0 };
        assert!(notches(&q)[0].0.dist(old[0].0) < most && free_points(&q)[0].dist(free[0]) < most, "{:?} {:?}", notches(&q), free_points(&q));
        assert!(q.insert_point(s, q.position(k).unwrap(), NEAR).unwrap_err().contains("already"));
        assert_eq!(store(&q).forward_links(), 0);
    }
    let curve = store(&q).of_kind("Sc")[0];
    assert_eq!((store(&q).ints(curve, "ev"), store(&q).ints(curve, "car")), (vec![0, 1, 2, 3, 4, 5, 6], vec![1, 0, 0, 0, 0, 0, 1]));
    let mut q = p.clone();
    let k = q.insert_point(s, Pt::new(100., 20.), NEAR).unwrap();
    assert_eq!(q.delete_at(s, q.position(k).unwrap(), NEAR), Ok("Point"));
    assert_eq!(store(&q).bytes(), before);
    // A point on a curve brings a second one, because curves take their points three at a time. Both go again.
    let mut q = p.clone();
    let k = q.insert_point(s, Pt::new(30., -8.), NEAR).unwrap();
    let curve = store(&q).of_kind("Sc")[0];
    assert_eq!(store(&q).ints(curve, "Lieu").len(), 5);
    assert_eq!(q.delete_at(s, q.position(k).unwrap(), 0.5), Ok("Point"));
    assert_eq!((store(&q).ints(curve - 2, "Lieu"), store(&q).bytes().len()), (vec![5, 6, 7], before.len()));
    assert!(notches(&q)[0].0.dist(old[0].0) < 0.05 && free_points(&q)[0].dist(free[0]) < 0.05);
}

#[test]
fn a_new_point_follows_its_neighbours_in_every_size() {
    let (m, _, _) = graded();
    let mut p = read(m.b, "t").unwrap();
    let s = p.sheets[0].id;
    p.insert_point(s, Pt::new(50., 0.), NEAR).unwrap();
    let b = p.source.as_ref().unwrap().bytes.clone();
    let axis = &modaros::grade::axes(&b, p.sheets[0].from)[0];
    let xl = modaros::import::read_size(b.clone(), axis.step(axis.sizes.last().unwrap())).unwrap();
    let Shape::Line { pts, .. } = &xl.sheets[0].objects[0].shape else { panic!() };
    assert!(pts.len() == 3 && pts[1].at.dist(Pt::new(60., 0.)) < 1e-3, "{pts:?}");
}

#[test]
fn a_point_that_is_needed_stays_and_the_reason_is_given() {
    let p = read(listed().b, "t").unwrap();
    let s = p.sheets[0].id;
    let no = |at: Pt| p.clone().delete_at(s, at, NEAR).unwrap_err();
    assert!(no(Pt::new(100., 50.)).contains("the outline of a piece uses it"));
    assert!(no(Pt::new(100., 25.)).contains("the outline of a piece uses it"));
    assert_eq!(no(Pt::new(50., 25.)), "Nothing to delete here");
    // The point in the curve can go. The notch stays at its place along the line.
    let mut q = p.clone();
    assert_eq!(q.delete_at(s, Pt::new(50., -10.), NEAR), Ok("Point"));
    let n = notches(&q)[0].0;
    assert!(n.y.abs() < 1e-3 && (n.x - notches(&p)[0].0.x).abs() < 2., "{n:?}");
}

#[test]
fn a_notch_points_into_the_piece_and_is_on_its_list() {
    let p = read(listed().b, "t").unwrap();
    let before = store(&p).bytes();
    let s = p.sheets[0].id;
    for (at, into) in [(Pt::new(100., 20.), Pt::new(-1., 0.)), (Pt::new(30., 50.), Pt::new(0., -1.))] {
        let mut q = p.clone();
        q.add_notch(s, at, NEAR).unwrap();
        let &(n, a, depth) = notches(&q).last().unwrap();
        assert!(n.dist(at) < 1e-3 && depth == 8. && Pt::new(a.cos(), a.sin()).dist(into) < 1e-3, "{n:?} {a}");
        let m = store(&q);
        let list = m.of_kind("IntPiec")[0];
        assert_eq!((m.ints(list, "Cri"), m.ints(list, "sens")), (m.of_kind("Cran"), vec![1, 0]));
        assert_eq!(m.forward_links(), 0);
        assert_eq!(q.delete_at(s, n + Pt::new(into.x * 4., into.y * 4.), NEAR), Ok("Notch"));
        assert_eq!(store(&q).bytes(), before);
    }
    // On a point that is there, the notch belongs to that point.
    let mut q = p.clone();
    q.add_notch(s, Pt::new(100., 49.), NEAR).unwrap();
    assert_eq!(notches(&q).last().unwrap().0, Pt::new(100., 50.));
    assert_eq!(store(&q).of_kind("Lieu").len(), store(&p).of_kind("Lieu").len());
}

#[test]
fn a_straight_line_joins_points_and_can_be_deleted() {
    let p = read(listed().b, "t").unwrap();
    let before = store(&p).bytes();
    let s = p.sheets[0].id;
    let mut q = p.clone();
    let (a, b) = (q.spot(s, Pt::new(1., 49.), NEAR), q.spot(s, Pt::new(40., 20.), NEAR));
    assert!(matches!(a.on, Some(At::Rec(_))) && a.at == Pt::new(0., 50.) && b.on.is_none());
    q.add_line(&[a, b]).unwrap();
    assert_eq!(lines(&q), lines(&p) + 1);
    let m = store(&q);
    assert_eq!((m.ints(m.of_kind("IntPiec")[0], "Ci"), m.forward_links()), (vec![*m.of_kind("Crb").last().unwrap()], 0));
    // The joined end moves with the corner.
    let corner = q.point_near(s, Pt::new(0., 50.), NEAR).unwrap();
    q.move_point(corner, Pt::new(-5., 0.)).unwrap();
    let Shape::Line { pts, .. } = &q.sheets[0].objects.iter().rfind(|o| matches!(o.shape, Shape::Line { .. })).unwrap().shape else { panic!() };
    assert!(pts.iter().any(|l| l.at.dist(Pt::new(-5., 50.)) < 1e-3));
    q.move_point(q.point_near(s, Pt::new(-5., 50.), NEAR).unwrap(), Pt::new(5., 0.)).unwrap();
    assert_eq!(q.delete_at(s, Pt::new(20., 35.), NEAR), Ok("Line"));
    assert_eq!(store(&q).bytes(), before);
    assert!(q.add_line(&[b, b]).unwrap_err().contains("same place"));
}

#[test]
fn sheets_without_a_model_can_be_drawn_on_too() {
    let mut p = Pattern::new("own");
    let s = p.add_sheet("a");
    let at = |x: f64, y: f64| Spot { sheet: s, at: Pt::new(x, y), on: None };
    p.add_line(&[at(0., 0.), at(100., 0.)]).unwrap();
    let k = p.insert_point(s, Pt::new(40., 1.), NEAR).unwrap();
    assert_eq!(p.position(k), Some(Pt::new(40., 0.)));
    p.add_notch(s, Pt::new(70., 0.), NEAR).unwrap();
    assert_eq!(p.sheets[0].objects.len(), 2);
    assert_eq!(p.delete_at(s, Pt::new(40., 0.), NEAR), Ok("Point"));
    assert!(p.delete_at(s, Pt::new(0., 0.), NEAR).unwrap_err().contains("needs this point"));
    assert_eq!(p.delete_at(s, Pt::new(20., 0.), NEAR), Ok("Line"));
    // A closed line can also get a point between its last point and its first.
    let pts = [(0., 0.), (50., 0.), (50., 50.)].map(|(x, y)| LinePt { at: Pt::new(x, y), corner: true, rec: None }).to_vec();
    p.add_object(s, Shape::Line { pts, closed: true });
    p.insert_point(s, Pt::new(25., 25.), NEAR).unwrap();
    let Some(Shape::Line { pts, .. }) = p.sheets[0].objects.last().map(|o| &o.shape) else { panic!() };
    assert_eq!((pts.len(), pts[3].at, pts[3].corner), (4, Pt::new(25., 25.), true));
}

#[test]
fn a_curve_goes_through_its_points_and_follows_the_sizes() {
    let (m, _, _) = graded();
    let mut p = read(m.b, "t").unwrap();
    let before = store(&p).bytes();
    let s = p.sheets[0].id;
    let through = [(0., 0.), (30., 20.), (60., 20.), (100., 0.)].map(|(x, y)| p.spot(s, Pt::new(x, y), NEAR));
    p.add_line(&through).unwrap();
    let m = store(&p);
    let sc = *m.of_kind("Sc").last().unwrap();
    assert_eq!((m.ints(sc, "car"), m.forward_links()), (vec![1, 0, 0, 1], 0));
    let last = |p: &Pattern| p.sheets[0].objects.iter().rev().find_map(|o| if let Shape::Line { pts, .. } = &o.shape { Some(pts.clone()) } else { None }).unwrap();
    assert!(last(&p).iter().zip(&through).all(|(a, b)| a.at.dist(b.at) < 1e-3));
    // The right end is on a corner that moves 20 mm in XL. The curve stretches with it.
    let b = p.source.as_ref().unwrap().bytes.clone();
    let axis = &modaros::grade::axes(&b, p.sheets[0].from)[0];
    let xl = last(&modaros::import::read_size(b.clone(), axis.step(axis.sizes.last().unwrap())).unwrap());
    assert!(xl[3].at.dist(Pt::new(120., 0.)) < 1e-3 && xl[1].at.dist(Pt::new(36., 24.)) < 1e-3, "{xl:?}");
    assert_eq!(p.delete_at(s, Pt::new(45., 21.5), NEAR), Ok("Line"));
    assert_eq!(store(&p).bytes(), before);
    assert!(p.add_line(&through[..1]).is_err());
    assert!(p.add_line(&[through[0], through[1], through[1]]).unwrap_err().contains("same place"));
}
