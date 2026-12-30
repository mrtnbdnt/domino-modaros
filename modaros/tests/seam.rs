//! Cut lines around a square piece of 100 x 50 mm, and setting the width of an allowance.
use modaros::{geom::Pt, import, mdl_geom::Outline, model::Pattern, seam::{open_pleats, Corner, Pleat}};
mod common;
use common::*;

fn square_piece(wide: [f64; 4], corner: Corner, clockwise: bool) -> Outline {
    let mut p = [(0., 0.), (100., 0.), (100., 50.), (0., 50.)].map(|(x, y)| Pt::new(x, y)).to_vec();
    if clockwise {
        p.reverse();
    }
    let sides = (0..4).map(|i| vec![p[i], p[(i + 1) % 4]]).collect();
    // Only the corner where the second side starts is special.
    Outline { sides, seams: wide.map(|w| (w, w)).to_vec(), corners: vec![Corner::Meet, corner, Corner::Meet, Corner::Meet], pleats: vec![], moved: 0., gap: 0. }
}

fn has(o: &Outline, want: &[(f64, f64)]) {
    let all: Vec<Pt> = o.cut().concat();
    for &(x, y) in want {
        assert!(all.iter().any(|p| p.dist(Pt::new(x, y)) < 1e-6), "{x}, {y} is not in {all:?}");
    }
}

#[test]
fn cut_lines_run_on_until_they_meet_on_either_way_round() {
    has(&square_piece([10., 20., 10., 10.], Corner::Meet, false), &[(120., -10.), (120., 60.), (-10., 60.), (-10., -10.)]);
    has(&square_piece([10.; 4], Corner::Meet, true), &[(110., -10.), (110., 60.), (-10., 60.), (-10., -10.)]);
}

#[test]
fn a_square_corner_goes_straight_out_from_where_the_sewing_line_meets_the_cut() {
    // Anticlockwise: the right side runs on down to the cut line of the bottom, and from there straight out.
    let o = square_piece([10., 20., 10., 10.], Corner::Square(true), false);
    has(&o, &[(100., -10.), (120., -10.)]);
    has(&square_piece([10., 20., 10., 10.], Corner::Step(0., 0.), false), &[(100., -10.), (120., 0.)]);
}

#[test]
fn a_step_can_stand_before_the_corner() {
    has(&square_piece([10., 20., 10., 10.], Corner::Step(5., -5.), false), &[(95., -10.), (120., -5.)]);
}

#[test]
fn a_mirrored_corner_covers_the_piece_when_it_is_folded_back() {
    // A leaning side: folded over the bottom hem, the allowance must follow the side.
    let p = [(0., 0.), (100., 0.), (120., 50.), (0., 50.)].map(|(x, y)| Pt::new(x, y));
    let sides = (0..4).map(|i| vec![p[i], p[(i + 1) % 4]]).collect();
    let o = Outline { sides, seams: vec![(30., 30.), (10., 10.), (10., 10.), (10., 10.)], corners: vec![Corner::Meet, Corner::Mirror(false), Corner::Meet, Corner::Meet], pleats: vec![], moved: 0., gap: 0. };
    let edge = 10. * (1f64 + 0.4 * 0.4).sqrt();
    // On the fold, and 30 mm below it as far out as 30 mm above it.
    has(&o, &[(100. + edge, 0.), (100. + edge + 12., -30.)]);
}

#[test]
fn sides_that_run_on_with_another_width_step_across() {
    // The second side leaves the first at under 2 degrees, so their cut lines meet over 300 mm away.
    let p = [(0., 0.), (100., 0.), (200., 3.), (200., 80.), (0., 80.)].map(|(x, y)| Pt::new(x, y));
    let sides = (0..5).map(|i| vec![p[i], p[(i + 1) % 5]]).collect();
    let o = Outline { sides, seams: vec![(0., 0.), (10., 10.), (10., 10.), (10., 10.), (10., 10.)], corners: vec![Corner::Meet; 5], pleats: vec![], moved: 0., gap: 0. };
    assert!(o.cut().concat().iter().all(|q| q.x < 230. && q.y > -11.), "{:?}", o.cut());
}

