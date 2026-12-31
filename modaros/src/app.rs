//! What the program knows and does. The window parts in `ui` only show it and call `run`.

use crate::assistant::{self, Assistant};
use crate::lang::{self, tr, Lang};
use crate::catalog::{is_ready, Catalog, Command, Entry, Shortcut};
use crate::draw::Spot;
use crate::edit::Picked;
use crate::geom::{BBox, Pt};
use crate::grade::{self, Axis, Move};
use crate::layout::Bars;
use crate::quantity::Quantity;
use crate::model::{History, Id, Pattern, Sheet, MARGIN};
use crate::{blank, file, import, mdl_file};
use eframe::egui::{pos2, vec2, Event, Key, Modifiers, Pos2, Rect};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Seconds between recovery copies.
const AUTOSAVE: f64 = 120.0;
/// Screen points per millimetre at true size, on a screen set to 96 points per inch.
const TRUE_SIZE: f64 = 96.0 / 25.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Save,
    Discard,
    Cancel,
}

/// Questions for the person at the screen. Tests answer them without opening a window.
pub trait Ask {
    fn save_changes(&mut self, name: &str) -> Answer;
    fn yes_no(&mut self, text: &str) -> bool;
    /// About work left by a crash: Save opens it, Discard deletes it, Cancel leaves it for later.
    fn recover(&mut self, text: &str) -> Answer;
    fn open_path(&mut self) -> Option<PathBuf>;
    /// Where to save. `.MDL` is a choice when `mdl` is set.
    fn save_path(&mut self, name: &str, mdl: bool) -> Option<PathBuf>;
    fn tell(&mut self, text: &str);
}

/// Windows' own boxes.
pub struct Boxes;

impl Ask for Boxes {
    fn save_changes(&mut self, name: &str) -> Answer {
        let r = rfd::MessageDialog::new()
            .set_title("Modaros")
            .set_level(rfd::MessageLevel::Warning)
            .set_description(tr(&format!("Save the changes to {}?", tr(name))))
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show();
        match r {
            rfd::MessageDialogResult::Yes => Answer::Save,
            rfd::MessageDialogResult::No => Answer::Discard,
            _ => Answer::Cancel,
        }
    }
    fn yes_no(&mut self, text: &str) -> bool {
        rfd::MessageDialog::new().set_title("Modaros").set_description(tr(text)).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes
    }
    fn recover(&mut self, text: &str) -> Answer {
        let text = tr(&format!("{text}\n\nYes: open it.\nNo: delete it.\nCancel: decide later."));
        match rfd::MessageDialog::new().set_title("Modaros").set_level(rfd::MessageLevel::Warning).set_description(text).set_buttons(rfd::MessageButtons::YesNoCancel).show() {
            rfd::MessageDialogResult::Yes => Answer::Save,
            rfd::MessageDialogResult::No => Answer::Discard,
            _ => Answer::Cancel,
        }
    }
    fn open_path(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(tr("Pattern files"), &["mdro", "mdl", "dxf"])
            .add_filter(tr("Modaros pattern"), &["mdro"])
            .add_filter(tr("Modaris model"), &["mdl"])
            .add_filter("DXF", &["dxf"])
            .add_filter(tr("All files"), &["*"])
            .pick_file()
    }
    fn save_path(&mut self, name: &str, mdl: bool) -> Option<PathBuf> {
        let d = rfd::FileDialog::new().add_filter(tr("Modaros pattern"), &["mdro"]);
        let d = if mdl { d.add_filter(tr("Modaris model, as a new file"), &["mdl"]) } else { d };
        d.set_file_name(format!("{name}.mdro")).save_file()
    }
    fn tell(&mut self, text: &str) {
        rfd::MessageDialog::new().set_title("Modaros").set_level(rfd::MessageLevel::Warning).set_description(tr(text)).show();
    }
}

/// The part of the desk being looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Pt,
    /// Screen points per millimetre.
    pub scale: f64,
}

impl View {
    pub fn to_screen(&self, r: Rect, p: Pt) -> Pos2 {
        r.center() + vec2(((p.x - self.center.x) * self.scale) as f32, ((self.center.y - p.y) * self.scale) as f32)
    }

    pub fn to_model(&self, r: Rect, p: Pos2) -> Pt {
        let d = p - r.center();
        Pt::new(self.center.x + d.x as f64 / self.scale, self.center.y - d.y as f64 / self.scale)
    }

    /// Enlarges by `k`, keeping what is under `at` in place.
    pub fn zoom_at(&mut self, r: Rect, at: Pos2, k: f64) {
        let before = self.to_model(r, at);
        self.scale = (self.scale * k).clamp(1e-4, 1e3);
        self.center = self.center + (before - self.to_model(r, at));
    }

    /// Shows the whole box with a little space around it.
    pub fn fit(&mut self, b: BBox, r: Rect) {
        self.center = Pt::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0);
        let k = (r.width() as f64 / b.width().max(1.0)).min(r.height() as f64 / b.height().max(1.0));
        self.scale = (k * 0.95).clamp(1e-4, 1e3);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Mm,
    Mm10,
    Cm,
    Inch(u32),
    InchFraction,
}

impl Unit {
    /// A typed length in mm. A comma or a point may stand before the decimals.
    pub fn read(self, text: &str) -> Option<f64> {
        let v: f64 = match text.trim() {
            "" => 0.0,
            t => t.replace(',', ".").parse().ok()?,
        };
        let mm = match self {
            Unit::Mm => v,
            Unit::Mm10 => v / 10.0,
            Unit::Cm => v * 10.0,
            Unit::Inch(n) => v * 25.4 / n as f64,
            Unit::InchFraction => v * 25.4,
        };
        mm.is_finite().then_some(mm)
    }

    /// What typed lengths are in.
    pub fn name(self) -> String {
        match self {
            Unit::Mm => "mm".into(),
            Unit::Mm10 => "1/10 mm".into(),
            Unit::Cm => "cm".into(),
            Unit::Inch(n) => format!("1/{n} in"),
            Unit::InchFraction => "in".into(),
        }
    }

    /// A length in mm, written in this unit.
    pub fn show(self, mm: f64) -> String {
        let inch = mm / 25.4;
        match self {
            Unit::Mm => format!("{mm:.1} mm"),
            Unit::Mm10 => format!("{:.0} 1/10 mm", mm * 10.0),
            Unit::Cm => format!("{:.2} cm", mm / 10.0),
            Unit::Inch(n) => format!("{:.1} 1/{n} in", inch * n as f64),
            Unit::InchFraction => {
                let n = (inch.abs() * 32.0).round() as u64;
                let (whole, mut a, mut b) = (n / 32, n % 32, 32);
                while a > 0 && a % 2 == 0 {
                    (a, b) = (a / 2, b / 2);
                }
                let sign = if inch < 0.0 && n > 0 { "-" } else { "" };
                match (whole, a) {
                    (w, 0) => format!("{sign}{w} in"),
                    (0, _) => format!("{sign}{a}/{b} in"),
                    _ => format!("{sign}{whole} {a}/{b} in"),
                }
            }
        }
    }
}

/// What a click on the desk does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Select,
    SheetSel,
    ZoomBox,
    /// Moving sheets; the point is where they were picked up, on the desk.
    Arrange(Option<Pt>),
    /// Moving points.
    Reshape,
    /// The grading table of a point.
    Grade,
    /// Copying the grading of one point to others; holds the first.
    Equate(Option<Picked>),
    /// Adding points to lines.
    Insert,
    /// Deleting points, notches and lines.
    Delete,
    /// Adding notches to lines.
    Notch,
    /// Drawing straight lines; holds the first end.
    Straight(Option<Spot>),
    /// Drawing curves; the points so far are in `App::curve`.
    Curve,
    /// Setting the seam allowance of a line.
    Seam,
    /// Choosing two sides for the assistant to compare.
    Compare,
    /// Making two points one; holds the first.
    Attach(Option<Picked>),
    /// Taking a shared point apart.
    Detach,
    /// Cutting a piece out of a drawing; the places clicked so far are in `App::cutting`.
    CutOut,
    /// Drawing the grain line of a piece; holds the first end.
    Grain(Option<Spot>),
}

