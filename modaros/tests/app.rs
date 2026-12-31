use eframe::egui::{Event, Key, Modifiers, Rect, pos2, vec2};
use modaros::app::*;
use modaros::catalog::Catalog;
use modaros::geom::{BBox, Pt};
use modaros::glyph;
use modaros::model::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
mod common;

#[derive(Default)]
struct Said {
    answer: Option<Answer>,
    open: Option<PathBuf>,
    save: Option<PathBuf>,
    recover: Option<Answer>,
    asked: usize,
    told: Vec<String>,
}
struct Fake(Rc<RefCell<Said>>);
impl Ask for Fake {
    fn save_changes(&mut self, _: &str) -> Answer {
        let mut s = self.0.borrow_mut();
        s.asked += 1;
        s.answer.unwrap_or(Answer::Cancel)
    }
    fn yes_no(&mut self, _: &str) -> bool { true }
    fn recover(&mut self, text: &str) -> Answer {
        let mut s = self.0.borrow_mut();
        s.told.push(text.into());
        s.recover.unwrap_or(Answer::Save)
    }
    fn open_path(&mut self) -> Option<PathBuf> { self.0.borrow().open.clone() }
    fn save_path(&mut self, _: &str, _: bool) -> Option<PathBuf> { self.0.borrow().save.clone() }
    fn tell(&mut self, t: &str) { self.0.borrow_mut().told.push(t.into()) }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("modaros-app-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn app(name: &str) -> (App, Rc<RefCell<Said>>, PathBuf) {
    let d = dir(name);
    let s = Rc::new(RefCell::new(Said::default()));
    (App::new(Box::new(Fake(s.clone())), d.join("recovery")), s, d)
}

fn key(k: Key, m: Modifiers) -> Vec<Event> {
    vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }]
}

#[test]
fn view_converts_both_ways() {
    let v = View { center: Pt::new(120., -40.), scale: 1.7 };
    let r = Rect::from_min_size(pos2(10., 20.), vec2(800., 600.));
    let p = Pt::new(33.25, 81.5);
    assert!(v.to_model(r, v.to_screen(r, p)).dist(p) < 1e-3);
    // y goes up on the desk.
    assert!(v.to_screen(r, Pt::new(0., 10.)).y < v.to_screen(r, Pt::new(0., 0.)).y);
}

#[test]
fn zoom_keeps_point_under_cursor() {
    let mut v = View { center: Pt::new(0., 0.), scale: 1. };
    let r = Rect::from_min_size(pos2(0., 0.), vec2(800., 600.));
    let at = pos2(700., 100.);
    let before = v.to_model(r, at);
    v.zoom_at(r, at, 2.);
    assert!((v.scale - 2.).abs() < 1e-12 && v.to_model(r, at).dist(before) < 1e-3);
    for _ in 0..200 { v.zoom_at(r, at, 2.); }
    assert!(v.scale.is_finite() && v.scale < 1e4);
    for _ in 0..400 { v.zoom_at(r, at, 0.5); }
    assert!(v.scale > 0.);
}

#[test]
fn fit_shows_whole_box() {
    let mut v = View { center: Pt::new(0., 0.), scale: 1. };
    let r = Rect::from_min_size(pos2(0., 0.), vec2(800., 600.));
    let b = BBox { min: Pt::new(100., 200.), max: Pt::new(5100., 900.) };
    v.fit(b, r);
    for p in [b.min, b.max] { assert!(r.contains(v.to_screen(r, p))); }
}

#[test]
fn every_ready_command_does_something() {
    let c = Catalog::load();
    for k in c.commands() {
        if modaros::catalog::is_ready(&k.id) {
            assert!(App::handles(&k.id), "{} {}", k.id, k.label);
        }
    }
}

#[test]
fn not_ready_command_changes_nothing() {
    let (mut a, _, _) = app("nr");
    let before = a.pattern().clone();
    a.run("bezier");
    assert_eq!(*a.pattern(), before);
    assert_eq!(a.help, "not ready yet");
}

