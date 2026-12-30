use modaros::app::*;
use modaros::geom::Pt;
use modaros::model::*;
use std::path::PathBuf;
mod common;
use common::*;
use eframe::egui::{Event, Key, Modifiers};

struct Quiet;
impl Ask for Quiet {
    fn save_changes(&mut self, _: &str) -> Answer { Answer::Discard }
    fn yes_no(&mut self, _: &str) -> bool { true }
    fn recover(&mut self, _: &str) -> Answer { Answer::Cancel }
    fn open_path(&mut self) -> Option<PathBuf> { None }
    fn save_path(&mut self, _: &str, _: bool) -> Option<PathBuf> { None }
    fn tell(&mut self, t: &str) { panic!("{t}") }
}

fn opened(name: &str) -> App {
    opened_with(name, square())
}

fn opened_with(name: &str, m: Mdl) -> App {
    let d = std::env::temp_dir().join(format!("modaros-reshape-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("sq.mdl");
    std::fs::write(&f, m.b).unwrap();
    let mut a = App::new(Box::new(Quiet), d.join("recovery"));
    a.open(&f);
    a.notes.clear();
    a
}
fn desk(a: &App, x: f64, y: f64) -> (Pt, Option<Id>) {
    let s = &a.pattern().sheets[0];
    (s.to_desk(Pt::new(x, y)), Some(s.id))
}
fn width(a: &App) -> f64 { a.pattern().sheets[0].bounds().width() - 2. * MARGIN }

#[test]
fn drag_type_undo_and_redo() {
    let mut a = opened("all");
    a.run("COM_RESHAPE", "0");
    let (p, on) = desk(&a, 100., 0.);
    a.drag_start(p, on);
    a.drag_end(p + Pt::new(30., 0.));
    assert!((width(&a) - 130.).abs() < 1e-3, "{} {}", width(&a), a.help);
    // The same point is still picked, so a distance can be typed.
    a.by = ["-10,5".into(), "".into()];
    a.move_typed();
    assert!((width(&a) - 119.5).abs() < 1e-3);
    a.run("COM_UNDO", "0");
    assert!((width(&a) - 130.).abs() < 1e-3);
    let y = Event::Key { key: Key::Y, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::CTRL };
    let (id, arg) = shortcut_hit(&a.catalog, 3, &[y], false).unwrap();
    a.run(&id, &arg);
    assert!((width(&a) - 119.5).abs() < 1e-3);
    a.run("redo", "0");
    assert_eq!(a.help, "Nothing to redo");
}

#[test]
fn harmless_when_there_is_nothing_to_move() {
    let mut a = opened("none");
    a.run("COM_RESHAPE", "0");
    let (p, on) = desk(&a, 55., 25.);
    a.drag_start(p, on);
    a.drag_end(p + Pt::new(30., 0.));
    a.drag_start(p, None);
    a.drag_end(p);
    a.move_typed();
    let (p, on) = desk(&a, 100., 0.);
    a.click(p, on);
    a.by = ["abc".into(), "1".into()];
    a.move_typed();
    assert!(a.help.contains("Type a number"));
    a.drag_start(p, on);
    a.drag_end(p);
    assert!(!a.pattern().sheets.is_empty() && !a.history.dirty());
}

#[test]
fn typed_lengths_follow_the_unit() {
    assert_eq!(Unit::Cm.read("1,5"), Some(15.));
    assert_eq!(Unit::Mm10.read("15"), Some(1.5));
    assert_eq!(Unit::InchFraction.read("1"), Some(25.4));
    assert_eq!(Unit::Mm.read("x"), None);
    assert_eq!(Unit::Mm.read("inf"), None);
}

fn graded_app(name: &str) -> (App, [i64; 4]) {
    let d = std::env::temp_dir().join(format!("modaros-grade-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("g.mdl");
    let (m, p, _) = graded();
    std::fs::write(&f, m.b).unwrap();
    let mut a = App::new(Box::new(Quiet), d.join("recovery"));
    a.open(&f);
    (a, p.map(i64::from))
}

#[test]
fn table_shows_changes_copies_and_undoes() {
    let (mut a, _) = graded_app("table");
    a.run("COM_GRAD_CL", "0");
    let (p, on) = desk(&a, 100., 0.);
    a.click(p, on);
    let t = a.table.as_ref().expect("a table");
    assert_eq!(t.cells.iter().map(|c| c[0].as_str()).collect::<Vec<_>>(), ["-10", "0", "10", "20"]);
    a.apply_table();
    assert!(!a.history.dirty(), "nothing typed, nothing changed");
    a.table.as_mut().unwrap().cells[3] = ["25,5".into(), "-1".into()];
    a.apply_table();
    assert_eq!(a.table.as_ref().unwrap().cells[3], ["25.5", "-1"], "{}", a.help);
    a.table.as_mut().unwrap().cells[2][0] = "abc".into();
    a.apply_table();
    assert!(a.help.contains("Size L"));
    // Copy it to another corner.
    a.run("COM_REPORT_REGLE_XY", "0");
    let (p, on) = desk(&a, 100., 0.);
    a.click(p, on);
    let (p, on) = desk(&a, 0., 0.);
    a.click(p, on);
    a.run("COM_GRAD_CL", "0");
    let (p, on) = desk(&a, 0., 0.);
    a.click(p, on);
    assert_eq!(a.table.as_ref().unwrap().cells[3], ["25.5", "-1"]);
    a.run("COM_UNDO", "0");
    let (p, on) = desk(&a, 0., 0.);
    a.click(p, on);
    assert_eq!(a.table.as_ref().unwrap().cells[3], ["0", "0"]);
}

#[test]
fn nest_follows_the_model() {
    let (mut a, _) = graded_app("nest");
    a.run("COM_PLANCHE", "0");
    a.refresh_nest();
    let wide = |a: &App| a.nest.as_ref().unwrap().sheets.iter().map(|s| (s.values().next().unwrap().bounds().width() - 2. * MARGIN).round()).collect::<Vec<_>>();
    assert_eq!(wide(&a), [90., 100., 110., 120.]);
    a.run("COM_RESHAPE", "0");
    let (p, on) = desk(&a, 100., 0.);
    a.drag_start(p, on);
    a.drag_end(p + Pt::new(30., 0.));
    a.refresh_nest();
    assert_eq!(wide(&a), [120., 130., 140., 150.]);
    a.run("COM_PLANCHE", "0");
    a.refresh_nest();
    assert!(a.nest.is_none());
}

#[test]
fn draw_and_delete_with_the_tools() {
    let mut a = opened_with("draw", listed());
    let count = |a: &App| a.pattern().sheets[0].objects.len();
    let n = count(&a);
    a.run("COM_DROITE", "0");
    let (p, on) = desk(&a, 50., 20.);
    a.click(p, on);
    a.click(p + Pt::new(20., 10.), on);
    assert_eq!((count(&a), a.help.as_str(), a.tool), (n + 1, "Line drawn", Tool::Straight(None)));
    a.run("COM_SUPPRIME", "0");
    a.click(p + Pt::new(10., 5.), on);
    assert_eq!((count(&a), a.help.as_str()), (n, "Line deleted"));
    a.run("COM_UNDO", "0");
    assert_eq!(count(&a), n + 1);
    // The first end is forgotten when something else happens in between.
    a.run("COM_DROITE", "0");
    a.click(p, on);
    a.run("COM_UNDO", "0");
    assert_eq!((count(&a), a.tool), (n, Tool::Straight(None)));
    a.click(p, None);
    assert_eq!(a.tool, Tool::Straight(None));
}

#[test]
fn drawing_shortcuts() {
    let a = opened("keys");
    for (page, key, modifiers, want) in [
        (1, Key::Num0, Modifiers::NONE, "COM_DROITE"),
        (2, Key::C, Modifiers::NONE, "COM_ADDCRAN"),
        (3, Key::Delete, Modifiers::NONE, "COM_SUPPRIME"),
        (3, Key::Num7, Modifiers::ALT, "COM_INSERT_PT"),
    ] {
        let e = Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        assert_eq!(shortcut_hit(&a.catalog, page, &[e], false).map(|h| h.0).as_deref(), Some(want));
    }
}

#[test]
fn draw_a_curve_with_clicks() {
    let mut a = opened_with("curve", listed());
    let count = |a: &App| a.pattern().sheets[0].objects.len();
    let n = count(&a);
    let (p, on) = desk(&a, 30., 20.);
    let at = [(0., 0.), (15., 10.), (35., 10.)].map(|(x, y)| p + Pt::new(x, y));
    a.run("COM_SEMICIR", "0");
    a.click(at[0], on);
    a.click(at[0], on);
    assert_eq!((a.curve.len(), a.help.as_str()), (1, "Click at least two points"));
    a.click(at[1], on);
    a.click(at[2], on);
    // The second click of a double-click ends the curve.
    a.click(at[2], on);
    assert_eq!((count(&a), a.help.as_str(), a.curve.len(), a.tool), (n + 1, "Curve drawn", 0, Tool::Curve));
    a.click(at[0], on);
    a.stop_tool();
    assert_eq!((count(&a), a.curve.len(), a.tool), (n + 1, 0, Tool::Select));
    a.run("COM_UNDO", "0");
    assert_eq!(count(&a), n);
}