#[test]
fn names_of_corners_are_read() {
    assert_eq!(Corner::read("COIN_DEFAUT"), Corner::Meet);
    assert_eq!(Corner::read("COIN_PERP_TRIGO"), Corner::Square(true));
    assert_eq!(Corner::read("COIN_SYM_ATRIGO"), Corner::Mirror(false));
    assert_eq!(Corner::read("COIN_DECROCHE"), Corner::Step(0., 0.));
    assert_eq!(Corner::read("COIN_DECROCHE_10.000000_-10.000000"), Corner::Step(10., -10.));
    assert_eq!(Corner::read("something new"), Corner::Meet);
}

/// A square piece whose bottom has an allowance of 10 mm that its top shares.
fn model() -> Pattern {
    let mut m = square();
    let g = m.rec("Geom", &[("Mod", I(1))]);
    let p = [(0., 0.), (100., 0.), (100., 50.), (0., 50.)].map(|(x, y)| m.pt(g, x, y));
    let w = m.rec("VCout", &[("d", F(10.)), ("f", F(10.))]);
    let mut line = |a: usize, b: usize, w: i32| {
        let sc = m.rec("Sc", &[("Lieu", L(&[p[a], p[b]])), ("car", N(&[1, 1]))]);
        m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("VCout", I(w)), ("m", S("base"))])
    };
    let l = [line(0, 1, w), line(1, 2, 0), line(2, 3, w), line(3, 0, 0)];
    let pc = m.rec("Piec", &[("Geom", I(g)), ("m", S("base"))]);
    let c = m.rec("Cont", &[("Piec", I(pc)), ("ferme", I(1))]);
    for i in 0..4 {
        m.rec("Mrg", &[("Cont", I(c)), ("VCout", I(0)), ("Vther", I(0)), ("d", I(0)), ("f", I(l[i])), ("ld", I(p[i])), ("lf", I(p[(i + 1) % 4])), ("od", S("COIN_DEFAUT"))]);
    }
    import::read(m.b, "m").unwrap()
}

#[test]
fn setting_one_line_leaves_the_line_that_shared_its_width() {
    let mut p = model();
    let id = p.sheets.iter().find(|s| s.piece.as_ref().is_some_and(|q| !q.cut.is_empty())).unwrap().id;
    let low = |p: &Pattern| {
        let q = p.sheet(id).unwrap().piece.clone().unwrap();
        let y: Vec<f64> = q.cut.concat().iter().map(|p| p.y).collect();
        (y.iter().copied().fold(f64::MAX, f64::min), y.iter().copied().fold(f64::MIN, f64::max))
    };
    assert_eq!(low(&p), (-10., 60.));
    assert_eq!(p.seam_at(id, Pt::new(50., 0.), 1.), Ok((10., 10.)));
    p.set_seam(id, Pt::new(50., 0.), 1., (25., 25.)).unwrap();
    assert_eq!(low(&p), (-25., 60.));
    // A line without one gets its own.
    p.set_seam(id, Pt::new(100., 25.), 1., (15., 15.)).unwrap();
    assert_eq!(p.seam_at(id, Pt::new(100., 25.), 1.), Ok((15., 15.)));
    assert_eq!(p.seam_at(id, Pt::new(0., 25.), 1.), Ok((0., 0.)));
    assert!(p.set_seam(id, Pt::new(100., 25.), 1., (9000., 0.)).is_err());
    assert!(p.set_seam(id, Pt::new(50., 25.), 1., (10., 10.)).is_err(), "no line there");
}