impl Tool {
    /// The command that takes up this tool.
    pub fn id(self) -> &'static str {
        match self {
            Tool::Select => "selection",
            Tool::SheetSel => "sheet_sel",
            Tool::ZoomBox => "zoom",
            Tool::Arrange(_) => "arrange",
            Tool::Reshape => "reshape",
            Tool::Grade => "control",
            Tool::Equate(_) => "equate",
            Tool::Insert => "insert_point",
            Tool::Delete => "deletion",
            Tool::Notch => "notches_notch",
            Tool::Straight(_) => "straight",
            Tool::Curve => "semi_circular",
            Tool::Seam => "line_seam",
            Tool::Compare => "assistant",
            Tool::Attach(_) => "attach",
            Tool::Detach => "detach",
            Tool::CutOut => "piece_seam",
            Tool::Grain(_) => "industrialisation_axis",
        }
    }

    /// Whether the points of the lines are shown to be clicked.
    pub fn uses_points(self) -> bool {
        matches!(self, Tool::Reshape | Tool::Grade | Tool::Equate(_) | Tool::Insert | Tool::Delete | Tool::Notch | Tool::Straight(_) | Tool::Curve | Tool::Attach(_) | Tool::Detach | Tool::Grain(_))
    }
}

/// What is shown on the sheets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Show {
    pub curve_points: bool,
    pub notches: bool,
    pub titles: bool,
    pub grid: bool,
    pub ruler: bool,
    pub layer_colors: bool,
    /// The cut line around the pieces.
    pub seams: bool,
}

/// The grading table on view.
pub struct Table {
    pub axis: Axis,
    pub point: Picked,
    /// Typed x and y for each size of the axis.
    pub cells: Vec<[String; 2]>,
    /// The point had no rule and follows its neighbours.
    pub follows: bool,
}

/// The line whose seam allowance is being set, and the typed widths at its start and end.
pub struct Seam {
    pub sheet: Id,
    pub at: Pt,
    pub wide: [String; 2],
}

/// The quantities of the pieces, as they are being typed.
pub struct Quantities {
    pub rows: Vec<Row>,
    /// Why they were not accepted.
    pub wrong: String,
}

pub struct Row {
    pub of: Quantity,
    /// Single copies, pairs and cloth.
    pub cells: [String; 3],
}

/// A piece that is being cut out of a drawing.
pub struct Cutting {
    pub sheet: Id,
    pub places: Vec<Pt>,
    /// The outline so far.
    pub outline: Vec<Pt>,
    pub name: String,
}

type KnownSizes = (std::sync::Arc<Vec<u8>>, i64, Vec<Axis>);

/// All sizes of the model, worked out for the Nest.
pub struct Nest {
    of: std::sync::Arc<Vec<u8>>,
    pub axis: Axis,
    /// Sheets by their record, for each size of the axis.
    pub sheets: Vec<BTreeMap<i64, Sheet>>,
}

/// A name being typed in.
pub struct Rename {
    pub what: Renamed,
    pub text: String,
}

/// The sizes being typed in, for a new model or for the one that is open.
pub struct Sizing {
    /// Name of the new model; `None` for the one that is open.
    pub name: Option<String>,
    pub sizes: String,
    pub base: String,
    /// Why it was not accepted.
    pub wrong: String,
}

impl Sizing {
    fn new_model() -> Sizing {
        let (_, sizes, base) = blank::RANGES[0];
        Sizing { name: Some("New model".into()), sizes: sizes.into(), base: base.into(), wrong: String::new() }
    }