#[test]
fn shortcuts_find_their_commands() {
    let c = Catalog::load();
    let hit = |e: Vec<Event>, typing| shortcut_hit(&c, 0, &e, typing);
    assert_eq!(hit(key(Key::O, Modifiers::COMMAND | Modifiers::CTRL), false).as_deref(), Some("open_model"));
    assert_eq!(hit(key(Key::O, Modifiers::COMMAND | Modifiers::CTRL), true).as_deref(), Some("open_model"));
    assert_eq!(hit(key(Key::F3, Modifiers::NONE), false).as_deref(), Some("page 3"));
    assert_eq!(hit(key(Key::F1, Modifiers::ALT), false).as_deref(), Some("page 9"));
    assert_eq!(hit(key(Key::F8, Modifiers::ALT), false).as_deref(), Some("page 0"));
    assert_eq!(hit(key(Key::P, Modifiers::SHIFT), false).as_deref(), Some("curve_points"));
    assert_eq!(hit(key(Key::P, Modifiers::SHIFT), true), None);
    assert_eq!(hit(key(Key::J, Modifiers::NONE), false).as_deref(), Some("arrange_all"));
    // The toolkit reports Ctrl+C and Ctrl+X as clipboard events.
    assert_eq!(hit(vec![Event::Copy], false).as_deref(), Some("copy"));
    assert_eq!(hit(vec![Event::Cut], false).as_deref(), Some("quit"));
    assert_eq!(hit(vec![Event::Cut], true), None);
    assert_eq!(hit(vec![Event::Text(">".into())], false).as_deref(), Some("enlarge"));
}

#[test]
fn a_shared_shortcut_goes_to_the_open_page_first() {
    let c = Catalog::load();
    let shared = shared_shortcuts(&c);
    assert!(!shared.is_empty());
    // "v" belongs to Developed on page F1; no other page may take it away there.
    let hit = shortcut_hit(&c, 1, &key(Key::V, Modifiers::NONE), false).unwrap();
    assert_eq!(hit, "developed");
}

#[test]
fn open_failure_keeps_pattern() {
    let (mut a, s, d) = app("bad");
    a.run("new_sheet");
    a.history.mark_saved();
    let before = a.pattern().clone();
    let f = d.join("x.mdl");
    std::fs::write(&f, b"\xf7\xffINCALEFID\xfb").unwrap();
    s.borrow_mut().open = Some(f);
    a.run("open_model");
    assert_eq!(*a.pattern(), before);
    assert_eq!(s.borrow().told.len(), 1);
}

#[test]
fn quit_and_open_ask_about_changes() {
    let (mut a, s, d) = app("ask");
    a.run("quit");
    assert!(a.quitting && s.borrow().asked == 0);
    a.quitting = false;
    a.run("new_sheet");
    let before = a.pattern().clone();
    for cmd in ["quit", "open_model", "new"] {
        a.run(cmd);
        assert!(!a.quitting && *a.pattern() == before, "{cmd}");
    }
    assert_eq!(s.borrow().asked, 3);
    // Saving on the way out.
    s.borrow_mut().answer = Some(Answer::Save);
    s.borrow_mut().save = Some(d.join("a.mdro"));
    a.run("quit");
    assert!(a.quitting);
    assert_eq!(modaros::file::load(&d.join("a.mdro")).unwrap(), before);
}

#[test]
fn cancelled_save_box_does_not_quit() {
    let (mut a, s, _) = app("cancel");
    a.run("new_sheet");
    s.borrow_mut().answer = Some(Answer::Save);
    a.run("quit");
    assert!(!a.quitting);
}

#[test]
fn sheet_commands_can_be_undone() {
    let (mut a, _, _) = app("sheets");
    a.run("new_sheet");
    a.run("copy");
    assert_eq!(a.pattern().sheets.len(), 2);
    a.run("delete");
    assert_eq!(a.pattern().sheets.len(), 1);
    a.run("undo");
    assert_eq!(a.pattern().sheets.len(), 2);
    a.run("select_all_sheets");
    assert_eq!(a.selected.len(), 2);
    a.run("delete");
    assert_eq!(a.pattern().sheets.len(), 0);
    assert!(a.selected.is_empty());
}

#[test]
fn insert_model_is_one_undo_step_and_keeps_its_source() {
    let (mut a, s, d) = app("insert");
    a.run("new_sheet");
    let mut p = Pattern::new("other");
    for n in ["x", "y"] { p.add_sheet(n); }
    p.source = Some(Source { name: "o.mdl".into(), bytes: std::sync::Arc::new(vec![1, 2]), not_understood: vec![] });
    let f = d.join("o.mdro");
    modaros::file::save(&p, &f).unwrap();
    s.borrow_mut().open = Some(f);
    a.run("insert_model");
    assert_eq!(a.pattern().sheets.len(), 3);
    let mut ids: Vec<_> = a.pattern().sheets.iter().map(|s| s.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3);
    assert!(a.pattern().source.is_some() || !a.pattern().more_sources.is_empty());
    a.run("undo");
    assert_eq!(a.pattern().sheets.len(), 1);
}

