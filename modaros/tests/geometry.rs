//! How lines are worked out, checked against outlines that Modaris exported.
use modaros::{geom::Pt, grade, mdl::Model, mdl_geom::Resolver};
mod common;
use common::*;

fn near(a: Pt, x: f64, y: f64) {
    assert!(a.dist(Pt::new(x, y)) < 1e-3, "{a:?} is not {x}, {y}");
}

fn on_line(m: &mut Mdl, line: i32, at: f32) -> i32 {
    let r = m.rec("Reg", &[("x", G(&[at]))]);
    m.rec("Lieu", &[("Crb", I(line)), ("Geom", I(2)), ("Reg", I(r)), ("m", S("base"))])
}

#[test]
fn a_straight_part_left_over_counts_two_and_the_second_stays_at_its_end() {
    let mut m = square();
    let p = [(0., 0.), (10., 0.), (20., 0.), (120., 0.)].map(|(x, y)| m.pt(2, x, y));
    let sc = m.rec("Sc", &[("Lieu", L(&p)), ("car", N(&[1, 0, 0, 1]))]);
    let curve = m.rec("Crb", &[("Geom", I(2)), ("Sc", I(sc)), ("m", S("base"))]);
    let straight = m.line(2, &[p[0], p[3]]);
    let want = [(curve, 1., 10.), (curve, 2., 20.), (curve, 2.92, 112.), (curve, 3.5, 120.), (curve, 4., 120.), (curve, 7., 123.), (straight, 0.5, 60.), (straight, 1., 120.), (straight, 2., 120.), (straight, 5., 123.), (straight, -4., -4.)];
    let k = want.map(|(l, at, x)| (on_line(&mut m, l, at), x));
    let m = Model::parse(&m.b).unwrap();
    let r = Resolver::new(&m);
    for (k, x) in k {
        near(r.point(k as i64).unwrap(), x, 0.);
    }
}

/// How far the middle of the first section of a Bezier is from a place.
fn passes(r: &Resolver, k: i32, x: f64, y: f64) {
    let c = r.curve(k as i64).unwrap();
    let d = c.path.windows(2).map(|w| {
        let (v, u) = (w[1] - w[0], Pt::new(x, y) - w[0]);
        let t = ((u.x * v.x + u.y * v.y) / (v.x * v.x + v.y * v.y)).clamp(0., 1.);
        Pt::new(x, y).dist(Pt::new(w[0].x + v.x * t, w[0].y + v.y * t))
    });
    assert!(d.fold(f64::MAX, f64::min) < 0.05, "does not pass {x}, {y}");
}

#[test]
fn a_bezier_leaves_a_smooth_point_along_the_mean_of_its_sections() {
    let mut m = square();
    let p = [(0., 0.), (90., 0.), (90., 90.)].map(|(x, y)| m.pt(2, x, y));
    let mut bezier = |handle: Option<f32>| {
        let b = m.rec("Bz", &[("Lieu", L(&p)), ("car", N(&[1, 0, 1]))]);
        if let Some(x) = handle {
            m.rec("PgC", &[("Bz", I(b)), ("i", N1(1)), ("x", F(x)), ("y", F(0.))]);
        }
        m.rec("Crb", &[("Geom", I(2)), ("Bz", I(b)), ("m", S("base"))])
    };
    // The mean of right and up is (0.5, 0.5), so the arm is (-15, -15); the first arm points halfway to it.
    let (plain, long) = (bezier(None), bezier(Some(2.)));
    let m = Model::parse(&m.b).unwrap();
    let r = Resolver::new(&m);
    passes(&r, plain, 53.4375, -8.4375);
    passes(&r, long, 47.8125, -14.0625);
}

#[test]
fn a_bezier_keeps_its_base_shape_in_every_size() {
    let (mut m, p, _) = graded();
    let b = m.rec("Bz", &[("Lieu", L(&[p[0], p[2], p[3]])), ("car", N(&[1, 0, 1]))]);
    let g = m.rec("Crb", &[("Geom", I(8)), ("Bz", I(b)), ("m", S("base"))]);
    let bytes = m.b;
    let m = Model::parse(&bytes).unwrap();
    let ax = &grade::axes(&bytes, None)[0];
    let xl = ax.sizes.iter().find(|z| z.name == "XL").unwrap();
    let base = Resolver::new(&m).curve(g as i64).unwrap();
    let big = Resolver::at(&m, ax.step(xl));
    // The first section runs from 0,0 to 100,50, and to 120,50 in XL.
    let turn = |q: Pt| {
        let (re, im) = ((120. * 100. + 50. * 50.) / 12500., (50. * 100. - 120. * 50.) / 12500.);
        Pt::new(q.x * re - q.y * im, q.x * im + q.y * re)
    };
    let half = base.knots[1] / 2;
    let q = turn(base.path[half]);
    passes(&big, g, q.x, q.y);
}

#[test]
fn a_corner_is_where_the_sides_cross_however_far_that_is() {
    for on_a_line in [true, false] {
        let mut m = square();
        let p = [(0., 0.), (100., 0.), (100., -50.), (100., 50.), (0., 50.)].map(|(x, y)| m.pt(2, x, y));
        let (bottom, right, top, left) = (m.line(2, &[p[0], p[1]]), m.line(2, &[p[2], p[3]]), m.line(2, &[p[3], p[4]]), m.line(2, &[p[4], p[0]]));
        let corner = if on_a_line { on_line(&mut m, bottom, 0.4) } else { m.pt(2, 40., 0.) };
        let pc = m.rec("Piec", &[("Geom", I(2)), ("m", S("base"))]);
        let c = m.rec("Cont", &[("Piec", I(pc)), ("ferme", I(1))]);
        for (l, a, b) in [(bottom, p[0], corner), (right, corner, p[3]), (top, p[3], p[4]), (left, p[4], p[0])] {
            m.rec("Mrg", &[("Cont", I(c)), ("d", I(0)), ("f", I(l)), ("ld", I(a)), ("lf", I(b))]);
        }
        let m = Model::parse(&m.b).unwrap();
        let o = Resolver::new(&m).outline(pc as i64).unwrap();
        assert!((o.moved - 60.).abs() < 1e-6, "on a line: {on_a_line}, moved {}", o.moved);
        assert!(o.points().iter().any(|q| q.at.dist(Pt::new(100., 0.)) < 1e-6));
    }
}
