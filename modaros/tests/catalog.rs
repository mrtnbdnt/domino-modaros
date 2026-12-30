use eframe::egui::Key;
use modaros::catalog::*;

fn sc(key: Key, ctrl: bool, alt: bool, shift: bool) -> Shortcut {
    Shortcut { key, ctrl, alt, shift }
}

#[test]
fn menus_match_modaris_order() {
    let c = Catalog::load();
    assert_eq!(
        c.menus.iter().map(|m| m.label.as_str()).collect::<Vec<_>>(),
        ["File", "Edit", "Sheet", "Corner Tools", "Display", "Sizes", "Selection", "Macro", "Layers", "Parameters", "Config.", "Tool", "Online Help"]
    );
    assert_eq!(c.guided.iter().map(|m| m.items.len()).collect::<Vec<_>>(), [14, 12, 13, 8]);
}

#[test]
fn pages_hold_their_panels() {
    let c = Catalog::load();
    assert_eq!(c.page(1).iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["Points", "Lines"]);
    assert_eq!(c.panels["points"].items.len(), 10);
    assert_eq!(c.panels["industrialisation"].items.len(), 15);
    // F3 mixes panels with a single Deletion button.
    let f3: usize = c.page(3).iter().map(|p| p.items.len()).sum();
    assert_eq!(f3, 7 + 10 + 1 + 5);
    for n in 1..=9 {
        assert!(!c.page(n).is_empty(), "page {n}");
    }
}

#[test]
fn every_command_has_a_name() {
    let c = Catalog::load();
    let all = c.commands();
    assert!(all.len() > 450);
    for k in all {
        assert!(!k.label.is_empty() && !k.label.starts_with("TXT_"), "{k:?}");
    }
}

#[test]
fn shortcuts_are_read() {
    assert_eq!(parse_keys("Ctrl+N"), [sc(Key::N, true, false, false)]);
    assert_eq!(parse_keys("P"), [sc(Key::P, false, false, true)]);
    assert_eq!(parse_keys("i"), [sc(Key::I, false, false, false)]);
    assert_eq!(parse_keys("Alt+F9 ,"), [sc(Key::F9, false, true, false), sc(Key::Comma, false, false, false)]);
    assert_eq!(parse_keys("7"), [sc(Key::Num7, false, false, false)]);
    assert_eq!(parse_keys("hidden:Alt+h"), [sc(Key::H, false, true, false)]);
    assert_eq!(parse_keys("PageDown Del"), [sc(Key::PageDown, false, false, false), sc(Key::Delete, false, false, false)]);
    assert!(parse_keys("").is_empty());
}

#[test]
fn a_damaged_table_is_an_error() {
    for bad in ["new | New", "menu A\n  > B\n  x | X", "menu A\n  <", "menu A\n  no name"] {
        assert!(Catalog::read(bad).is_err(), "{bad}");
    }
}

/// Every id stands for one function, every group exists, and every key can be read.
#[test]
fn the_table_has_no_loose_ends() {
    let c = Catalog::load();
    let mut names = std::collections::HashMap::new();
    for k in c.commands() {
        assert_eq!(*names.entry(&k.id).or_insert(&k.label), &k.label);
        // Signs such as `$` come as typed text, not as a key.
        assert!(!k.keys.is_empty() || k.shown.len() <= 1, "{k:?}");
    }
    for e in c.panels.values().flat_map(|p| &p.items) {
        if let Entry::Panel(p) = e {
            assert!(c.panels.contains_key(p), "{p}");
        }
    }
}

#[test]
fn parity_keeps_hand_set_status() {
    let c = Catalog::load();
    let first = parity_table(&c, "");
    assert!(first.contains("| Straight |"));
    let edited: String = first.lines().map(|l| if l.contains("| Straight |") { l.replace("| done |", "| checked against Modaris |") } else { l.into() }).collect::<Vec<_>>().join("\n");
    let again = parity_table(&c, &edited);
    let row = again.lines().find(|l| l.contains("| Straight |")).unwrap();
    assert!(row.contains("checked against Modaris"), "{row}");
}

#[test]
fn deletion_is_first_on_page_f3() {
    let c = Catalog::load();
    let p = c.page(3);
    assert!(p[0].label.is_empty() && matches!(&p[0].items[0], Entry::Command(k) if k.id == "deletion" && k.shown == "<Del>"));
}

#[test]
fn no_submenu_is_without_a_name() {
    fn walk(l: &[Entry]) {
        for e in l {
            if let Entry::Submenu { label, items } = e {
                assert!(!label.is_empty());
                walk(items);
            }
        }
    }
    Catalog::load().menus.iter().for_each(|m| walk(&m.items));
}