#[test]
fn an_imported_model_is_saved_as_a_modaros_file() {
    let (mut a, s, d) = app("import");
    let f = d.join("a.dxf");
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n8\n1\n90\n4\n70\n1\n10\n0\n20\n0\n10\n20\n20\n0\n10\n20\n20\n10\n10\n0\n20\n10\n0\nENDSEC\n0\nEOF\n";
    std::fs::write(&f, dxf).unwrap();
    s.borrow_mut().open = Some(f.clone());
    s.borrow_mut().save = Some(d.join("b"));
    a.run("open_model");
    a.run("save");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), dxf, "the original is untouched");
    assert!(d.join("b.mdro").exists());
    assert!(!a.history.dirty());
}

#[test]
fn recovery_copy_is_written_and_removed() {
    let (mut a, _, d) = app("auto");
    a.tick(0.);
    a.run("new_sheet");
    a.tick(60.);
    assert!(modaros::file::find_recovery(&d.join("recovery")).is_empty());
    a.tick(130.);
    assert_eq!(modaros::file::find_recovery(&d.join("recovery")).len(), 1);
    a.leave();
    assert!(modaros::file::find_recovery(&d.join("recovery")).is_empty());
}

#[test]
fn every_page_and_tool_has_an_icon() {
    let c = Catalog::load();
    let mut missing = Vec::new();
    for n in 0..=9 {
        for p in c.page(n) {
            for e in p.items {
                if let modaros::catalog::Entry::Command(k) = e {
                    if !glyph::has(&k.id) { missing.push(k.id); }
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
    glyph::check().unwrap();
}

#[test]
fn work_left_by_a_crash_is_brought_back() {
    let (mut a, s, d) = app("crash");
    let r = d.join("recovery");
    let mut p = Pattern::new("lost");
    p.add_sheet("sleeve");
    modaros::file::write_recovery(&r, &p, Some(&d.join("shirt.mdro"))).unwrap();
    std::fs::rename(&modaros::file::find_recovery(&r)[0].file, r.join("1.mdro")).unwrap();
    std::fs::write(r.join("77.lock"), "").unwrap();
    a.start();
    assert_eq!(*a.pattern(), p);
    assert!(a.history.dirty() && a.title() == "shirt.mdro");
    assert!(!r.join("1.mdro").exists());
    assert_eq!(modaros::file::find_recovery(&r).len(), 1, "still safe if this one crashes too");
    assert_eq!(s.borrow().told.len(), 1);
    assert!(!r.join("77.lock").exists(), "marks of programs that are gone are cleared");
    a.leave();
    assert_eq!(std::fs::read_dir(&r).unwrap().count(), 0);
}

#[test]
fn work_open_in_another_modaros_is_left_alone() {
    let (mut a, _, d) = app("two");
    let r = d.join("recovery");
    let mut p = Pattern::new("theirs");
    p.add_sheet("x");
    modaros::file::write_recovery(&r, &p, None).unwrap();
    let theirs = modaros::file::hold(&r);
    assert!(theirs.is_some());
    a.start();
    assert!(a.pattern().sheets.is_empty());
    assert_eq!(modaros::file::find_recovery(&r).len(), 1);
}

#[test]
fn units_are_written_correctly() {
    assert_eq!(Unit::Cm.show(123.4), "12.34 cm");
    assert_eq!(Unit::InchFraction.show(25.4 * 1.75), "1 3/4 in");
    assert_eq!(Unit::InchFraction.show(-25.4 / 2.0), "-1/2 in");
    assert_eq!(Unit::InchFraction.show(0.0), "0 in");
    assert_eq!(Unit::Inch(16).show(25.4), "16.0 1/16 in");
}

/// A pattern of three sheets; the last one is current.
fn three(name: &str) -> (App, Rc<RefCell<Said>>, PathBuf, Vec<Id>) {
    let (mut a, s, d) = app(name);
    (0..3).for_each(|_| a.run("new_sheet"));
    let ids = a.pattern().sheets.iter().map(|s| s.id).collect();
    (a, s, d, ids)
}

#[test]
fn delete_takes_the_sheet_clicked_last() {
    let (mut a, _, _, id) = three("last");
    a.run("arrange");
    a.click(Pt::new(0., 0.), Some(id[0]));
    a.click(Pt::new(5., 5.), None);
    a.run("selection");
    a.click(Pt::new(0., 0.), Some(id[2]));
    a.run("delete");
    assert!(a.pattern().sheet(id[0]).is_some() && a.pattern().sheet(id[2]).is_none());
}

#[test]
fn clicking_inside_a_selection_keeps_it() {
    let (mut a, _, _, id) = three("keep");
    a.run("select_all_sheets");
    a.run("selection");
    a.click(Pt::new(0., 0.), Some(id[1]));
    assert_eq!(a.selected.len(), 3);
}

#[test]
fn commands_leave_hidden_sheets_alone() {
    let (mut a, _, _, id) = three("hidden");
    a.set_current(id[1]);
    a.run("selective_visu");
    a.run("next");
    assert_eq!(a.pattern().current, Some(id[1]), "Next stays among the sheets on view");
    a.run("new_sheet");
    let new = a.pattern().current.unwrap();
    assert_eq!(a.shown().iter().map(|s| s.id).collect::<Vec<_>>(), [id[1], new]);
    a.run("copy");
    assert_eq!(a.shown().len(), 3);
    for _ in 0..3 {
        a.run("delete");
        let c = a.pattern().current.unwrap();
        assert!(a.shown().iter().any(|s| s.id == c), "the current sheet is always on view");
    }
    assert!(a.pattern().sheet(id[0]).is_some() && a.pattern().sheet(id[2]).is_some());
    a.run("undo");
    let c = a.pattern().current.unwrap();
    assert!(a.shown().iter().any(|s| s.id == c));
}

/// Leaves a recovery copy of `lost` for `shirt.mdro`, as a crash would.
fn crash(d: &std::path::Path, lost: &Pattern) -> PathBuf {
    let r = d.join("recovery");
    modaros::file::write_recovery(&r, lost, Some(&d.join("shirt.mdro"))).unwrap();
    std::fs::rename(&modaros::file::find_recovery(&r)[0].file, r.join("1.mdro")).unwrap();
    r
}

#[test]
fn an_old_recovery_copy_cannot_replace_newer_work() {
    let (mut a, s, d) = app("older");
    crash(&d, &Pattern::new("old"));
    std::thread::sleep(std::time::Duration::from_millis(50));
    let mut newer = Pattern::new("new");
    newer.add_sheet("x");
    let f = d.join("shirt.mdro");
    modaros::file::save(&newer, &f).unwrap();
    a.start();
    assert!(s.borrow().told[0].contains("saved again after"), "{:?}", s.borrow().told);
    assert_eq!(a.path, None, "Save asks for a new name");
    assert_eq!(modaros::file::load(&f).unwrap(), newer);
}

#[test]
fn a_recovery_copy_can_be_deleted_or_kept() {
    let (mut a, s, d) = app("choice");
    let r = crash(&d, &Pattern::new("old"));
    s.borrow_mut().recover = Some(Answer::Cancel);
    a.start();
    assert!(r.join("1.mdro").exists());
    s.borrow_mut().recover = Some(Answer::Discard);
    a.start();
    assert!(!r.join("1.mdro").exists());
    assert_eq!(a.pattern().name, "New model");
}

#[test]
fn a_model_is_saved_as_a_new_mdl() {
    use common::*;
    let (mut a, said, d) = app("mdl");
    let original = d.join("a.mdl");
    std::fs::write(&original, graded().0.b).unwrap();
    a.open(&original);
    a.notes.clear();
    a.run("semi_circular");
    let s = &a.pattern().sheets[0];
    let (on, at) = (Some(s.id), [(20., 20.), (40., 30.), (60., 20.)].map(|(x, y)| s.to_desk(Pt::new(x, y))));
    at.iter().for_each(|&q| a.click(q, on));
    a.finish_curve();
    assert!(a.history.dirty());
    // Until it is offered, the name gets the ending of Modaros's own files.
    said.borrow_mut().save = Some(d.join("b.mdl"));
    a.mdl_offered = false;
    a.run("save_as");
    assert!(d.join("b.mdl.mdro").exists() && !d.join("b.mdl").exists());
    a.mdl_offered = true;
    a.run("save_as");
    assert!(d.join("b.mdl").exists() && !a.history.dirty() && a.title() == "b.mdl", "{:?}", said.borrow().told);
    said.borrow_mut().save = Some(original.clone());
    a.run("save_as");
    assert!(said.borrow().told.last().unwrap().contains("already a file"));
    assert_eq!(std::fs::read(&original).unwrap(), graded().0.b);
    // Work that does not fit in the file still counts as not saved.
    a.run("new_sheet");
    said.borrow_mut().save = Some(d.join("c.mdl"));
    a.run("save_as");
    assert!(d.join("c.mdl").exists() && a.history.dirty());
}

#[test]
fn a_new_model_asks_for_its_sizes() {
    let (mut a, _, _) = app("sizes");
    assert!(a.pattern().is_own_model());
    a.run("new");
    let z = a.sizing.as_mut().unwrap();
    (z.sizes, z.base) = ("36, 38, 40".into(), "S".into());
    a.finish_sizing();
    assert!(a.sizing.as_ref().unwrap().wrong.contains("base size"), "the window stays");
    a.sizing.as_mut().unwrap().base = "38".into();
    a.finish_sizing();
    assert!(a.sizing.is_none() && a.pattern().sheets.len() == 1);
    assert_eq!(a.sizes()[0].sizes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["36", "38", "40"]);
    // The sizes can be changed, and that can be undone.
    a.run("rename_sizes");
    a.sizing.as_mut().unwrap().sizes = "34, 36, 38, 40".into();
    a.finish_sizing();
    assert_eq!(a.sizes()[0].sizes.len(), 4);
    a.run("undo");
    assert_eq!(a.sizes()[0].sizes.len(), 3);
}

#[test]
fn lines_can_be_typed_and_drawn_beside_the_sheet() {
    let (mut a, _, _) = app("typed");
    a.run("new_sheet");
    let id = a.pattern().sheets[0].id;
    let ends = |a: &App, n: usize| match &a.pattern().sheets[0].objects[n].shape {
        Shape::Line { pts, .. } => (pts[0].at, pts[1].at),
        _ => panic!(),
    };
    a.run("straight");
    a.click(Pt::new(50., 50.), Some(id));
    a.by = ["1000".into(), "".into()];
    a.draw_typed();
    let (p, q) = ends(&a, 0);
    assert_eq!(q - p, Pt::new(1000., 0.));
    // From its end, well above the sheet.
    a.run("straight");
    let s = &a.pattern().sheets[0];
    let end = s.at + q - s.bounds().min;
    a.click(end, Some(id));
    a.click(end + Pt::new(0., 700.), None);
    assert_eq!(ends(&a, 1), (q, q + Pt::new(0., 700.)));
}

#[test]
fn grain_lines_and_quantities_with_the_tools() {
    let (mut a, _, _) = app("grain");
    a.run("new_sheet");
    a.run("variant");
    assert!(a.quantities.is_none() && a.help.contains("no pieces"));
    let id = a.pattern().sheets[0].id;
    a.history.edit("t", |p| {
        let q = [(0., 0.), (200., 0.), (200., 100.), (0., 100.)].map(|(x, y)| Pt::new(x, y));
        for i in 0..4 {
            let ends = [q[i], q[(i + 1) % 4]].map(|q| p.spot(id, q, 0.1));
            p.add_line(&ends).unwrap();
        }
        p.cut_out(id, &[Pt::new(100., 50.)], "front").unwrap();
    });
    a.run("industrialisation_axis");
    let desk = |a: &App, n: usize, x: f64, y: f64| { let s = &a.pattern().sheets[n]; s.at + Pt::new(x, y) - s.bounds().min };
    let p = desk(&a, 0, 50., 50.);
    a.click(p, Some(id));
    assert!(a.help.contains("drawing"));
    let front = a.pattern().sheets[1].id;
    let (p, q) = (desk(&a, 1, 100., 20.), desk(&a, 1, 101., 80.));
    a.click(p, Some(front));
    a.click(q, None);
    assert_eq!(a.help, "Grain line drawn");
    a.run("variant");
    a.quantities.as_mut().unwrap().rows[0].cells = ["".into(), "one".into(), "A".into()];
    a.finish_quantities();
    assert!(a.quantities.as_ref().unwrap().wrong.contains("whole numbers"));
    a.quantities.as_mut().unwrap().rows[0].cells[1] = "1".into();
    a.finish_quantities();
    assert!(a.quantities.is_none());
    let l = a.pattern().quantities().unwrap();
    assert_eq!((l[0].single, l[0].pairs, l[0].fabric.as_str()), (0, 1, "A"));
    a.run("undo");
    assert_eq!(a.pattern().quantities().unwrap()[0].single, 1);
}
