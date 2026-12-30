use eframe::egui::{pos2, vec2, Rect};
use modaros::layout::*;

fn r(a: f32, b: f32, c: f32, d: f32) -> Rect {
    Rect::from_min_max(pos2(a, b), pos2(c, d))
}

#[test]
fn matches_modaris_capture() {
    let z = zones(Rect::from_min_max(pos2(8., 31.), pos2(1928., 1058.)), Bars::default());
    let want = [
        ("logo", z.logo, r(12., 33., 57., 77.)),
        ("menu", z.menu, r(60., 33., 1924., 57.)),
        ("guided", z.guided, r(60., 60., 1924., 80.)),
        ("mode", z.mode, r(12., 84., 130., 102.)),
        ("field 1", z.fields[0], r(132., 84., 451., 101.)),
        ("field 5", z.fields[4], r(1425., 84., 1744., 101.)),
        ("info", z.info, r(12., 104., 1745., 122.)),
        ("desk", z.desk, r(14., 125., 1724., 967.)),
        ("scroll v", z.scroll_v, r(1730., 125., 1745., 973.)),
        ("scroll h", z.scroll_h, r(12., 975., 1727., 990.)),
        ("all sheets", z.all_sheets, r(1730., 975., 1745., 990.)),
        ("active", z.active, r(12., 993., 91., 1031.)),
        ("state 1", z.state[0], r(94., 993., 1745., 1011.)),
        ("state 2", z.state[1], r(94., 1013., 1745., 1031.)),
        ("help", z.help, r(12., 1035., 1745., 1054.)),
        ("tool", z.tool, r(1750., 84., 1923., 102.)),
        ("sheet mode", z.sheet_mode, r(1750., 104., 1923., 122.)),
        ("column", z.column, r(1750., 126., 1923., 967.)),
        ("pages", z.pages, r(1750., 973., 1923., 1024.)),
        ("zoom", z.zoom, r(1750., 1028., 1923., 1054.)),
    ];
    for (n, got, w) in want {
        let d = [got.min.x - w.min.x, got.min.y - w.min.y, got.max.x - w.max.x, got.max.y - w.max.y];
        assert!(d.iter().all(|d| d.abs() <= 4.), "{n}: {got:?} should be {w:?}");
    }
}

#[test]
fn small_screens_keep_every_zone() {
    for (w, h) in [(1366., 768.), (1093., 614.), (1024., 600.)] {
        let win = Rect::from_min_size(pos2(0., 0.), vec2(w, h));
        for bars in [Bars::default(), Bars { help: false, ..Default::default() }, Bars { state: false, ..Default::default() }, Bars { help_on_top: true, state_on_top: true, ..Default::default() }] {
            let z = zones(win, bars);
            let mut all = vec![z.logo, z.menu, z.guided, z.mode, z.info, z.desk, z.scroll_v, z.scroll_h, z.all_sheets, z.tool, z.sheet_mode, z.column, z.pages, z.zoom];
            all.extend(z.fields);
            if bars.help { all.push(z.help); }
            if bars.state { all.extend(z.state); all.push(z.active); }
            for (i, a) in all.iter().enumerate() {
                assert!(win.contains_rect(*a) && a.width() > 0. && a.height() > 0., "{w}x{h} zone {i} {a:?}");
                for (j, b) in all.iter().enumerate().skip(i + 1) {
                    let c = a.intersect(*b);
                    assert!(c.width() <= 0. || c.height() <= 0., "{w}x{h} zones {i} and {j} overlap: {a:?} {b:?}");
                }
            }
            assert!(z.desk.width() >= 300. && z.desk.height() >= 200.);
        }
    }
}

#[test]
fn tool_rows_hold_every_tool_once() {
    let c = modaros::catalog::Catalog::load();
    for (name, p) in &c.panels {
        let n = p.items.iter().filter(|e| matches!(e, modaros::catalog::Entry::Command(_))).count();
        if let Some(rows) = tool_rows(name) {
            assert_eq!(rows.iter().map(|&r| r as usize).sum::<usize>(), n, "{name}");
        }
    }
}

#[test]
fn rows_are_as_high_as_in_modaris() {
    // Column height 841; measured on pages F1, F8, F7, F5 and F4.
    assert_eq!(row_height(841., 2, 22), (36., 0.));
    assert_eq!(row_height(841., 4, 22), (34., 0.));
    assert_eq!(row_height(841., 2, 18), (44., 0.));
    assert_eq!(row_height(841., 3, 14), (49., 6.));
    assert_eq!(row_height(841., 2, 28), (30., 0.));
}
