//! The table of every menu entry and tool, in Modaris's order. The interface is drawn from it.

use eframe::egui::Key;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Separator,
    Command(Command),
    Submenu { label: String, items: Vec<Entry> },
    /// A line of text inside a menu.
    Title(String),
    /// A reference to a named panel of tools.
    Panel(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub id: String,
    pub arg: String,
    pub label: String,
    pub keys: Vec<Shortcut>,
    /// The shortcut as Modaris writes it next to the tool: `^N`, `~w`, `<Del>`.
    pub shown: String,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub label: String,
    pub items: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub struct Panel {
    /// Name in the table, such as `points`.
    pub name: String,
    pub label: String,
    pub items: Vec<Entry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shortcut {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

pub struct Catalog {
    pub menus: Vec<Menu>,
    pub guided: Vec<Menu>,
    pub panels: BTreeMap<String, Panel>,
}

/// Panels behind each page button: F1 to F8, then ~F1.
const PAGES: [&str; 9] = ["construct", "tools", "modif_titre", "piece", "piece_d_titre", "gradat_titre", "sysevol_titre", "ctrl", "body_mi"];

/// Names for the unit entries, which the source table leaves empty.
const UNITS: [(&str, &str); 21] = [
    ("COM_inch_fract_", "inch fraction"),
    ("COM_mm", "mm"),
    ("COM_mm_10", "1/10 mm"),
    ("COM_cm", "cm"),
    ("COM_inch_16", "1/16 inch"),
    ("COM_inch_32", "1/32 inch"),
    ("COM_inch_10", "1/10 inch"),
    ("COM_degre_decimal", "decimal degree"),
    ("COM_grade", "grade"),
    ("COM_degre", "degree"),
    ("COM_inch2_fract_", "inch² fraction"),
    ("COM_mm2", "mm²"),
    ("COM_mm2_10", "1/10 mm²"),
    ("COM_cm2", "cm²"),
    ("COM_dm2", "dm²"),
    ("COM_inch2_16", "1/16 inch²"),
    ("COM_inch2_32", "1/32 inch²"),
    ("COM_inch2_10", "1/10 inch²"),
    ("COM_echelle_fract", "fraction"),
    ("COM_echelle_reelle", "real"),
    ("COM_echelle_pourcent", "percent"),
];

/// Commands that work today. Everything else is greyed out.
const READY: &[&str] = &[
    // File, Edit
    "COM_NOUVEAU_MODELE", "COM_OPEN", "COM_INSERT_MODELE", "COM_DIRECTSAVE", "COM_SAVE", "COM_QUIT", "COM_RENAME", "COM_UNDO",
    // Sheet
    "COM_CREEFEUILLE", "COM_COPIE_FEUIL", "COM_SUPPRESSION_FEUILLE", "COM_SEL_MULTI", "COM_RANGER", "COM_TOUTRANGER", "COM_RECENTRE",
    "COM_SUIVANTE", "COM_PRECEDENTE", "COM_AJUSTERFEUILLE", "COM_VISU_VAR_PPLAN", "COM_VISU_NORMALE",
    // Display
    "COM_ECHELLE1", "COM_AFF_PT_NON_GRADES", "COM_AFF_CRAN", "COM_AFF_CARTOUCHE", "COM_GRILLE", "COM_ECHELLE",
    // Layers, Selection
    "COM_RENOMME_PLAN", "COM_AFF_TOUS_PLANS", "COM_AFF_COULEUR_PLANS", "COM_DESSELECTIONNER", "COM_SELALLFEUILLES", "COM_SELECTION",
    // Parameters
    "COM_AUTOSAVE", "COM_mm", "COM_mm_10", "COM_cm", "COM_inch_10", "COM_inch_16", "COM_inch_32", "COM_inch_fract_",
    // Config., Help
    "COM_VISU_MENUS_DETACHES", "COM_FLIPICO", "COM_Help_desactive", "COM_State_desactive", "COM_Help_on_top", "COM_State_on_top", "COM_INFO_COPYRIGHT",
    // F1, F2
    "COM_DROITE", "COM_SEMICIR", "COM_ADDCRAN",
    // F3
    "COM_RESHAPE", "COM_INSERT_PT", "COM_SUPPRIME",
    // F6
    "COM_GRAD_CL", "COM_PLANCHE", "COM_REPORT_REGLE_XY",
    // Buttons under the tool column
    "COM_ZOOMENLARGER", "COM_ZOOMREDUCER", "COM_MAGNIFY",
];

pub fn is_ready(id: &str) -> bool {
    READY.contains(&id)
}

impl Catalog {
    pub fn load() -> Catalog {
        let v: Value = serde_json::from_str(include_str!("../assets/catalog.json")).expect("built-in catalogue");
        let label = |v: &Value| v["label"].as_str().unwrap_or("").to_string();
        let menus = |v: &Value| v.as_array().into_iter().flatten().map(|m| Menu { label: label(m), items: entries(&m["items"]) }).collect();
        Catalog {
            menus: menus(&v["menus"]),
            guided: menus(&v["guided"]),
            panels: v["panels"].as_object().into_iter().flatten().map(|(k, p)| (k.clone(), Panel { name: k.clone(), label: label(p), items: entries(&p["items"]) })).collect(),
        }
    }

    /// Every command, menus first, then guided functions, then tools.
    pub fn commands(&self) -> Vec<&Command> {
        fn walk<'a>(l: &'a [Entry], out: &mut Vec<&'a Command>) {
            for e in l {
                match e {
                    Entry::Command(c) => out.push(c),
                    Entry::Submenu { items, .. } => walk(items, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for m in self.menus.iter().chain(&self.guided) {
            walk(&m.items, &mut out);
        }
        for p in self.panels.values() {
            walk(&p.items, &mut out);
        }
        out
    }

    /// The groups of tools on page `n` (1 to 8 = F1 to F8, 9 = ~F1). A tool that stands on its own
    /// between groups comes back as a group without a name.
    pub fn page(&self, n: u8) -> Vec<Panel> {
        if n == 0 {
            return self.panels.get("main_deck").cloned().into_iter().collect();
        }
        let Some(p) = PAGES.get((n as usize).wrapping_sub(1)).and_then(|k| self.panels.get(*k)) else { return Vec::new() };
        // Tools on their own come first, whatever their place in the table.
        let (lone, groups): (Vec<&Entry>, Vec<&Entry>) = p.items.iter().partition(|e| matches!(e, Entry::Command(_)));
        lone.into_iter()
            .chain(groups)
            .filter_map(|e| match e {
                Entry::Panel(k) => self.panels.get(k).cloned(),
                Entry::Command(_) => Some(Panel { name: String::new(), label: String::new(), items: vec![e.clone()] }),
                _ => None,
            })
            .collect()
    }
}

fn entries(v: &Value) -> Vec<Entry> {
    v.as_array().into_iter().flatten().filter_map(entry).collect()
}

fn entry(v: &Value) -> Option<Entry> {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if v["sep"].as_bool() == Some(true) {
        return Some(Entry::Separator);
    }
    if v["panel"].is_string() {
        return Some(Entry::Panel(s("panel")));
    }
    if s("ref").starts_with("MenuTitre") {
        return Some(Entry::Title(if s("label").is_empty() { "Conversion".into() } else { s("label") }));
    }
    if v["items"].is_array() {
        return Some(Entry::Submenu { label: s("label"), items: entries(&v["items"]) });
    }
    if !v["id"].is_string() {
        return None; // two unnamed spare entries in Layers > Organize
    }
    let id = s("id");
    let mut label = s("label");
    if label.is_empty() {
        label = UNITS.iter().find(|u| u.0 == id).map(|u| u.1.to_string()).unwrap_or_default();
    }
    Some(Entry::Command(Command { arg: s("arg"), label, keys: parse_keys(&s("key")), shown: shown(&s("key")), id }))
}

/// Reads `^N`, `Alt-c`, `P` or a list such as `:^Z:25:`. Two-digit numbers and `SHIFT_nn` are keys of
/// the digitizer's keypad and are left out.
pub fn parse_keys(raw: &str) -> Vec<Shortcut> {
    let mut out: Vec<Shortcut> = Vec::new();
    let parts: Vec<&str> = if raw.len() > 2 && raw.starts_with(':') { raw.split(':').collect() } else { vec![raw] };
    for p in parts {
        if let Some(s) = one_key(p) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

fn shown(raw: &str) -> String {
    let list = raw.len() > 2 && raw.starts_with(':');
    let k = if list { raw.split(':').find(|p| !p.is_empty()).unwrap_or(":") } else { raw };
    // Modaris does not show the one key written with a small "alt-".
    if k.starts_with("SHIFT_") || k.starts_with("alt-") || (k.len() > 1 && k.chars().all(|c| c.is_ascii_digit())) {
        return String::new();
    }
    match k {
        "del" => "<Del>".into(),
        _ if k.len() == 2 && k.starts_with('^') => k.to_uppercase(),
        _ => k.replace("Alt-", "~").replace("Ctrl-", "^-"),
    }
}

fn one_key(p: &str) -> Option<Shortcut> {
    let (mut ctrl, mut alt) = (false, false);
    let mut k = p;
    if k.len() > 1 {
        if let Some(r) = k.strip_prefix('^').or_else(|| k.strip_prefix("Ctrl-")) {
            (ctrl, k) = (true, r);
        } else if let Some(r) = k.strip_prefix("Alt-").or_else(|| k.strip_prefix("alt-")) {
            (alt, k) = (true, r);
        }
    }
    let k = k.strip_prefix("KP_").unwrap_or(k);
    let mut chars = k.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        // Ctrl and Alt combinations are written with either case and never need Shift.
        let shift = c.is_ascii_uppercase() && !ctrl && !alt;
        return Some(Shortcut { key: Key::from_name(&c.to_uppercase().to_string())?, ctrl, alt, shift });
    }
    if k.chars().all(|c| c.is_ascii_digit()) || k.starts_with("SHIFT_") {
        return None;
    }
    let key = match k {
        "Next" => Key::PageDown,
        "Prior" => Key::PageUp,
        "del" => Key::Delete,
        "space" => Key::Space,
        _ => Key::from_name(k)?,
    };
    Some(Shortcut { key, ctrl, alt, shift: false })
}

/// The status table in `docs/parity.md`. Status values already in `old` are kept.
pub fn parity_table(c: &Catalog, old: &str) -> String {
    let mut known: BTreeMap<String, String> = BTreeMap::new();
    for l in old.lines().filter(|l| l.starts_with("| ")) {
        let f: Vec<&str> = l.trim_matches('|').split(" | ").map(str::trim).collect();
        if f.len() == 7 {
            known.insert(f[..4].join("|"), f[6].to_string());
        }
    }
    let mut out = String::from("| Where | No. | Function | Command | Shortcut | Phase | Status |\n|---|---|---|---|---|---|---|\n");
    let mut group = |place: &str, items: &[Entry], phase: u8| {
        fn rows(place: &str, items: &[Entry], phase: u8, known: &BTreeMap<String, String>, out: &mut String) {
            for (i, e) in items.iter().enumerate() {
                match e {
                    Entry::Command(k) => {
                        let head = [place.to_string(), (i + 1).to_string(), k.label.replace('|', "/"), format!("{} {}", k.id, k.arg)];
                        let status = known.get(&head.join("|")).cloned().filter(|s| s != "not started").unwrap_or_else(|| if is_ready(&k.id) { "done" } else { "not started" }.into());
                        out.push_str(&format!("| {} | {} | {phase} | {status} |\n", head.join(" | "), if k.shown.is_empty() { "-".into() } else { k.shown.replace('|', "/") }));
                    }
                    Entry::Submenu { label, items } => rows(&format!("{place} > {label}"), items, phase, known, out),
                    _ => {}
                }
            }
        }
        rows(place, items, phase, &known, &mut out);
    };
    for m in &c.menus {
        let phase = match m.label.as_str() {
            "Corner Tools" => 3,
            "Sizes" => 4,
            "Macro" => 7,
            "Tool" => 8,
            _ => 1,
        };
        group(&m.label, &m.items, phase);
    }
    for m in &c.guided {
        group(&format!("Guided: {}", m.label), &m.items, 7);
    }
    for n in 1..=9u8 {
        let phase = [2, 2, 2, 3, 3, 4, 4, 5, 8][n as usize - 1];
        for p in c.page(n) {
            let page = if n == 9 { "~F1".to_string() } else { format!("F{n}") };
            group(&if p.label.is_empty() { page } else { format!("{page} {}", p.label) }, &p.items, phase);
        }
    }
    out
}
