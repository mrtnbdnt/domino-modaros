use modaros::geom::Pt;
use modaros::model::*;

fn boxed(p: &mut Pattern, name: &str, w: f64, h: f64) -> Id {
    let id = p.add_sheet(name);
    let pts = [(0., 0.), (w, 0.), (w, h), (0., h)].map(|(x, y)| LinePt { at: Pt::new(x, y), corner: true, rec: None }).to_vec();
    p.add_object(id, Shape::Line { pts, closed: true });
    id
}

#[test]
fn copy_sheet_gets_new_ids() {
    let mut p = Pattern::new("a");
    let a = boxed(&mut p, "front", 100., 50.);
    let b = p.copy_sheet(a).unwrap();
    assert_ne!(a, b);
    assert_ne!(p.sheet(a).unwrap().objects[0].id, p.sheet(b).unwrap().objects[0].id);
    assert_eq!(p.current, Some(b));
    assert!(p.copy_sheet(9999).is_none());
}

#[test]
fn delete_current_selects_neighbour() {
    let mut p = Pattern::new("a");
    let (a, b, c) = (p.add_sheet("a"), p.add_sheet("b"), p.add_sheet("c"));
    p.current = Some(b);
    p.delete_sheet(b);
    assert_eq!(p.current, Some(c));
    p.delete_sheet(c);
    assert_eq!(p.current, Some(a));
    p.delete_sheet(a);
    assert_eq!(p.current, None);
}

#[test]
fn step_sheet_wraps_round() {
    let mut p = Pattern::new("a");
    p.step_sheet(1);
    assert_eq!(p.current, None);
    let (a, b) = (p.add_sheet("a"), p.add_sheet("b"));
    assert_eq!(p.current, Some(b));
    p.step_sheet(1);
    assert_eq!(p.current, Some(a));
    p.step_sheet(-1);
    assert_eq!(p.current, Some(b));
}

#[test]
fn arrange_leaves_no_overlap() {
    let mut p = Pattern::new("a");
    for (i, (w, h)) in [(100., 50.), (700., 300.), (20., 900.), (450., 10.), (300., 300.)].into_iter().enumerate() {
        boxed(&mut p, &i.to_string(), w, h);
    }
    p.arrange(1000.);
    for (i, a) in p.sheets.iter().enumerate() {
        for b in &p.sheets[i + 1..] {
            assert!(!a.placed().overlaps(&b.placed()), "{} and {}", a.name, b.name);
        }
    }
}

#[test]
fn empty_sheet_has_a_usable_size() {
    let mut p = Pattern::new("a");
    let a = p.add_sheet("a");
    let b = p.sheet(a).unwrap().bounds();
    assert!(b.width() > 0. && b.height() > 0. && b.width().is_finite());
}

#[test]
fn undo_and_redo_restore_exactly() {
    let mut h = History::new(Pattern::new("a"));
    let before = h.now().clone();
    h.edit("New Sheet", |p| { p.add_sheet("x"); });
    let after = h.now().clone();
    assert_eq!(h.undo().as_deref(), Some("New Sheet"));
    assert_eq!(*h.now(), before);
    assert_eq!(h.redo().as_deref(), Some("New Sheet"));
    assert_eq!(*h.now(), after);
    assert!(h.redo().is_none());
}

#[test]
fn edit_after_undo_drops_redo() {
    let mut h = History::new(Pattern::new("a"));
    h.edit("1", |p| { p.add_sheet("x"); });
    h.undo();
    h.edit("2", |p| { p.add_sheet("y"); });
    assert!(h.redo().is_none());
}

#[test]
fn dirty_follows_saved_state() {
    let mut h = History::new(Pattern::new("a"));
    assert!(!h.dirty());
    h.edit("1", |p| { p.add_sheet("x"); });
    h.mark_saved();
    h.edit("2", |p| { p.add_sheet("y"); });
    assert!(h.dirty());
    h.undo();
    assert!(!h.dirty());
    h.undo();
    assert!(h.dirty());
}

#[test]
fn edit_that_changes_nothing_adds_no_step() {
    let mut h = History::new(Pattern::new("a"));
    h.edit("nothing", |_| {});
    assert!(h.undo().is_none() && !h.dirty());
}
