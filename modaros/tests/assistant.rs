use modaros::{assistant::*, geom::Pt, model::*};
use std::sync::Arc;

fn line(p: &mut Pattern, s: Id, pts: &[(f64, f64)]) {
    let pts = pts.iter().map(|&(x, y)| LinePt { at: Pt::new(x, y), corner: true, rec: None }).collect();
    p.add_object(s, Shape::Line { pts, closed: false });
}

fn texts(p: &Pattern) -> Vec<String> {
    look(p).into_iter().filter(|a| a.kind != Kind::Tip).map(|a| a.text).collect()
}

#[test]
fn an_empty_desk_gets_a_tip_and_a_clean_one_nothing() {
    let mut p = Pattern::new("t");
    assert!(look(&p).iter().all(|a| a.kind == Kind::Tip) && !look(&p).is_empty());
    let s = p.add_sheet("a");
    line(&mut p, s, &[(0., 0.), (100., 0.)]);
    line(&mut p, s, &[(100., 0.), (100., 50.)]);
    assert!(look(&p).is_empty(), "{:?}", look(&p));
}

#[test]
fn lines_that_almost_meet_are_found_once_with_the_place() {
    let mut p = Pattern::new("t");
    let s = p.add_sheet("a");
    line(&mut p, s, &[(0., 0.), (100., 0.)]);
    line(&mut p, s, &[(101.5, 0.), (150., 50.)]);
    let l = look(&p);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(l[0].text.contains("1.5 mm") && l[0].kind == Kind::Problem);
    assert_eq!(l[0].at, vec![(s, Some(Pt::new(100., 0.)))]);
}

#[test]
fn a_line_that_almost_closes_is_found() {
    let mut p = Pattern::new("t");
    let s = p.add_sheet("a");
    line(&mut p, s, &[(0., 0.), (100., 0.), (100., 100.), (0., 2.)]);
    assert!(texts(&p).iter().any(|t| t.contains("almost closes") && t.contains("2.0 mm")), "{:?}", texts(&p));
}

fn piece(side: f64) -> Option<PieceLine> {
    let p = [(0., 0.), (side, 0.), (side, 50.), (0., 50.)].map(|(x, y)| Pt::new(x, y));
    Some(PieceLine { sides: (0..4).map(|i| vec![p[i], p[(i + 1) % 4]]).collect(), ..Default::default() })
}

#[test]
fn sides_are_measured_and_the_difference_told() {
    let mut p = Pattern::new("t");
    let (a, b) = (p.add_sheet("a"), p.add_sheet("b"));
    p.sheet_mut(a).unwrap().piece = piece(100.);
    p.sheet_mut(b).unwrap().piece = piece(103.);
    let near = |id| side_near(p.sheet(id).unwrap(), Pt::new(40., 1.), 5.).unwrap();
    assert_eq!(near(a).what, What::Side(0));
    assert!(side_near(p.sheet(a).unwrap(), Pt::new(50., 25.), 5.).is_none());
    let f = compare(&p, [near(a), near(b)], None).unwrap();
    assert_eq!((f.rows.len(), f.worst().unwrap().a, f.worst().unwrap().b), (1, 100., 103.));
}

#[test]
fn the_same_advice_for_many_pieces_is_given_once() {
    let mut p = Pattern::new("t");
    for n in 0..6 {
        let s = p.add_sheet(&format!("p{n}"));
        p.sheet_mut(s).unwrap().piece = piece(100.);
    }
    let l = look(&p);
    assert_eq!((l.len(), l[0].at.len()), (1, 6));
    assert!(l[0].text.ends_with("p0, p1, p2, p3 and 2 more"), "{}", l[0].text);
}

#[test]
fn it_forgets_sides_that_are_gone() {
    let mut p = Pattern::new("t");
    let a = p.add_sheet("a");
    p.sheet_mut(a).unwrap().piece = piece(100.);
    let mut h = Assistant::default();
    h.first = Some(Side { sheet: a, what: What::Side(1) });
    h.refresh(&Arc::new(p.clone()));
    assert!(h.first.is_some() && !h.busy());
    p.delete_sheet(a);
    h.refresh(&Arc::new(p));
    assert!(h.first.is_none());
}

#[test]
fn sides_of_two_pieces_that_match_are_partners_and_odd_notches_are_told() {
    let mut p = Pattern::new("t");
    let (a, b) = (p.add_sheet("front"), p.add_sheet("back"));
    // 200 x 50 and 200 x 90: only the long sides are alike.
    for (s, h) in [(a, 50.), (b, 90.)] {
        let q = [(0., 0.), (200., 0.), (200., h), (0., h)].map(|(x, y)| Pt::new(x, y));
        p.sheet_mut(s).unwrap().piece = Some(PieceLine { sides: (0..4).map(|i| vec![q[i], q[(i + 1) % 4]]).collect(), ..Default::default() });
    }
    assert_eq!(partners(&p).len(), 1);
    assert!(look_at_partners(&p, None).is_empty());
    for (s, x) in [(a, 50.), (b, 50.), (b, 90.)] {
        p.add_object(s, Shape::Notch { at: Pt::new(x, 0.), angle: 0., depth: 5. });
    }
    let l = look_at_partners(&p, None);
    assert!(l.len() == 1 && l[0].text.ends_with("1 and 2 notches"), "{l:?}");
}

#[test]
fn facts_follow_the_current_piece() {
    let mut p = Pattern::new("t");
    let a = p.add_sheet("a");
    assert!(facts(&p, a).is_none());
    p.sheet_mut(a).unwrap().piece = piece(100.);
    let f = facts(&p, a).unwrap();
    assert_eq!((f.width, f.height, f.around, f.seam), (100., 50., 300., None));
}