    /// The sizes, and which is the base.
    fn read(&self) -> Result<(Vec<String>, usize), String> {
        let l = blank::read_sizes(&self.sizes)?;
        let base = l.iter().position(|s| s.eq_ignore_ascii_case(self.base.trim())).ok_or("The base size must be one of the sizes")?;
        Ok((l, base))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Renamed {
    Sheet(Id),
    Layer(Id),
}

pub struct App {
    pub catalog: Catalog,
    pub history: History,
    pub path: Option<PathBuf>,
    pub selected: Vec<Id>,
    /// Set by Selective Visu.: only these sheets are shown.
    pub only: Option<Vec<Id>>,
    pub page: u8,
    pub tool: Tool,
    pub view: View,
    /// Where the desk was last drawn.
    pub desk: Rect,
    pub show: Show,
    pub bars: Bars,
    pub unit: Unit,
    pub names_not_icons: bool,
    pub autosave: bool,
    /// Menus torn off into small windows, by number.
    pub torn: Vec<usize>,
    pub torn_shown: bool,
    pub help: String,
    pub notes: Vec<String>,
    pub about: bool,
    pub rename: Option<Rename>,
    pub sizing: Option<Sizing>,
    /// The point picked with Reshape.
    pub picked: Option<Picked>,
    /// Where on the desk a drag of the picked point began.
    pub drag: Option<Pt>,
    pub table: Option<Table>,
    /// Nest: every size is drawn.
    pub nest_on: bool,
    /// Only this size, by name.
    pub nest_one: Option<String>,
    /// The last answer of `sizes`, with the model and sheet it was for.
    known_sizes: std::cell::RefCell<Option<KnownSizes>>,
    /// Which axis of sizes is on view.
    pub axis: usize,
    pub nest: Option<Nest>,
    /// The typed X and Y distances.
    pub by: [String; 2],
    pub quitting: bool,
    /// The points of the curve that is being drawn.
    pub curve: Vec<Spot>,
    /// Whether `.MDL` is offered when saving.
    pub mdl_offered: bool,
    pub updates: updater::Updater,
    pub assistant: Assistant,
    pub seam: Option<Seam>,
    pub cutting: Option<Cutting>,
    pub quantities: Option<Quantities>,
    ask: Box<dyn Ask>,
    recovery: PathBuf,
    running: Option<std::fs::File>,
    last_copy: f64,
}

type Act = fn(&mut App);

/// The work behind each command. `None` for commands that are not ready.
fn action(id: &str) -> Option<Act> {
    Some(match id {
        "new" => |a| {
            if a.may_leave() {
                a.sizing = Some(Sizing::new_model());
            }
        },
        "rename_sizes" => |a| match blank::sizes_of(a.pattern()) {
            Ok((sizes, base)) => a.sizing = Some(Sizing { name: None, sizes: sizes.join(", "), base: sizes[base].clone(), wrong: String::new() }),
            Err(e) => a.help = e,
        },
        "open_model" => |a| {
            if a.may_leave() {
                if let Some(p) = a.ask.open_path() {
                    a.open(&p);
                }
            }
        },
        "insert_model" => |a| {
            let Some(p) = a.ask.open_path() else { return };
            match read(&p) {
                Ok(p) => {
                    a.notes = notes(&p);
                    a.change("Insert Model", |m| m.insert(p));
                    a.fit_all();
                }
                Err(e) => a.ask.tell(&e),
            }
        },
        "save" => |a| {
            a.save(false);
        },
        "save_as" => |a| {
            a.save(true);
        },
        "quit" => |a| a.quitting = a.may_leave(),
        "rename" => |a| {
            if let Some(s) = a.current_sheet() {
                a.rename = Some(Rename { what: Renamed::Sheet(s.id), text: s.name.clone() });
            }
        },
        "undo" => |a| {
            let before = a.ids();
            a.help = match a.history.undo() {
                Some(l) => format!("Undone: {l}"),
                None => "Nothing to undo".into(),
            };
            a.show_new(&before);
        },
        "new_sheet" => |a| {
            let before = a.ids();
            if let Err(e) = a.history.try_edit("New Sheet", |p| p.new_sheet()) {
                a.help = e;
            }
            a.show_new(&before);
            a.fit_all();
        },
        "reshape" => |a| {
            a.table = None;
            a.tool = Tool::Reshape;
            a.help = "Drag a point to its new place, or click it and type the distance".into();
        },
        "insert_point" => |a| a.take_up(Tool::Insert, "Click on a line to add a point there"),
        "deletion" => |a| a.take_up(Tool::Delete, "Click a point, a notch or a line to delete it"),
        "semi_circular" => |a| a.take_up(Tool::Curve, "Click the points of the curve one after the other"),
        "notches_notch" => |a| a.take_up(Tool::Notch, "Click on a line to put a notch there"),
        "straight" => |a| a.take_up(Tool::Straight(None), "Click the first end of the line. Click a point to join the line to it"),
        "control" => |a| {
            if a.sizes().is_empty() {
                a.help = "This sheet has no sizes".into();
            } else {
                a.tool = Tool::Grade;
                a.help = "Click a point to see how it moves in each size".into();
            }
        },
        "equate" => |a| {
            a.table = None;
            a.tool = Tool::Equate(None);
            a.help = "Click the point to copy the grading from".into();
        },
        "nest" => |a| {
            let none = a.sizes().is_empty();
            a.nest_on = !a.nest_on && !none;
            a.nest_one = None;
            a.help = if none { "This sheet has no sizes" } else if a.nest_on { "All sizes are shown. F9 hides them" } else { "" }.into();
        },
        "copy" => |a| {
            let ids = a.target();
            a.change("Copy", |p| {
                for id in ids {
                    p.copy_sheet(id);
                }
            });
            a.fit_all();
        },
        "delete" => |a| {
            let ids = a.target();
            a.change("Delete", |p| {
                for id in ids {
                    p.delete_sheet(id);
                }
            });
            a.selected.clear();
        },
        "sheet_sel" => |a| a.tool = Tool::SheetSel,
        "selection" => |a| a.tool = Tool::Select,
        "arrange" => |a| {
            a.tool = Tool::Arrange(None);
            a.help = "Click a sheet to pick it up, then click where it should go".into();
        },
        "arrange_all" => |a| {
            let area: f64 = a.pattern().sheets.iter().map(|s| (s.bounds().width() + MARGIN) * (s.bounds().height() + MARGIN)).sum();
            let widest = a.pattern().sheets.iter().map(|s| s.bounds().width()).fold(0.0, f64::max);
            let width = (area * (a.desk.width() / a.desk.height().max(1.0)) as f64 * 1.2).sqrt().max(widest);
            a.history.edit("Arrange all", |p| p.arrange(width));
            a.fit_all();
        },
        "recentre" => |a| {
            if let Some(b) = a.current_sheet().map(Sheet::placed) {
                a.view.fit(b, a.desk);
            }
        },
        "next" => |a| a.step(1),
        "previous" => |a| a.step(-1),
        "adjust" => |a| a.help = "Sheets always fit what is drawn on them".into(),
        "selective_visu" => |a| {
            let ids = a.target();
            if !ids.is_empty() {
                a.only = Some(ids);
                a.tidy();
                a.fit_all();
            }
        },
        "visu_all" => |a| {
            a.only = None;
            a.fit_all();
        },
        "scale_1" => |a| a.view.scale = TRUE_SIZE,
        "curve_points" => |a| a.show.curve_points ^= true,
        "display_seam_cut_lines" | "cut_piece" => |a| a.show.seams ^= true,
        "attach" => |a| a.take_up(Tool::Attach(None), "Click the end of a line, then the point it should go to"),
        "detach" => |a| a.take_up(Tool::Detach, "Click a line close to the point it shares with another line"),
        "piece_seam" => |a| a.take_up(Tool::CutOut, "Click inside each area of the piece. Enter makes the piece, Esc stops"),
        "industrialisation_axis" => |a| a.take_up(Tool::Grain(None), "Click one end of the grain line on a piece"),
        "variant" => |a| match a.pattern().quantities() {
            Ok(l) => a.quantities = Some(Quantities { rows: l.into_iter().map(|q| Row { cells: [q.single.to_string(), q.pairs.to_string(), q.fabric.clone()], of: q }).collect(), wrong: String::new() }),
            Err(e) => a.help = e,
        },
        "line_seam" => |a| a.take_up(Tool::Seam, "Click a line to set its seam allowance"),
        "notches" => |a| a.show.notches ^= true,
        "title_block" => |a| a.show.titles ^= true,
        "grid" => |a| a.show.grid ^= true,
        "scale" => |a| a.show.ruler ^= true,
        "rename_layer" => |a| {
            if let Some(l) = a.pattern().layers.first() {
                a.rename = Some(Rename { what: Renamed::Layer(l.id), text: l.name.clone() });
            }
        },
        "view_all_layers" => |a| a.history.look(|p| p.layers.iter_mut().for_each(|l| l.visible = true)),
        "display_layers_colors" => |a| a.show.layer_colors ^= true,
        "de_select" => |a| a.selected.clear(),
        "select_all_sheets" => |a| a.selected = a.shown().iter().map(|s| s.id).collect(),
        "automatic_save" => |a| a.autosave ^= true,
        "unit_mm" => |a| a.unit = Unit::Mm,
        "unit_1_10_mm" => |a| a.unit = Unit::Mm10,
        "unit_cm" => |a| a.unit = Unit::Cm,
        "unit_1_10_inch" => |a| a.unit = Unit::Inch(10),
        "unit_1_16_inch" => |a| a.unit = Unit::Inch(16),
        "unit_1_32_inch" => |a| a.unit = Unit::Inch(32),
        "unit_inch_fraction" => |a| a.unit = Unit::InchFraction,
        "show_hide_detached_menus" => |a| a.torn_shown ^= true,
        "icon_text" => |a| a.names_not_icons ^= true,
        "hide_help_bar" => |a| a.bars.help ^= true,
        "hide_status_bar" => |a| a.bars.state ^= true,
        "help_bar_on_top_of_window" => |a| a.bars.help_on_top ^= true,
        "status_bar_on_top_of_window" => |a| a.bars.state_on_top ^= true,
        "language_english" => |a| a.speak(Lang::English),
        "language_bahasa" => |a| a.speak(Lang::Bahasa),
        "version" => |a| a.about = true,
        "enlarge" => |a| a.view.zoom_at(a.desk, a.desk.center(), 2.0),
        "reduce" => |a| a.view.zoom_at(a.desk, a.desk.center(), 0.5),
        "zoom" => |a| {
            a.tool = Tool::ZoomBox;
            a.help = "Hold the button down and drag a box around the area to enlarge".into();
        },
        _ => return None,
    })
}

fn read(p: &Path) -> Result<Pattern, String> {
    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdro")) {
        file::load(p)
    } else {
        import::open(p)
    }
}

/// How long ago something happened, in words.
fn ago(t: std::time::SystemTime) -> String {
    let m = t.elapsed().map_or(0, |d| d.as_secs() / 60);
    match m {
        0..=1 => "a moment ago".into(),
        2..=119 => format!("{m} minutes ago"),
        120..=2879 => format!("{} hours ago", m / 60),
        _ => format!("{} days ago", m / 1440),
    }
}

/// What an imported file held that is not shown.
fn notes(p: &Pattern) -> Vec<String> {
    p.source.iter().flat_map(|s| s.not_understood.clone()).collect()
}

impl App {
    pub fn new(ask: Box<dyn Ask>, recovery: PathBuf) -> App {
        App {
            catalog: Catalog::load(),
            history: History::new(blank::usual()),
            path: None,
            selected: Vec::new(),
            only: None,
            page: 0,
            tool: Tool::Select,
            view: View { center: Pt::new(0.0, 0.0), scale: 1.0 },
            desk: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
            show: Show { curve_points: false, notches: true, titles: true, grid: false, ruler: false, layer_colors: false, seams: true },
            bars: Bars::default(),
            unit: Unit::Mm,
            names_not_icons: false,
            autosave: true,
            torn: Vec::new(),
            torn_shown: true,
            help: String::new(),
            notes: Vec::new(),
            about: false,
            curve: Vec::new(),
            mdl_offered: mdl_file::OFFERED,
            updates: updater::Updater::new("modaros.exe").in_words(tr),
            assistant: Assistant::default(),
            seam: None,
            cutting: None,
            quantities: None,
            rename: None,
            sizing: None,
            picked: None,
            drag: None,
            table: None,
            nest_on: false,
            nest_one: None,
            known_sizes: Default::default(),
            axis: 0,
            nest: None,
            by: Default::default(),
            quitting: false,
            ask,
            recovery,
            running: None,
            last_copy: f64::NEG_INFINITY,
        }
    }

