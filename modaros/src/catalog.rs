//! The table of every menu entry and tool, read from `assets/menus.txt`. The interface is drawn from it.

use eframe::egui::Key;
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
    pub label: String,
    pub keys: Vec<Shortcut>,
    /// The shortcut as written next to the tool: `^N`, `~w`, `<Del>`.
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
const PAGES: [&str; 9] = ["page_f1", "page_f2", "page_f3", "page_f4", "page_f5", "page_f6", "page_f7", "page_f8", "page_alt_f1"];

/// Commands that work today. Everything else is greyed out.
const READY: &[&str] = &[
    // File, Edit
    "new", "open_model", "insert_model", "save", "save_as", "quit", "rename", "undo",
    // Sheet
    "new_sheet", "copy", "delete", "sheet_sel", "arrange", "arrange_all", "recentre",
    "next", "previous", "adjust", "selective_visu", "visu_all",
    // Display
    "scale_1", "curve_points", "notches", "title_block", "grid", "scale",
    // Layers, Selection
    "rename_layer", "view_all_layers", "display_layers_colors", "de_select", "select_all_sheets", "selection",
    // Parameters
    "automatic_save", "unit_mm", "unit_1_10_mm", "unit_cm", "unit_1_10_inch", "unit_1_16_inch", "unit_1_32_inch", "unit_inch_fraction",
    // Config., Help
    "language_english", "language_bahasa",
    "show_hide_detached_menus", "icon_text", "hide_help_bar", "hide_status_bar", "help_bar_on_top_of_window", "status_bar_on_top_of_window", "version",
    // F1, F2
    "straight", "semi_circular", "notches_notch",
    // F3
    "reshape", "insert_point", "deletion", "attach", "detach",
    // F4
    "piece_seam",
    // Seam allowance
    "display_seam_cut_lines", "cut_piece", "line_seam",
    "rename_sizes",
    // Grain line, quantities
    "industrialisation_axis", "variant",
    // F6
    "control", "nest", "equate",
    // Buttons under the tool column
    "enlarge", "reduce", "zoom",
];

pub fn is_ready(id: &str) -> bool {
    READY.contains(&id)
}

impl Catalog {
    pub fn load() -> Catalog {
        Catalog::read(include_str!("../assets/menus.txt")).expect("built-in menus")
    }

    /// Reads the table. Its format is described at its top.
    pub fn read(text: &str) -> Result<Catalog, String> {
        let mut c = Catalog { menus: Vec::new(), guided: Vec::new(), panels: BTreeMap::new() };
        let lines: Box<dyn Iterator<Item = &str>> = Box::new(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("# ") && *l != "#"));
        let mut lines = lines.peekable();
        while let Some(l) = lines.next() {
            let (kind, rest) = l.split_once(' ').ok_or_else(|| format!("not a heading: {l}"))?;
            let items = entries(&mut lines, false)?;
            match kind {
                "menu" => c.menus.push(Menu { label: rest.into(), items }),
                "guided" => c.guided.push(Menu { label: rest.into(), items }),
                "panel" => {
                    let (name, label) = rest.split_once(' ').unwrap_or((rest, ""));
                    c.panels.insert(name.into(), Panel { name: name.into(), label: label.into(), items });
                }
                _ => return Err(format!("not a heading: {l}")),
            }
        }
        Ok(c)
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
            return self.panels.get("start").cloned().into_iter().collect();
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

type Lines<'a> = std::iter::Peekable<Box<dyn Iterator<Item = &'a str> + 'a>>;

fn is_heading(l: &str) -> bool {
    ["menu ", "guided ", "panel "].iter().any(|h| l.starts_with(h)) && !l.contains(" | ")
}

/// Reads up to the next heading, or up to `<` inside a submenu.
fn entries(lines: &mut Lines, inside: bool) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    while let Some(l) = lines.next_if(|l| !is_heading(l)) {
        out.push(if l == "<" {
            return if inside { Ok(out) } else { Err("a submenu ends that did not start".into()) };
        } else if l == "---" {
            Entry::Separator
        } else if let Some(t) = l.strip_prefix("= ") {
            Entry::Title(t.into())
        } else if let Some(p) = l.strip_prefix('@') {
            Entry::Panel(p.into())
        } else if let Some(t) = l.strip_prefix("> ") {
            Entry::Submenu { label: t.into(), items: entries(lines, true)? }
        } else {
            let mut f = l.splitn(3, " | ");
            let (Some(id), Some(label)) = (f.next(), f.next()) else { return Err(format!("not an entry: {l}")) };
            let keys = f.next().unwrap_or("");
            Entry::Command(Command { id: id.into(), label: label.into(), keys: parse_keys(keys), shown: shown(keys) })
        });
    }
    if inside { Err("a submenu does not end".into()) } else { Ok(out) }
}

/// Reads keys such as `Ctrl+N`, `Alt+c`, `P` (with Shift) or `+`, with spaces between them.
pub fn parse_keys(raw: &str) -> Vec<Shortcut> {
    let mut out = Vec::new();
    for s in raw.split(' ').filter_map(one_key) {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// How the first key is written on a button.
fn shown(raw: &str) -> String {
    let k = raw.split(' ').next().unwrap_or("");
    if k.starts_with("hidden:") {
        return String::new();
    }
    match (k, k.strip_prefix("Ctrl+"), k.strip_prefix("Alt+")) {
        ("Del", ..) => "<Del>".into(),
        ("PageDown", ..) => "Next".into(),
        ("PageUp", ..) => "Prior".into(),
        (_, Some(c), _) if c.len() == 1 && c.chars().all(|c| c.is_ascii_alphabetic()) => format!("^{c}"),
        (_, Some(c), _) => format!("^-{c}"),
        (_, _, Some(c)) => format!("~{c}"),
        _ => k.into(),
    }
}

fn one_key(k: &str) -> Option<Shortcut> {
    let k = k.strip_prefix("hidden:").unwrap_or(k);
    let (ctrl, alt) = (k.starts_with("Ctrl+"), k.starts_with("Alt+"));
    let k = if ctrl { &k[5..] } else if alt { &k[4..] } else { k };
    // A capital letter needs Shift; with Ctrl and Alt either case will do.
    let shift = !ctrl && !alt && k.len() == 1 && k.starts_with(|c: char| c.is_ascii_uppercase());
    let name = if k.len() == 1 { k.to_uppercase() } else { k.into() };
    let key = if k == "Del" { Key::Delete } else { Key::from_name(&name)? };
    Some(Shortcut { key, ctrl, alt, shift })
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
                        let head = [place.to_string(), (i + 1).to_string(), k.label.replace('|', "/"), k.id.clone()];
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