/// Modaris keeps one width for a line and its mirrored copies.
#[test]
fn a_mirrored_copy_gets_the_same_width() {
    use modaros::store::Store;
    let mut m = square();
    let g = m.rec("Geom", &[("Mod", I(1))]);
    let p = [(0., 0.), (50., 0.), (50., 40.), (0., 60.)].map(|(x, y)| m.pt(g, x, y));
    let w = m.rec("VCout", &[("d", F(10.)), ("f", F(10.))]);
    let sc = m.rec("Sc", &[("Lieu", L(&[p[1], p[2]])), ("car", N(&[1, 1]))]);
    let line = m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("VCout", I(w)), ("m", S("base"))]);
    let v = m.rec("Vect", &[("Crb", I(0)), ("Geom", I(g)), ("Lieu", I(p[0])), ("c", I(p[3])), ("a", F(0.))]);
    let t = m.rec("Transpo", &[("f", I(v)), ("from", I(0)), ("to", I(0))]);
    let c = m.rec("CrTr", &[("Crb", I(line)), ("Transpo", I(t))]);
    m.rec("Crb", &[("CrTr", I(c)), ("Geom", I(g)), ("VCout", I(w)), ("m", S("base"))]);
    // Another line has the same record without being a copy.
    let sc = m.rec("Sc", &[("Lieu", L(&[p[2], p[3]])), ("car", N(&[1, 1]))]);
    m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("VCout", I(w)), ("m", S("base"))]);
    let mut q = import::read(m.b, "m").unwrap();
    let id = q.sheets.iter().find(|s| s.from == Some(g as i64)).unwrap().id;
    q.set_seam(id, Pt::new(50., 20.), 1., (25., 25.)).unwrap();
    let s = Store::parse(&q.source.as_ref().unwrap().bytes).unwrap();
    let crb = |f: &str| s.of_kind("Crb").into_iter().filter(|&k| s.int(k, "Geom") == s.now(g as i64).unwrap() && s.int(k, f) > 0).map(|k| s.int(k, "VCout")).collect::<Vec<_>>();
    let (own, copy) = (crb("Sc"), crb("CrTr"));
    assert_eq!(copy, [own[0]], "one record for both");
    assert_eq!((s.float(own[0], "d"), s.float(own[1], "d")), (Some(25.), Some(10.)));
}

fn area(p: &[Pt]) -> f64 {
    (0..p.len()).map(|i| p[i].x * p[(i + 1) % p.len()].y - p[i].y * p[(i + 1) % p.len()].x).sum::<f64>().abs() / 2.
}

fn upright(edge: f64, fold: f64) -> Pleat {
    let l = |x: f64| [Pt::new(x, -5.), Pt::new(x, 200.)];
    Pleat { edge: l(edge), fold: l(fold) }
}

#[test]
fn an_open_pleat_adds_twice_its_depth() {
    let p = [(0., 0.), (100., 0.), (100., 50.), (0., 50.)].map(|(x, y)| Pt::new(x, y));
    let far = |q: &[Pt]| q.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    let one = open_pleats(&p, &[upright(30., 40.)]);
    assert!((far(&one) - 120.).abs() < 1e-9 && (area(&one) - 6000.).abs() < 1e-6);
    // The other way round the right side stays where it is.
    let low = open_pleats(&p, &[upright(40., 30.)]).iter().map(|p| p.x).fold(f64::MAX, f64::min);
    assert!((low + 20.).abs() < 1e-9);
    // Each next pleat moves along with the cloth, in any order.
    for l in [[upright(30., 40.), upright(60., 65.)], [upright(60., 65.), upright(30., 40.)]] {
        let two = open_pleats(&p, &l);
        assert!((far(&two) - 130.).abs() < 1e-9 && (area(&two) - 6500.).abs() < 1e-6, "{two:?}");
    }
}