    /// Offers to bring back work left by a Modaros that did not close properly.
    pub fn start(&mut self) {
        self.running = file::hold(&self.recovery);
        file::let_go(&self.recovery, None);
        for r in file::find_recovery(&self.recovery) {
            if file::in_use(&r) {
                continue;
            }
            let name = r.original.as_ref().and_then(|p| p.file_name()).map_or("a new model".into(), |n| n.to_string_lossy().into_owned());
            let newer = r.original.as_ref().and_then(|p| std::fs::metadata(p).ok()?.modified().ok()).is_some_and(|t| t > r.saved_at);
            let mut text = format!("Modaros closed before {name} was saved. There is a recovery copy from {}.", ago(r.saved_at));
            if newer {
                text += &format!("\n\n{name} was saved again after that, so the copy is probably out of date. If you open the copy, Save will ask for a new name.");
            }
            match self.ask.recover(&text) {
                Answer::Save => {}
                Answer::Discard => {
                    let _ = std::fs::remove_file(&r.file);
                    continue;
                }
                Answer::Cancel => continue, // offered again next time
            }
            let original = r.original.clone().filter(|_| !newer);
            match file::load(&r.file) {
                Ok(p) => {
                    self.replace(p, original.clone());
                    self.history.mark_unsaved();
                    // The work now lives in this program's own copy.
                    if file::write_recovery(&self.recovery, self.history.now(), original.as_deref()).is_ok() {
                        let _ = std::fs::remove_file(&r.file);
                    }
                    return;
                }
                Err(e) => self.ask.tell(&e),
            }
        }
    }

    pub fn pattern(&self) -> &Pattern {
        self.history.now()
    }

    pub fn current_sheet(&self) -> Option<&Sheet> {
        self.pattern().current.and_then(|id| self.pattern().sheet(id))
    }

    /// The sheets on view.
    pub fn shown(&self) -> Vec<&Sheet> {
        self.pattern().sheets.iter().filter(|s| self.only.as_ref().is_none_or(|o| o.contains(&s.id))).collect()
    }

    /// The selected sheets, or the current one when none is selected.
    fn target(&self) -> Vec<Id> {
        if self.selected.is_empty() {
            self.current_sheet().map(|s| s.id).into_iter().collect()
        } else {
            self.selected.clone()
        }
    }

    pub fn handles(id: &str) -> bool {
        action(id).is_some()
    }

    /// Whether a command that switches something is on. `None` for the others.
    pub fn is_on(&self, id: &str) -> Option<bool> {
        Some(match id {
            "curve_points" => self.show.curve_points,
            "notches" => self.show.notches,
            "display_seam_cut_lines" | "cut_piece" => self.show.seams,
            "title_block" => self.show.titles,
            "grid" => self.show.grid,
            "nest" => self.nest_on,
            "scale" => self.show.ruler,
            "display_layers_colors" => self.show.layer_colors,
            "automatic_save" => self.autosave,
            "show_hide_detached_menus" => self.torn_shown,
            "language_english" => lang::now() == Lang::English,
            "language_bahasa" => lang::now() == Lang::Bahasa,
            "icon_text" => self.names_not_icons,
            "hide_help_bar" => !self.bars.help,
            "hide_status_bar" => !self.bars.state,
            "help_bar_on_top_of_window" => self.bars.help_on_top,
            "status_bar_on_top_of_window" => self.bars.state_on_top,
            "unit_mm" => self.unit == Unit::Mm,
            "unit_1_10_mm" => self.unit == Unit::Mm10,
            "unit_cm" => self.unit == Unit::Cm,
            "unit_1_10_inch" => self.unit == Unit::Inch(10),
            "unit_1_16_inch" => self.unit == Unit::Inch(16),
            "unit_1_32_inch" => self.unit == Unit::Inch(32),
            "unit_inch_fraction" => self.unit == Unit::InchFraction,
            _ => return None,
        })
    }

    pub fn run(&mut self, id: &str) {
        if let Some(n) = id.strip_prefix("page ").and_then(|n| n.parse().ok()) {
            self.page = n;
            return;
        }
        if let Some(n) = id.strip_prefix("deck_page_").and_then(|n| n.parse::<u8>().ok()) {
            self.page = n - 1;
            return;
        }
        if id == "redo" {
            let before = self.ids();
            self.help = match self.history.redo() {
                Some(l) => format!("Done again: {l}"),
                None => "Nothing to redo".into(),
            };
            self.show_new(&before);
            return;
        }
        match action(id).filter(|_| is_ready(id)) {
            Some(f) => {
                self.help.clear();
                f(self);
            }
            None => self.help = "not ready yet".into(),
        }
    }

    fn step(&mut self, by: i32) {
        let on_view: Vec<Id> = self.shown().iter().map(|s| s.id).collect();
        let Some(at) = on_view.iter().position(|id| Some(*id) == self.pattern().current) else { return };
        self.set_current(on_view[(at as i32 + by).rem_euclid(on_view.len() as i32) as usize]);
        self.reveal();
    }

    pub fn set_current(&mut self, id: Id) {
        self.history.look(|p| p.current = Some(id));
    }

    /// Moves the view when the current sheet is outside it.
    fn reveal(&mut self) {
        let Some(b) = self.current_sheet().map(Sheet::placed) else { return };
        let seen = Rect::from_two_pos(self.view.to_screen(self.desk, b.min), self.view.to_screen(self.desk, b.max));
        if !self.desk.contains_rect(seen) {
            self.view.fit(b, self.desk);
        }
    }

    pub fn fit_all(&mut self) {
        let b = self.shown().iter().map(|s| s.placed()).reduce(|a, b| BBox {
            min: Pt::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
            max: Pt::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
        });
        if let Some(b) = b {
            self.view.fit(b, self.desk);
        }
    }

    /// Drops selected and hidden sheets that no longer exist.
    fn tidy(&mut self) {
        let p = self.history.now();
        self.selected.retain(|&id| p.sheet(id).is_some());
        if let Some(o) = &mut self.only {
            o.retain(|&id| p.sheet(id).is_some());
        }
        if self.only.as_ref().is_some_and(Vec::is_empty) {
            self.only = None;
        }
        if matches!(self.tool, Tool::Arrange(Some(_))) {
            self.tool = Tool::Arrange(None);
        }
        self.curve.clear();
        // After an undo the first end may be on a point that is gone.
        if matches!(self.tool, Tool::Straight(Some(_))) {
            self.tool = Tool::Straight(None);
        }
        if matches!(self.tool, Tool::Grain(Some(_))) {
            self.tool = Tool::Grain(None);
        }
        if self.picked.is_some_and(|k| self.pattern().position(k).is_none()) {
            self.picked = None;
        }
        self.read_table();
        // The current sheet is always one that can be seen.
        let current = self.pattern().current;
        if let Some(first) = self.only.as_ref().filter(|o| !current.is_some_and(|c| o.contains(&c))).and_then(|o| o.last().copied()) {
            self.set_current(first);
        }
    }

    fn ids(&self) -> Vec<Id> {
        self.pattern().sheets.iter().map(|s| s.id).collect()
    }

    /// Edits the pattern; sheets that are new appear on view.
    fn change(&mut self, label: &str, f: impl FnOnce(&mut Pattern)) {
        let before = self.ids();
        self.history.edit(label, f);
        self.show_new(&before);
    }

    fn show_new(&mut self, before: &[Id]) {
        let new: Vec<Id> = self.ids().into_iter().filter(|id| !before.contains(id)).collect();
        if let Some(o) = &mut self.only {
            o.extend(new);
        }
        self.tidy();
    }

