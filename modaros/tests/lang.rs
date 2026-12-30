//! Every text on the screen must be in the word list of Bahasa Indonesia. The switch itself is one setting for
//! the whole program, so only one test here touches it.
use modaros::catalog::{Catalog, Entry};
use modaros::lang::*;

#[test]
fn the_list_has_no_faults() {
    assert!(faults().is_empty(), "gaps do not match: {:?}", faults());
}

#[test]
fn every_menu_and_tool_has_a_name_in_bahasa() {
    fn walk(l: &[Entry], out: &mut Vec<String>) {
        for e in l {
            match e {
                Entry::Command(k) => out.push(k.label.clone()),
                Entry::Submenu { label, items } => {
                    out.push(label.clone());
                    walk(items, out);
                }
                Entry::Title(t) => out.push(t.clone()),
                _ => {}
            }
        }
    }
    let c = Catalog::load();
    let mut all = Vec::new();
    for m in c.menus.iter().chain(&c.guided) {
        all.push(m.label.clone());
        walk(&m.items, &mut all);
    }
    for p in c.panels.values().filter(|p| !p.label.is_empty()) {
        all.push(p.label.clone());
        walk(&p.items, &mut all);
    }
    let missing: Vec<_> = all.iter().filter(|t| bahasa(t).is_none()).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

/// Reads the texts out of the program itself: whatever is shown with these calls must be in the list.
#[test]
fn every_message_is_in_the_list() {
    let sources = [include_str!("../src/app.rs"), include_str!("../src/edit.rs"), include_str!("../src/draw.rs"), include_str!("../src/grade.rs"), include_str!("../src/seam.rs"), include_str!("../src/area.rs"), include_str!("../src/cutout.rs"), include_str!("../src/joints.rs"), include_str!("../src/assistant.rs"), include_str!("../src/ui/bars.rs"), include_str!("../src/ui/helper.rs"), include_str!("../src/ui/menus.rs"), include_str!("../../updater/src/lib.rs")];
    let mut missing = Vec::new();
    for s in sources {
        let s = s.split("#[cfg(test)]").next().unwrap();
        for l in s.lines().map(str::trim).filter(|l| !l.starts_with("//")) {
            for call in ["Err(\"", "Err(format!(\"", "help = \"", "help = format!(\"", "ok_or(\"", "ok_or_else(|| format!(\"", "take_up(", "tr(\"", "words(\"", "words(&format!(\"", "tr(&format!(\"", "return Some(\"", "return Err(\""] {
                let Some(i) = l.find(call) else { continue };
                let rest = &l[i + call.len()..];
                let rest = if call == "take_up(" { rest.split_once('"').map_or("", |r| r.1) } else { rest };
                let Some(text) = rest.split('"').next().filter(|t| t.contains(' ')) else { continue };
                // Whatever stands in a gap: a word that is in no list.
                let mut out = String::new();
                let mut left = text;
                while let Some(a) = left.find('{') {
                    out += &left[..a];
                    out += "Qx7";
                    left = left[a..].split_once('}').map_or("", |r| r.1);
                }
                out += left;
                let out = out.replace("\\n", "\n");
                // The question after a crash is put together from two parts; both whole texts are in the list.
                if bahasa(&out).is_none() && !out.starts_with("Qx7\n") {
                    missing.push(out);
                }
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "{} missing:\n{}", missing.len(), missing.join("\n"));
}

#[test]
fn names_and_numbers_stay_and_words_inside_are_translated() {
    assert_eq!(bahasa("Notch deleted").as_deref(), Some("Takik dihapus"));
    // A sheet can be called like a button; its name stays.
    assert_eq!(bahasa("Could not save Copy: the file is read-only.").as_deref(), Some("Tidak bisa menyimpan Copy: berkasnya hanya bisa dibaca."));
    assert_eq!(bahasa("front and Cut have two sides that seem to belong together, but with 1 and 2 notches").as_deref(), Some("front dan Cut punya dua sisi yang tampaknya berpasangan, tapi takiknya 1 dan 2"));
    assert_eq!(bahasa("6 pieces have no seam allowance, but other pieces do: a, b, c, d and 2 more").as_deref(), Some("6 potongan tidak punya kampuh, padahal potongan lain punya: a, b, c, d dan 2 lagi"));
    assert_eq!(bahasa("something new"), None);
}

#[test]
fn the_language_changes_and_changes_back() {
    assert_eq!((now(), tr("Save")), (Lang::English, "Save".to_string()));
    set(Lang::Bahasa);
    assert_eq!((tr("Save"), tr("something new")), ("Simpan".to_string(), "something new".to_string()));
    set(Lang::English);
    assert_eq!(tr("Save"), "Save");
}