#[test]
fn a_slanted_edge_zigzags_over_a_pleat() {
    // The top rises from 50 to 100; under the pleat it is cut three times: up, down and up again.
    let p = [(0., 0.), (100., 0.), (100., 100.), (0., 50.)].map(|(x, y)| Pt::new(x, y));
    let q = open_pleats(&p, &[upright(40., 60.)]);
    for (x, y) in [(40., 70.), (60., 80.), (80., 70.), (100., 80.), (140., 100.)] {
        assert!(q.iter().any(|p| p.dist(Pt::new(x, y)) < 1e-9), "{x}, {y} is not in {q:?}");
    }
}

#[test]
fn a_pleat_beside_the_piece_changes_nothing() {
    let p = [(0., 0.), (100., 0.), (100., 50.), (0., 50.)].map(|(x, y)| Pt::new(x, y));
    assert_eq!(open_pleats(&p, &[upright(300., 310.)]).len(), 4);
    assert_eq!(open_pleats(&p, &[upright(30., 30.)]).len(), 4);
}

/// How many of a piece a garment needs, the cloth, and how it lies, as a model keeps them.
#[test]
fn a_part_lies_along_the_grain_line_and_is_turned_over_when_the_model_says_so() {
    use modaros::cloth;
    let build = |over: i32| {
        let mut m = Mdl::new();
        let md = m.rec("Mod", &[("cur", I(1))]);
        let g = m.rec("Geom", &[("Mod", I(md))]);
        let p = [(0., 0.), (40., 0.), (40., 100.), (0., 60.)].map(|(x, y)| m.pt(g, x, y));
        let pc = m.rec("Piec", &[("Geom", I(g)), ("m", S("base")), ("a", F(0.)), ("sy", I(over))]);
        let c = m.rec("Cont", &[("Piec", I(pc)), ("ferme", I(1))]);
        for i in 0..4 {
            let l = m.line(g, &[p[i], p[(i + 1) % 4]]);
            m.rec("Mrg", &[("Cont", I(c)), ("d", I(0)), ("f", I(l)), ("ld", I(p[i])), ("lf", I(p[(i + 1) % 4]))]);
        }
        let (a, b) = (m.pt(g, 20., 10.), m.pt(g, 20., 50.));
        let v = m.rec("Vect", &[("Crb", I(0)), ("Geom", I(g)), ("Lieu", I(a)), ("c", I(b)), ("a", F(0.))]);
        m.rec("Rep", &[("Piec", I(pc)), ("Vect", I(v)), ("m", S("base")), ("n", S("DF"))]);
        m.rec("Chp", &[("ch", S("P1")), ("nom", S("#nom")), ("ref", I(pc))]);
        let var = m.rec("Var", &[("Mod", I(md))]);
        let cmp = m.rec("Cmp", &[("Piec", I(pc))]);
        let art = m.rec("ArtP", &[("Cmp", I(cmp)), ("Var", I(var))]);
        for (what, n) in [("#nb_p_s", 1), ("#nb_p_d", 2)] {
            m.rec("Chp", &[("ent", I(n)), ("nom", S(what)), ("ref", I(art))]);
        }
        m.rec("Chp", &[("ch", S("T")), ("nom", S("#ttiss")), ("ref", I(art))]);
        let p = import::read(m.b, "m").unwrap();
        cloth::parts(&p, &[]).unwrap().remove(0).1.remove(0)
    };
    let q = build(0);
    assert_eq!((q.name.as_str(), q.fabric.as_str(), q.single, q.pairs), ("P1", "T", 1, 2));
    let has = |q: &cloth::Part, x: f64, y: f64| q.outline.iter().any(|p| p.dist(Pt::new(x, y)) < 1e-4);
    // The slanted end is at 60 on one edge and at 100 on the other.
    assert!(has(&q, 100., 0.) && has(&q, 60., 40.), "{:?}", q.outline);
    let o = build(1);
    assert!(has(&o, 100., 40.) && has(&o, 60., 0.), "{:?}", o.outline);
}