    fn replace(&mut self, p: Pattern, path: Option<PathBuf>) {
        self.history = History::new(p);
        self.path = path;
        self.selected.clear();
        self.only = None;
        self.notes.clear();
        self.rename = None;
        self.sizing = None;
        self.quantities = None;
        self.picked = None;
        self.drag = None;
        self.table = None;
        self.nest = None;
        self.nest_one = None;
        self.axis = 0;
        self.tool = Tool::Select;
        file::clear_recovery(&self.recovery);
        self.fit_all();
    }

    /// Opens a file in place of the pattern on the desk. On an error nothing changes.
    pub fn open(&mut self, from: &Path) {
        match read(from) {
            Ok(p) => {
                let n = notes(&p);
                self.replace(p, Some(from.to_path_buf()));
                self.notes = n;
            }
            Err(e) => self.ask.tell(&e),
        }
    }

    /// Opens a file that was dropped on the window or given at start-up.
    pub fn open_dropped(&mut self, from: &Path) {
        if self.may_leave() {
            self.open(from);
        }
    }

    /// True when the pattern on the desk may be put away.
    fn may_leave(&mut self) -> bool {
        if !self.history.dirty() {
            return true;
        }
        match self.ask.save_changes(&self.title()) {
            Answer::Save => self.save(false),
            Answer::Discard => true,
            Answer::Cancel => false,
        }
    }

    pub fn title(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or(self.pattern().name.clone(), |n| n.to_string_lossy().into_owned())
    }

    /// Returns whether the pattern is safely on disk. An imported file is never written over.
    fn save(&mut self, choose: bool) -> bool {
        let own = self.path.clone().filter(|p| !choose && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdro")));
        let to = match own {
            Some(p) => p,
            None => {
                let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or(self.pattern().name.clone(), |n| n.to_string_lossy().into_owned());
                // Whether Modaris takes a model that began here has never been tried.
                let mdl = self.mdl_offered && self.pattern().is_model() && !self.pattern().is_own_model();
                let Some(p) = self.ask.save_path(&name, mdl) else { return false };
                if mdl && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdl")) {
                    return self.save_mdl(p);
                }
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdro")) {
                    p
                } else {
                    let mut n = p.into_os_string();
                    n.push(".mdro");
                    let p = PathBuf::from(n);
                    // Windows only asked about the name without the ending.
                    if p.exists() && !self.ask.yes_no(&format!("{} already exists. Replace it?", p.display())) {
                        return false;
                    }
                    p
                }
            }
        };
        match file::save(self.history.now(), &to) {
            Ok(()) => {
                self.help = format!("Saved {}", to.display());
                self.path = Some(to);
                self.history.mark_saved();
                file::clear_recovery(&self.recovery);
                true
            }
            Err(e) => {
                self.ask.tell(&e);
                false
            }
        }
    }

    /// Saves a model as a new `.MDL`. Returns whether all of the work is in it.
    fn save_mdl(&mut self, to: PathBuf) -> bool {
        let left_out = match mdl_file::left_out(self.pattern()) {
            Ok(l) => l,
            Err(e) => {
                self.ask.tell(&e);
                return false;
            }
        };
        let list = left_out.iter().map(|l| format!("• {l}")).collect::<Vec<_>>().join("\n");
        if !left_out.is_empty() && !self.ask.yes_no(&format!("An .MDL file cannot hold this:\n{list}\n\nSave the rest? Save as .mdro as well to keep everything.")) {
            return false;
        }
        if let Err(e) = mdl_file::save(self.pattern(), &to) {
            self.ask.tell(&e);
            return false;
        }
        self.help = format!("Saved {}, and read back in every size", to.display());
        if !left_out.is_empty() {
            return false;
        }
        self.path = Some(to);
        self.history.mark_saved();
        file::clear_recovery(&self.recovery);
        true
    }

    /// Called often with the time in seconds; writes the recovery copy when it is due.
    pub fn tick(&mut self, now: f64) {
        if self.last_copy == f64::NEG_INFINITY {
            self.last_copy = now;
        }
        if now - self.last_copy < AUTOSAVE {
            return;
        }
        self.last_copy = now;
        if self.autosave && self.history.dirty() {
            if let Err(e) = file::write_recovery(&self.recovery, self.history.now(), self.path.as_deref()) {
                self.help = e;
            }
        }
    }

    /// A proper goodbye: no recovery copy is needed.
    pub fn leave(&mut self) {
        file::clear_recovery(&self.recovery);
        file::let_go(&self.recovery, self.running.take());
    }

    pub fn finish_rename(&mut self) {
        let Some(r) = self.rename.take() else { return };
        let name = r.text.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.history.edit("Rename", |p| match r.what {
            Renamed::Sheet(id) => {
                if let Some(s) = p.sheet_mut(id) {
                    s.name = name;
                }
            }
            Renamed::Layer(id) => {
                if let Some(l) = p.layers.iter_mut().find(|l| l.id == id) {
                    l.name = name;
                }
            }
        });
    }

    /// Makes the new model, or gives the open one its new sizes. The window stays when something is wrong.
    pub fn finish_sizing(&mut self) {
        let Some(mut z) = self.sizing.take() else { return };
        let done = z.read().and_then(|(sizes, base)| match &z.name {
            Some(name) => {
                let name = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or("New model");
                let mut p = blank::model(name, &sizes, base)?;
                p.new_sheet()?;
                self.replace(p, None);
                self.help = "New model. Draw its outlines with Straight and Semi Circular on page F1".into();
                Ok(())
            }
            None => {
                self.history.try_edit("Sizes", |p| p.set_sizes(&sizes, base))?;
                self.nest = None;
                self.nest_one = None;
                self.help = "Sizes changed".into();
                self.read_table();
                Ok(())
            }
        });
        if let Err(e) = done {
            z.wrong = e;
            self.sizing = Some(z);
        } else {
            self.fit_all();
        }
    }

    /// Keeps the typed quantities. The window stays when something is wrong.
    pub fn finish_quantities(&mut self) {
        let Some(mut w) = self.quantities.take() else { return };
        let number = |t: &str| if t.trim().is_empty() { Some(0) } else { t.trim().parse::<u32>().ok() };
        let read = |r: &Row| Some(Quantity { single: number(&r.cells[0])?, pairs: number(&r.cells[1])?, fabric: r.cells[2].trim().to_string(), ..r.of.clone() });
        let all: Option<Vec<Quantity>> = w.rows.iter().map(read).collect();
        let done = all.ok_or("Type whole numbers, for example 1 or 2".to_string()).and_then(|l| {
            let same = l.iter().zip(&w.rows).all(|(q, r)| *q == r.of);
            if same { Ok(()) } else { self.history.try_edit("Variant", |p| p.set_quantities(&l)) }
        });
        match done {
            Ok(()) => self.help = "Quantities kept. Domino uses them".into(),
            Err(e) => {
                w.wrong = e;
                self.quantities = Some(w);
            }
        }
    }

    /// A click on the desk at `at`, on the sheet `on`.
    pub fn click(&mut self, at: Pt, on: Option<Id>) {
        match self.tool {
            Tool::Select => {
                if let Some(id) = on {
                    // Clicking elsewhere drops the selection, so commands work on the sheet clicked last.
                    if !self.selected.contains(&id) {
                        self.selected.clear();
                    }
                    self.set_current(id);
                }
            }
            Tool::SheetSel => match on {
                Some(id) if self.selected.contains(&id) => self.selected.retain(|&s| s != id),
                Some(id) => {
                    self.selected.push(id);
                    self.set_current(id);
                }
                None => self.selected.clear(),
            },
            Tool::Arrange(None) => {
                if let Some(id) = on {
                    if !self.selected.contains(&id) {
                        self.selected = vec![id];
                    }
                    self.set_current(id);
                    self.tool = Tool::Arrange(Some(at));
                }
            }
            Tool::Arrange(Some(from)) => {
                let ids = self.selected.clone();
                self.history.edit("Arrange", |p| {
                    for s in p.sheets.iter_mut().filter(|s| ids.contains(&s.id)) {
                        s.at = s.at + (at - from);
                    }
                });
                self.tool = Tool::Arrange(None);
            }
            Tool::ZoomBox => {}
            Tool::Seam => self.pick_seam(at, on),
            Tool::Attach(from) => {
                if self.pick(at, on) {
                    self.attach(from);
                }
            }
            Tool::Detach => {
                if self.pick(at, on) {
                    if let (Some(p), Some((_, here))) = (self.picked.take(), self.here(at, on)) {
                        self.reshape("Detach", |m, _| m.detach_point(p, here).map(|()| "Detached. The line has a point of its own now".into()));
                    }
                }
            }
            Tool::CutOut => self.add_area(at, on),
            Tool::Compare => self.pick_side(at, on),
            Tool::Reshape => {
                self.pick(at, on);
            }
            Tool::Grade => {
                let found = self.pick(at, on);
                self.table = None;
                if found {
                    self.help = "Type how far the point moves in each size, then press Apply".into();
                    self.read_table();
                }
            }
            Tool::Equate(from) => {
                if self.pick(at, on) {
                    self.equate(from);
                }
            }
            Tool::Insert | Tool::Delete | Tool::Notch | Tool::Straight(_) | Tool::Curve | Tool::Grain(_) => self.draw(at, on),
        }
    }

    /// Picks the point at a place on the desk. Returns whether there is one.
    pub fn pick(&mut self, at: Pt, on: Option<Id>) -> bool {
        self.drag = None;
        self.picked = None;
        let Some(sheet) = on else { return false };
        self.set_current(sheet);
        let reach = 8.0 / self.view.scale;
        let Some(here) = self.pattern().sheet(sheet).map(|s| s.from_desk(at)) else { return false };
        self.picked = self.pattern().point_near(sheet, here, reach);
        self.help = match self.picked {
            Some(_) => "Drag the point, or type the distance and press Enter".into(),
            None => "No point that can be moved here. Points of worked-out outlines are moved on the sheet they come from".into(),
        };
        self.picked.is_some()
    }

    pub fn drag_start(&mut self, at: Pt, on: Option<Id>) {
        if self.pick(at, on) {
            self.drag = Some(at);
        }
    }

    pub fn drag_end(&mut self, at: Pt) {
        if let Some(from) = self.drag.take() {
            self.move_picked(at - from);
        }
    }

    /// Moves the picked point by the typed distances.
    pub fn move_typed(&mut self) {
        let [x, y] = [0, 1].map(|n| self.unit.read(&self.by[n]));
        match (x, y) {
            (Some(x), Some(y)) => self.move_picked(Pt::new(x, y)),
            _ => self.help = "Type a number, for example 12.5 or -3".into(),
        }
    }

    /// Changes a shape and says what was done, why not, or that an outline needs a look.
    fn reshape(&mut self, label: &str, f: impl FnOnce(&mut Pattern, Unit) -> Result<String, String>) {
        let outlines = |a: &App| notes(a.pattern()).into_iter().find(|n| n.starts_with("Outlines to check"));
        let (before, unit) = (outlines(self), self.unit);
        let said = match self.history.try_edit(label, |p| f(p, unit)) {
            Err(e) => e,
            Ok(done) => match outlines(self).filter(|n| Some(n) != before.as_ref()) {
                Some(n) => format!("{done}, but look at this: {n}. Ctrl+Z takes it back"),
                None => done,
            },
        };
        self.tidy();
        self.help = said;
    }

    /// A click with one of the drawing tools.
    fn draw(&mut self, at: Pt, on: Option<Id>) {
        // A sheet is only as large as what is drawn on it, so a line may go on, or begin, beside it.
        let beside = match self.tool {
            Tool::Straight(Some(from)) | Tool::Grain(Some(from)) => Some(from.sheet),
            Tool::Straight(None) | Tool::Curve => self.curve.last().map(|l| l.sheet).or(self.pattern().current),
            _ => None,
        };
        // A grain line stays on its piece, also where another sheet lies under the mouse.
        let on = if let Tool::Grain(Some(from)) = self.tool { Some(from.sheet) } else { on };
        let Some(sheet) = on.or(beside) else { return };
        self.set_current(sheet);
        let reach = 8.0 / self.view.scale;
        let Some(here) = self.pattern().sheet(sheet).map(|s| s.from_desk(at)) else { return };
        match self.tool {
            Tool::Insert => self.reshape("Insert Point", |p, _| p.insert_point(sheet, here, reach).map(|_| "Point added".into())),
            Tool::Delete => self.reshape("Deletion", |p, _| p.delete_at(sheet, here, reach).map(|what| format!("{what} deleted"))),
            Tool::Notch => self.reshape("Notch", |p, _| p.add_notch(sheet, here, reach).map(|()| "Notch added".into())),
            Tool::Straight(None) => {
                self.tool = Tool::Straight(Some(self.pattern().spot(sheet, here, reach)));
                self.help = "Now click the other end, or type how far away it is. Esc stops".into();
            }
            Tool::Grain(None) => {
                if self.pattern().sheet(sheet).is_some_and(|s| s.from.is_some() && s.piece.is_none()) {
                    self.help = "Click on a piece. This sheet is a drawing; cut a piece out of it first (F4, Seam)".into();
                    return;
                }
                self.tool = Tool::Grain(Some(self.pattern().spot(sheet, here, reach)));
                self.help = "Now click the other end. A line that is nearly level or upright is made exactly so. Esc stops".into();
            }
            Tool::Grain(Some(from)) => {
                let to = self.pattern().spot(sheet, here, reach);
                self.reshape("Grain line", |p, _| p.set_grain(sheet, from.at, to.at).map(|()| "Grain line drawn".into()));
                self.tool = Tool::Grain(None);
            }
            Tool::Straight(Some(from)) => self.draw_straight(from, self.pattern().spot(sheet, here, reach)),
            Tool::Curve => {
                if self.curve.last().is_some_and(|l| l.sheet == sheet && l.at.dist(here) <= reach) {
                    return self.finish_curve();
                }
                if self.curve.last().is_some_and(|l| l.sheet != sheet) {
                    self.help = "Go on with the curve on the sheet where it began. Esc drops it".into();
                    return;
                }
                self.curve.push(self.pattern().spot(sheet, here, reach));
                self.help = if self.curve.len() > 3 && self.curve.len() % 2 == 0 {
                    "Click the next point. With an even number of points the last part is straight".into()
                } else {
                    "Click the next point. Double-click the last one, or press Enter, to finish. Esc drops the curve".into()
                };
            }
            _ => {}
        }
    }

    fn draw_straight(&mut self, from: Spot, to: Spot) {
        self.reshape("Straight", |p, _| p.add_line(&[from, to]).map(|()| "Line drawn".into()));
        self.tool = Tool::Straight(None);
    }

    /// Draws the line whose first end was clicked to the place at the typed distance.
    pub fn draw_typed(&mut self) {
        let Tool::Straight(Some(from)) = self.tool else { return };
        // Nothing typed means no distance.
        let [x, y] = [0, 1].map(|n| if self.by[n].trim().is_empty() { Some(0.0) } else { self.unit.read(&self.by[n]) });
        let (Some(x), Some(y)) = (x, y) else {
            self.help = "Type a number, for example 12.5 or -3".into();
            return;
        };
        // Joins the line to a point that is exactly there.
        let to = self.pattern().spot(from.sheet, from.at + Pt::new(x, y), 0.05);
        self.draw_straight(from, to);
        self.by = Default::default();
        let end = self.pattern().sheet(to.sheet).map(|s| s.at + to.at - s.bounds().min);
        if end.is_some_and(|p| !self.desk.contains(self.view.to_screen(self.desk, p))) {
            self.fit_all();
        }
    }

    /// Changes the language on the screen and keeps the choice.
    fn speak(&mut self, l: Lang) {
        lang::set(l);
        if let Err(e) = lang::keep() {
            self.help = format!("The language could not be kept for next time: {e}");
        }
    }

    /// Reads the seam allowance of the clicked line.
    fn pick_seam(&mut self, at: Pt, on: Option<Id>) {
        self.seam = None;
        let Some((sheet, here)) = self.here(at, on) else { return };
        match self.pattern().seam_at(sheet, here, 8.0 / self.view.scale) {
            Ok((d, f)) => {
                let one = self.unit.read("1").unwrap_or(1.0);
                self.seam = Some(Seam { sheet, at: here, wide: [d, f].map(|w| format!("{}", (w / one * 1000.0).round() / 1000.0)) });
                self.help = "Type the width at the start and at the end of the line, then press Apply".into();
            }
            Err(e) => self.help = e,
        }
    }

    pub fn apply_seam(&mut self) {
        let Some(s) = &self.seam else { return };
        let (Some(d), Some(f)) = (self.unit.read(&s.wide[0]), self.unit.read(&s.wide[1])) else {
            self.help = "Type a number, for example 10".into();
            return;
        };
        let (sheet, at, reach) = (s.sheet, s.at, 8.0 / self.view.scale);
        self.reshape("Line Seam", |p, unit| p.set_seam(sheet, at, reach, (d, f)).map(|()| format!("Seam allowance: {} to {}", unit.show(d), unit.show(f))));
    }

    /// The second click of Attach, or the first when there is none yet.
    fn attach(&mut self, from: Option<Picked>) {
        let Some(from) = from else {
            self.tool = Tool::Attach(self.picked);
            self.help = "Now click the point it should go to".into();
            return;
        };
        let Some(to) = self.picked.take() else { return };
        self.reshape("Attach", |p, _| p.attach(from, to).map(|()| "Attached. The lines share this point now".into()));
        self.tool = Tool::Attach(None);
    }

    /// Adds the area around a place to the piece that is being cut out, or takes it away again.
    fn add_area(&mut self, at: Pt, on: Option<Id>) {
        let Some((sheet, here)) = self.here(at, on) else { return };
        let mut c = self.cutting.take().filter(|c| c.sheet == sheet).unwrap_or_else(|| Cutting { sheet, places: Vec::new(), outline: Vec::new(), name: self.pattern().free_name() });
        let places: Vec<Pt> = c.places.iter().copied().chain([here]).collect();
        match self.pattern().area_around(sheet, &places) {
            Ok(sides) => {
                c.outline = sides.iter().flat_map(|s| s.1.pts[..s.1.pts.len() - 1].iter().copied()).collect();
                c.places = if c.outline.is_empty() { Vec::new() } else { places };
                self.help = "Click more areas, or an area again to take it away. Enter makes the piece, Esc stops".into();
            }
            Err(e) => self.help = e,
        }
        self.cutting = Some(c).filter(|c| !c.places.is_empty());
    }

    /// Makes the piece of the chosen areas.
    pub fn finish_cutting(&mut self) {
        let Some(c) = self.cutting.take() else { return };
        let before = self.ids();
        let undo = self.history.shared();
        self.reshape("Seam", |p, _| p.cut_out(c.sheet, &c.places, &c.name).map(|()| format!("Made: {}", c.name.trim())));
        if std::sync::Arc::ptr_eq(&undo, &self.history.shared()) {
            // Not possible: the choice stays, with the reason in the help line.
            self.cutting = Some(c);
        } else {
            self.show_new(&before);
            self.fit_all();
        }
    }

    /// The clicked sheet, made current, and the place on it.
    fn here(&mut self, at: Pt, on: Option<Id>) -> Option<(Id, Pt)> {
        let sheet = on?;
        self.set_current(sheet);
        Some((sheet, self.pattern().sheet(sheet)?.from_desk(at)))
    }

    /// Lets the user choose two sides that will be sewn together.
    pub fn compare_sides(&mut self) {
        self.take_up(Tool::Compare, "Click a side, then the side it is sewn to");
    }

    fn pick_side(&mut self, at: Pt, on: Option<Id>) {
        let Some((sheet, here)) = self.here(at, on) else { return };
        let reach = 8.0 / self.view.scale;
        let Some(side) = self.pattern().sheet(sheet).and_then(|s| assistant::side_near(s, here, reach)) else {
            self.help = "No line here. Click on a side of a piece".into();
            return;
        };
        self.help = match self.assistant.first.take() {
            Some(first) => {
                self.assistant.fit = assistant::compare(self.history.now(), [first, side], self.assistant.sizes.as_deref());
                "Click another side to compare again. Esc stops"
            }
            None => {
                (self.assistant.first, self.assistant.fit) = (Some(side), None);
                "Now click the side it is sewn to"
            }
        }
        .into();
    }

    /// Brings a sheet, or a place on it, into view and marks the place.
    pub fn show_place(&mut self, sheet: Id, at: Option<Pt>) {
        if self.only.as_ref().is_some_and(|o| !o.contains(&sheet)) {
            self.only = None;
        }
        self.set_current(sheet);
        self.assistant.mark = at.map(|p| (sheet, p));
        let Some(s) = self.pattern().sheet(sheet) else { return };
        let (all, spot) = (s.placed(), at.map(|p| s.to_desk(p)));
        self.view.fit(all, self.desk);
        if let Some(p) = spot {
            self.view.center = p;
            self.view.scale *= 2.0;
        }
    }

    /// Ends the curve that is being drawn.
    pub fn finish_curve(&mut self) {
        if self.curve.len() < 2 {
            self.help = "Click at least two points".into();
            return;
        }
        let through = std::mem::take(&mut self.curve);
        self.reshape("Curve", |p, _| p.add_line(&through).map(|()| "Curve drawn".into()));
    }

    fn move_picked(&mut self, by: Pt) {
        let Some(k) = self.picked else { return };
        if by == Pt::new(0.0, 0.0) {
            return;
        }
        self.reshape("Reshape", |p, unit| p.move_point(k, by).map(|()| format!("Moved: X {}   Y {}", unit.show(by.x), unit.show(by.y))));
    }

    /// The size axes of the current sheet.
    pub fn sizes(&self) -> Vec<Axis> {
        let (Some(k), Some(s)) = (self.current_sheet().and_then(|s| s.from), &self.pattern().source) else { return Vec::new() };
        let mut known = self.known_sizes.borrow_mut();
        if let Some((_, _, all)) = known.as_ref().filter(|(b, of, _)| std::sync::Arc::ptr_eq(b, &s.bytes) && *of == k) {
            return all.clone();
        }
        let all = grade::axes(&s.bytes, Some(k));
        *known = Some((s.bytes.clone(), k, all.clone()));
        all
    }

    fn axis_now(&self) -> Option<Axis> {
        let all = self.sizes();
        all.get(self.axis).or(all.first()).cloned()
    }

    /// Fills the grading table for the picked point.
    pub fn read_table(&mut self) {
        self.table = None;
        if self.tool != Tool::Grade {
            return;
        }
        let Some((point, axis)) = self.picked.zip(self.axis_now()) else { return };
        match self.pattern().record(point).and_then(|(b, k)| grade::rule(&b, k, &axis)) {
            Ok(r) => {
                let text = |v: f64| {
                    let v = v / self.unit.read("1").unwrap_or(1.0);
                    let t = format!("{v:.3}");
                    let t = t.trim_end_matches('0').trim_end_matches('.');
                    if t == "-0" { "0".to_string() } else { t.to_string() }
                };
                let follows = r.is_none();
                let cells = match r {
                    Some(m) => m.iter().map(|m| [text(m.x), text(m.y)]).collect(),
                    None => vec![["0".into(), "0".into()]; axis.sizes.len()],
                };
                self.table = Some(Table { axis, point, cells, follows });
            }
            Err(e) => self.help = e,
        }
    }

    /// Writes the typed grading table into the model.
    pub fn apply_table(&mut self) {
        let Some(t) = &self.table else { return };
        let (axis, point) = (t.axis.clone(), t.point);
        // A number nobody touched keeps all its decimals.
        let old = self.pattern().record(point).and_then(|(b, k)| grade::rule(&b, k, &axis)).ok().flatten();
        let mut moves = Vec::new();
        for (n, (c, z)) in t.cells.iter().zip(&axis.sizes).enumerate() {
            let (Some(mut x), Some(mut y)) = (self.unit.read(&c[0]), self.unit.read(&c[1])) else {
                self.help = format!("Size {}: type a number, for example 12.5 or -3", z.name);
                return;
            };
            if let Some(o) = old.as_ref().and_then(|o| o.get(n)) {
                let near = 0.00051 * self.unit.read("1").unwrap_or(1.0);
                x = if (x - o.x).abs() < near { o.x } else { x };
                y = if (y - o.y).abs() < near { o.y } else { y };
            }
            moves.push(Move { step: z.step, x, y });
        }
        if old.as_ref() == Some(&moves) {
            self.help = "Nothing was changed".into();
            return;
        }
        self.grade_point(point, &axis, &moves);
    }

    fn grade_point(&mut self, point: Picked, axis: &Axis, moves: &[Move]) {
        let said = match self.history.try_edit("Grading", |p| p.set_grading(point, axis, moves)) {
            Ok(p) => {
                self.picked = Some(p);
                "Grading changed".into()
            }
            Err(e) => e,
        };
        self.tidy();
        self.help = said;
    }

    fn equate(&mut self, from: Option<Picked>) {
        let Some((to, axis)) = self.picked.zip(self.axis_now()) else {
            self.help = "This sheet has no sizes".into();
            return;
        };
        let read = |k: Picked| self.pattern().record(k).and_then(|(b, k)| grade::rule(&b, k, &axis));
        let Some(from) = from else {
            let r = read(to);
            self.help = match r {
                Ok(Some(_)) => {
                    self.tool = Tool::Equate(Some(to));
                    "Now click the point that should move the same way".into()
                }
                Ok(None) => "This point has no grading of its own. Choose another".into(),
                Err(e) => e,
            };
            return;
        };
        let r = read(from);
        self.tool = Tool::Equate(None);
        match r {
            Ok(Some(m)) => self.grade_point(to, &axis, &m),
            Ok(None) => {}
            Err(e) => self.help = e,
        }
    }

    /// Works the sizes out again when the model has changed.
    pub fn refresh_nest(&mut self) {
        if !self.nest_on {
            self.nest = None;
            return;
        }
        let Some((axis, src)) = self.axis_now().zip(self.pattern().source.as_ref().map(|s| s.bytes.clone())) else { return };
        if self.nest.as_ref().is_some_and(|n| std::sync::Arc::ptr_eq(&n.of, &src) && n.axis == axis) {
            return;
        }
        let work: Vec<_> = axis.sizes.iter().map(|z| (src.clone(), axis.step(z))).map(|(b, s)| std::thread::spawn(move || import::read_size(b, s))).collect();
        let sheets = work.into_iter().map(|w| w.join().ok().and_then(Result::ok).map_or_else(BTreeMap::new, |p| p.sheets.into_iter().filter_map(|s| Some((s.from?, s))).collect())).collect();
        self.nest = Some(Nest { of: src, axis, sheets });
    }

    fn take_up(&mut self, tool: Tool, help: &str) {
        self.stop_tool();
        self.tool = tool;
        self.help = help.into();
    }

    /// Esc: puts the tool away.
    pub fn stop_tool(&mut self) {
        self.curve.clear();
        self.cutting = None;
        self.seam = None;
        (self.assistant.first, self.assistant.fit) = (None, None);
        self.table = None;
        self.picked = None;
        self.drag = None;
        self.tool = Tool::Select;
        self.help.clear();
    }
}

/// Every command in the order in which a shortcut is looked up: the open page, menus, guided
/// functions, then the other pages.
fn in_order(c: &Catalog, page: u8) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    for p in c.page(page) {
        out.extend(p.items.into_iter().filter_map(|e| match e {
            Entry::Command(k) => Some(k),
            _ => None,
        }));
    }
    out.extend(c.commands().into_iter().cloned());
    out
}

/// Characters such as `+` or `$` sit on different keys in different countries, so they are
/// recognised by what was typed and not by the key.
fn is_symbol(s: &str) -> Option<char> {
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(c), None) if !c.is_ascii_alphanumeric() && !c.is_whitespace() => Some(c),
        _ => None,
    }
}

/// The command for a key press. While a name is being typed only function keys and most Ctrl
/// combinations count.
pub fn shortcut_hit(c: &Catalog, page: u8, events: &[Event], typing: bool) -> Option<String> {
    let own = |id: &str| Some(id.to_string());
    for e in events {
        let s = match e {
            Event::Key { key, pressed: true, modifiers: m, .. } => Shortcut { key: *key, ctrl: m.ctrl || m.command, alt: m.alt, shift: m.shift },
            // The toolkit turns these three into clipboard events.
            Event::Copy if !typing => ctrl(Key::C),
            Event::Cut if !typing => ctrl(Key::X),
            Event::Paste(_) if !typing => ctrl(Key::V),
            Event::Text(t) if !typing => {
                match t.as_str() {
                    ">" => return own("enlarge"),
                    "<" => return own("reduce"),
                    _ => {}
                }
                if let Some(ch) = is_symbol(t) {
                    if let Some(k) = in_order(c, page).into_iter().find(|k| is_symbol(&k.shown) == Some(ch) || k.keys.iter().any(|s| *s == plain(s.key) && is_symbol(s.key.symbol_or_name()) == Some(ch))) {
                        return Some(k.id);
                    }
                }
                continue;
            }
            _ => continue,
        };
        let page_key = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8].iter().position(|k| *k == s.key);
        match (page_key, s.ctrl, s.alt, s.shift) {
            (Some(n), false, false, false) => return own(&format!("page {}", n + 1)),
            (Some(0), false, true, false) => return own("page 9"),
            (Some(7), false, true, false) => return own("page 0"),
            _ => {}
        }
        let editing = matches!(s.key, Key::A | Key::C | Key::V | Key::X | Key::Y | Key::Z);
        if typing && (!s.ctrl || editing) {
            continue;
        }
        if !s.ctrl && !s.alt && is_symbol(s.key.symbol_or_name()).is_some() {
            continue; // comes as text as well
        }
        if s == plain(Key::Enter) {
            return own("zoom");
        }
        let same = |k: &Shortcut| k.key == s.key && k.ctrl == s.ctrl && k.alt == s.alt && (k.shift == s.shift || s.ctrl || s.alt);
        if let Some(k) = in_order(c, page).into_iter().find(|k| k.keys.iter().any(same)) {
            return Some(k.id);
        }
        if s == ctrl(Key::Y) {
            return own("redo");
        }
        if s == plain(Key::S) {
            return own("selection");
        }
    }
    None
}

fn plain(key: Key) -> Shortcut {
    Shortcut { key, ctrl: false, alt: false, shift: false }
}

fn ctrl(key: Key) -> Shortcut {
    Shortcut { ctrl: true, ..plain(key) }
}

/// Shortcuts that belong to more than one command, with the commands in the order they are tried.
pub fn shared_shortcuts(c: &Catalog) -> Vec<(String, Vec<String>)> {
    let mut by: BTreeMap<Shortcut, Vec<String>> = BTreeMap::new();
    for k in c.commands() {
        for s in &k.keys {
            let l = by.entry(*s).or_default();
            let name = k.id.clone();
            if !l.contains(&name) {
                l.push(name);
            }
        }
    }
    let text = |s: Shortcut| {
        let m = Modifiers { alt: s.alt, ctrl: s.ctrl, shift: s.shift, ..Default::default() };
        eframe::egui::KeyboardShortcut::new(m, s.key).format(&eframe::egui::ModifierNames::NAMES, false)
    };
    by.into_iter().filter(|(_, l)| l.len() > 1).map(|(s, l)| (text(s), l)).collect()
}
