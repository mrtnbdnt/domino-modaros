//! Domino-Marker Making desktop UI, laid out like a classic marker-making station, top to bottom:
//! menu bar → chart (pieces still to place) → data zone → marker zone, with the function
//! column on the right and a status line at the bottom.

use crate::glyph::{self, Glyph};
use crate::theme;
use crate::words::{tr, tr_lines};
use domino::aama;
use modaros::lang::{self, Lang};
use domino::diamino;
use domino::dxf::{self, Units};
use domino::export;
use domino::geom::{self, BBox, Pt};
use domino::model::{Background, BlockShape, FabricType, Marker, Motif, RotationRule};
use domino::pattern;
use domino::plx;
use domino::nest::{self, NestOptions, NestReport, Order};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Event, FontId, Key, Layout, Mesh, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Vec2, ViewportCommand,
};
use eframe::egui::containers::menu::MenuButton;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

const PALETTE: [Color32; 8] = [
    Color32::from_rgb(98, 170, 255),
    Color32::from_rgb(64, 214, 180),
    Color32::from_rgb(255, 184, 92),
    Color32::from_rgb(184, 140, 255),
    Color32::from_rgb(140, 214, 96),
    Color32::from_rgb(255, 128, 176),
    Color32::from_rgb(92, 220, 240),
    Color32::from_rgb(230, 214, 100),
];
const PROBLEM: Color32 = Color32::from_rgb(255, 72, 72);
const UNDO_LIMIT: usize = 100;
/// Moves remembered per piece for "previous position" (Num 1).
const HISTORY_LIMIT: usize = 16;
const TILE: Vec2 = Vec2::new(92.0, 80.0);
/// Space between function-column buttons, and between their groups.
const TOOL_GAP: f32 = 3.0;
const TOOL_GROUP: f32 = 8.0;

/// CCW outline points and triangle indices into them.
type Triangulated = (Vec<Pt>, Vec<[usize; 3]>);
/// Position, quarter turns, mirrored, fine rotation.
type Pose = (Option<Pt>, u8, bool, f64);

struct View {
    /// Screen offset of world (0, 0) from the canvas corner, in points.
    offset: Vec2,
    /// Points per millimetre.
    scale: f32,
}

enum Pending {
    None,
    New,
    Open,
    Import,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Spacing {
    /// Pieces are packed until they touch.
    Contact,
    /// Pieces keep the marker's gap from each other.
    Gap,
}

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Finish,
    Renest,
    Optimize,
}

struct Bar {
    horizontal: bool,
    at: f64,
}

struct Prefs {
    fine_step: f64,
    show_labels: bool,
    show_grain: bool,
    show_end_bar: bool,
    piece_alpha: f32,
    optimize_secs: u32,
}

/// Settings of the tool dialogs (kept between uses).
struct Dialogs {
    slicing: bool,
    slice_vertical: bool,
    slice_at: f64,
    slice_amount: f64,
    cut: bool,
    cut_across: bool,
    cut_at_pct: f64,
    cut_seam: f64,
    fuse: bool,
    fuse_shape: BlockShape,
    fuse_margin: f64,
    fuse_shrink_x: f64,
    fuse_shrink_y: f64,
    fuse_replace: bool,
    analogy: bool,
    analogy_from: String,
    analogy_to: String,
    analogy_width: f64,
    motif: bool,
    motif_edit: Motif,
    background: bool,
    bg_edit: Background,
    add_marker_turn: bool,
}

impl Default for Dialogs {
    fn default() -> Self {
        Dialogs {
            slicing: false,
            slice_vertical: true,
            slice_at: 0.0,
            slice_amount: 50.0,
            cut: false,
            cut_across: true,
            cut_at_pct: 50.0,
            cut_seam: 10.0,
            fuse: false,
            fuse_shape: BlockShape::Rectangle,
            fuse_margin: 10.0,
            fuse_shrink_x: 0.0,
            fuse_shrink_y: 0.0,
            fuse_replace: true,
            analogy: false,
            analogy_from: String::new(),
            analogy_to: String::new(),
            analogy_width: 1500.0,
            motif: false,
            motif_edit: Motif { repeat_x: 50.0, repeat_y: 0.0, origin: Pt::new(0.0, 0.0), tolerance: 1.0 },
            background: false,
            bg_edit: Background { path: String::new(), tile_w: 100.0, tile_h: 100.0, origin: Pt::new(0.0, 0.0), opacity: 0.8 },
            add_marker_turn: false,
        }
    }
}

#[derive(Default)]
struct Windows {
    generalities: bool,
    pieces: bool,
    overlaps: bool,
    info: bool,
    prefs: bool,
    print: bool,
    help: bool,
    about: bool,
}

pub struct App {
    marker: Marker,
    file: Option<PathBuf>,
    dirty: bool,
    undo: Vec<Marker>,
    redo: Vec<Marker>,
    selected: Option<usize>,
    /// Copy picked from the chart; follows the mouse until dropped.
    held: Option<usize>,
    /// Copy being dragged on the marker, with the grab offset in mm.
    drag: Option<(usize, Pt)>,
    view: View,
    fit_pending: bool,
    /// What a fit shows: the fabric width filling the marker zone, as in Diamino, or the whole marker.
    fit_full_width: bool,
    /// Zone size, fabric width and view of the last fit. While the view is still that one, a new
    /// window size or fabric width fits it again.
    fitted: Option<(Vec2, f64, Vec2, f32)>,
    import_units: Units,
    nest_opts: NestOptions,
    nesting: Option<(Job, mpsc::Receiver<(Marker, NestReport)>)>,
    status: String,
    tri_cache: Vec<Option<Triangulated>>,
    pending: Pending,
    allow_close: bool,
    pub updates: updater::Updater,
    /// An opened pattern whose sizes and pieces are being chosen, and whether they are added to this marker.
    setup: Option<(pattern::Setup, bool)>,
    title: String,
    history: HashMap<usize, Vec<Pose>>,
    last_rejected: Option<(usize, Pose)>,
    /// Piece and pose of every copy when the marker was last opened or saved.
    saved: Vec<(usize, Pose)>,
    spacing: Spacing,
    auto_lowering: bool,
    align_step: u8,
    bars: Vec<Bar>,
    zero_armed: Option<f64>,
    chart_page: usize,
    chart_pages: usize,
    chart_group: Option<String>,
    zoom_mode: bool,
    zoom_start: Option<Pos2>,
    pointer_world: Option<Pt>,
    ctx_target: Option<usize>,
    prefs: Prefs,
    win: Windows,
    marker_rect: Rect,
    shot_requested: bool,
    /// Extra pieces selected with Shift+click (for marriage).
    also: Vec<usize>,
    /// F10 / F11: place the mirrored mate next to a left/right piece automatically.
    pairing: bool,
    /// Snap motif pieces onto the stripe repeat after moving them.
    motif_snap: bool,
    bg_tex: Option<(String, egui::TextureHandle)>,
    bg_error: Option<String>,
    dlg: Dialogs,
}

impl App {
    pub fn new(open: Option<PathBuf>) -> Self {
        let mut app = App {
            marker: Marker::default(),
            file: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            selected: None,
            held: None,
            drag: None,
            view: View { offset: Vec2::new(40.0, 40.0), scale: 0.3 },
            fit_pending: true,
            fit_full_width: true,
            fitted: None,
            import_units: Units::Auto,
            nest_opts: NestOptions::default(),
            nesting: None,
            status: "Ready. File > Import pieces to start a marker.".into(),
            tri_cache: Vec::new(),
            pending: Pending::None,
            allow_close: false,
            updates: updater::Updater::new("domino.exe").in_words(tr),
            setup: None,
            title: String::new(),
            history: HashMap::new(),
            last_rejected: None,
            saved: Vec::new(),
            spacing: Spacing::Gap,
            auto_lowering: true,
            align_step: 0,
            bars: Vec::new(),
            zero_armed: None,
            chart_page: 0,
            chart_pages: 1,
            chart_group: None,
            zoom_mode: false,
            zoom_start: None,
            pointer_world: None,
            ctx_target: None,
            prefs: Prefs { fine_step: 0.5, show_labels: true, show_grain: true, show_end_bar: true, piece_alpha: 0.85, optimize_secs: 8 },
            win: Windows::default(),
            marker_rect: Rect::NOTHING,
            shot_requested: false,
            also: Vec::new(),
            pairing: false,
            motif_snap: true,
            bg_tex: None,
            bg_error: None,
            dlg: Dialogs::default(),
        };
        if let Some(p) = open {
            app.open_from(&p);
        }
        app
    }

    // ---------- undo and per-piece history ----------

    fn checkpoint(&mut self) {
        self.undo.push(self.marker.clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    fn pose(&self, i: usize) -> Pose {
        let x = &self.marker.instances[i];
        (x.pos, x.rot, x.flipped, x.tilt)
    }

    fn set_pose(&mut self, i: usize, p: Pose) {
        let x = &mut self.marker.instances[i];
        (x.pos, x.rot, x.flipped, x.tilt) = p;
    }

    /// Checkpoint for undo and remember the piece's pose for "previous position".
    fn edit_piece(&mut self, i: usize) {
        self.checkpoint();
        let p = self.pose(i);
        let h = self.history.entry(i).or_default();
        h.push(p);
        if h.len() > HISTORY_LIMIT {
            h.remove(0);
        }
    }

    fn reset_interaction(&mut self) {
        self.selected = None;
        self.also.clear();
        self.held = None;
        self.drag = None;
        self.tri_cache.clear();
        self.history.clear();
        self.last_rejected = None;
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.marker, prev));
            self.reset_interaction();
            self.dirty = true;
            self.status = "Undone.".into();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.marker, next));
            self.reset_interaction();
            self.dirty = true;
            self.status = "Redone.".into();
        }
    }

    // ---------- documents ----------

    fn set_marker(&mut self, m: Marker, file: Option<PathBuf>) {
        self.marker = m;
        self.remember_saved();
        self.file = file;
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        self.reset_interaction();
        self.bars.clear();
        self.chart_page = 0;
        self.chart_group = None;
        self.fit_full_width = true;
        self.fit_pending = true;
    }

    fn remember_saved(&mut self) {
        self.saved = (0..self.marker.instances.len()).map(|i| (self.marker.instances[i].def, self.pose(i))).collect();
    }

    /// Whether "as last saved" means anything: something was placed, and the copies are still the same ones.
    fn can_restore_saved(&self) -> bool {
        self.saved.iter().any(|(_, p)| p.0.is_some())
            && self.saved.len() == self.marker.instances.len()
            && self.saved.iter().zip(&self.marker.instances).all(|((d, _), x)| *d == x.def)
    }

    /// Puts every piece back where it was when the marker was last opened or saved.
    fn restore_saved(&mut self) {
        if !self.can_restore_saved() {
            return;
        }
        self.checkpoint();
        for i in 0..self.saved.len() {
            self.set_pose(i, self.saved[i].1);
        }
        self.selected = None;
        self.held = None;
        self.history.clear();
        self.status = "Pieces put back as last saved. Ctrl+Z undoes it.".into();
    }

    fn new_marker(&mut self) {
        let m = &self.marker;
        let fresh = Marker { fabric_width: m.fabric_width, gap: m.gap, rotation: m.rotation, allow_flip: m.allow_flip, ..Default::default() };
        self.set_marker(fresh, None);
        self.status = "New marker.".into();
    }

    /// An empty marker on the same cloth as this one.
    fn empty_marker(&self) -> Marker {
        let m = &self.marker;
        Marker { fabric_width: m.fabric_width, gap: m.gap, rotation: m.rotation, allow_flip: m.allow_flip, fabric: m.fabric, ..Default::default() }
    }

    fn import_dialog(&mut self, add: bool) {
        let picked = rfd::FileDialog::new()
            .add_filter(tr("Patterns (.mdro, .mdl, .dxf)"), &["mdro", "mdl", "dxf"])
            .add_filter(tr("Modaros pattern"), &["mdro"])
            .add_filter(tr("Modaris model"), &["mdl"])
            .add_filter(tr("DXF-AAMA / DXF pattern"), &["dxf"])
            .set_title(tr("Import pieces"))
            .pick_file();
        if let Some(p) = picked {
            self.import_from(&p, add);
        }
    }

    /// Opens a pattern and asks which sizes and pieces to take.
    fn open_pattern(&mut self, path: &Path, add: bool) {
        match pattern::open(path) {
            Ok(s) => self.setup = Some((s, add)),
            Err(e) => {
                self.status = e.clone();
                error_box("Not opened", &e);
            }
        }
    }

    /// The window with the choices for an opened pattern.
    fn setup_window(&mut self, ctx: &egui::Context) {
        let Some((mut s, add)) = self.setup.take() else { return };
        let (mut ok, mut no) = (false, false);
        egui::Window::new(tr(&format!("Pieces from {}", s.name))).id(egui::Id::new("setup")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            for w in &s.warnings {
                ui.colored_label(ui.visuals().warn_fg_color, tr(w));
            }
            let most = (ctx.content_rect().height() * 0.55).max(160.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.strong(tr("Garments in each size"));
                    egui::ScrollArea::vertical().id_salt("sizes").max_height(most).show(ui, |ui| {
                        egui::Grid::new("sizes").num_columns(2).striped(true).show(ui, |ui| {
                            for z in &mut s.sizes {
                                ui.label(if z.name.is_empty() { tr("One size") } else { z.name.clone() });
                                ui.add(egui::DragValue::new(&mut z.garments).range(0..=999));
                                ui.end_row();
                            }
                        });
                    });
                });
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    if s.fabrics.len() > 1 {
                        ui.horizontal(|ui| {
                            ui.strong(tr("Cloth"));
                            for f in &s.fabrics {
                                ui.selectable_value(&mut s.fabric, f.clone(), if f.is_empty() { tr("none") } else { f.clone() });
                            }
                        });
                    }
                    ui.strong(tr("Pieces for one garment"));
                    egui::ScrollArea::vertical().id_salt("pieces").max_height(most).show(ui, |ui| {
                        egui::Grid::new("pieces").num_columns(3).striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
                            ui.weak(tr("Piece"));
                            ui.weak(tr("Single"));
                            ui.weak(tr("Left + right"));
                            ui.end_row();
                            for q in s.pieces.iter_mut().filter(|q| q.fabric == s.fabric) {
                                ui.label(&q.name);
                                ui.add(egui::DragValue::new(&mut q.single).range(0..=99));
                                ui.add(egui::DragValue::new(&mut q.pairs).range(0..=99));
                                ui.end_row();
                            }
                        });
                    });
                });
            });
            ui.separator();
            let n = s.copies();
            ui.horizontal(|ui| {
                ok = ui.add_enabled(n > 0, egui::Button::new(tr(&format!("Take {n} pieces")))).clicked();
                no = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if ok {
            let mut m = if add { self.marker.clone() } else { self.empty_marker() };
            match s.add_to(&mut m) {
                Ok(n) => {
                    if add {
                        self.checkpoint();
                        self.marker = m;
                    } else {
                        m.name = s.name.clone();
                        self.set_marker(m, None);
                    }
                    self.dirty = true;
                    self.tri_cache.clear();
                    self.fit_pending = true;
                    self.status = format!("{n} pieces from {} are ready to place. F9 places them.", s.name);
                    return;
                }
                Err(e) => error_box("Not possible", &e),
            }
        }
        if !no {
            self.setup = Some((s, add));
        }
    }

    fn import_from(&mut self, path: &Path, add: bool) {
        if pattern::is_pattern(path) {
            return self.open_pattern(path, add);
        }
        match dxf::import_file(path, self.import_units) {
            Ok(r) => {
                if add {
                    self.checkpoint();
                } else {
                    self.new_marker();
                    self.marker.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    self.dirty = true;
                }
                let n = r.pieces.len();
                self.marker.add_pieces(&r.pieces);
                self.tri_cache.clear();
                self.fit_pending = true;
                let mut msg = format!("Imported {n} pieces ({} copies) from {} — units: {}.", self.marker.instances.len(), file_name(path), r.units_used.label());
                for w in r.warnings {
                    msg.push(' ');
                    msg.push_str(&w);
                }
                self.status = msg;
            }
            Err(e) => {
                self.status = format!("Import failed: {e}");
                error_box("Import failed", &e.to_string());
            }
        }
    }

    fn open_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter(tr("Markers (Domino .dfm, AAMA .dxf)"), &["dfm", "dxf", "DXF"])
            .add_filter(tr("Domino marker"), &["dfm"])
            .add_filter(tr("AAMA / ASTM DXF marker"), &["dxf", "DXF"])
            .set_title(tr("Open marker"))
            .pick_file();
        if let Some(p) = picked {
            self.open_from(&p);
        }
    }

    fn open_from(&mut self, path: &Path) {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("plx")) {
            return self.open_plx(path, false);
        }
        if pattern::is_pattern(path) {
            return self.open_pattern(path, false);
        }
        let is_dxf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf"));
        if is_dxf {
            return self.open_aama(path);
        }
        let result = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| Marker::from_json(&s));
        match result {
            Ok(m) => {
                self.set_marker(m, Some(path.to_path_buf()));
                self.status = format!("Opened {}.", file_name(path));
            }
            Err(e) => {
                self.status = format!("Open failed: {e}");
                error_box("Open failed", &e);
            }
        }
    }

    /// Opens a DXF: an AAMA marker (pieces placed with INSERT) opens as a marker,
    /// a plain pattern file imports its pieces into the chart.
    fn open_aama(&mut self, path: &Path) {
        let doc = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| dxf::parse(&dxf::decode(&b)).map_err(|e| e.to_string()));
        let doc = match doc {
            Ok(d) => d,
            Err(e) => return error_box("Open failed", &e),
        };
        match aama::import_marker(&doc, self.import_units) {
            Ok(Some((mut m, warnings))) => {
                if m.name == Marker::default().name {
                    m.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                }
                self.set_marker(m, None);
                self.status = format!(
                    "Opened AAMA marker {}: {} of {} copies placed, {:.3} m. Save keeps it as a Domino .dfm. {}",
                    file_name(path),
                    self.marker.placed_count(),
                    self.marker.instances.len(),
                    self.marker.length() / 1000.0,
                    warnings.join(" ")
                );
            }
            Ok(None) => self.import_from(path, false),
            Err(e) => error_box("Open failed", &e.to_string()),
        }
    }

    /// Returns true when the marker was saved.
    fn save(&mut self, save_as: bool) -> bool {
        let path = match (&self.file, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter(tr("Domino marker"), &["dfm"])
                .set_file_name(format!("{}.dfm", safe_name(&self.marker.name)))
                .set_title(tr("Save marker"))
                .save_file(),
        };
        let Some(path) = path else { return false };
        match std::fs::write(&path, self.marker.to_json()) {
            Ok(()) => {
                let unplaced = self.marker.instances.len() - self.marker.placed_count();
                let overlaps = self.marker.problems().iter().filter(|b| **b).count();
                self.status = format!(
                    "Saved {} — length {:.3} m, efficiency {:.2} %, {unplaced} not placed, {overlaps} overlapping.",
                    file_name(&path),
                    self.marker.length() / 1000.0,
                    self.marker.efficiency()
                );
                self.file = Some(path);
                self.dirty = false;
                self.remember_saved();
                true
            }
            Err(e) => {
                error_box("Save failed", &e.to_string());
                false
            }
        }
    }

    fn export(&mut self, kind: &str) {
        let pieces_only = |m: &Marker| {
            let mut c = m.clone();
            for i in &mut c.instances {
                i.pos = None;
            }
            aama::export_marker(&c)
        };
        let (filter, ext, content, needs_placed) = match kind {
            "aama" => ("AAMA / ASTM DXF marker", "dxf", aama::export_marker(&self.marker), true),
            "aama_pieces" => ("AAMA / ASTM DXF pattern", "dxf", pieces_only(&self.marker), false),
            "plt" => ("HP-GL plot file", "plt", export::to_hpgl(&self.marker), true),
            "dxf" => ("Plain DXF (mm)", "dxf", export::to_dxf(&self.marker), true),
            _ => ("Text", "txt", export::summary(&self.marker), false),
        };
        if needs_placed && self.marker.placed_count() == 0 {
            self.status = "Nothing to export: no pieces on the marker yet.".into();
            return;
        }
        if self.marker.pieces.is_empty() {
            self.status = "Nothing to export: import pieces first.".into();
            return;
        }
        let suffix = if kind == "aama_pieces" { "-pieces" } else { "" };
        let path = rfd::FileDialog::new()
            .add_filter(filter, &[ext])
            .set_file_name(format!("{}{suffix}.{ext}", safe_name(&self.marker.name)))
            .set_title(tr("Export"))
            .save_file();
        if let Some(p) = path {
            match std::fs::write(&p, content) {
                Ok(()) => self.status = format!("Exported {}.", file_name(&p)),
                Err(e) => error_box("Export failed", &e.to_string()),
            }
        }
    }

    fn save_png(&mut self, image: &egui::ColorImage, ppp: f32) {
        let img = image.region(&self.marker_rect, Some(ppp));
        let [w, h] = img.size;
        if w == 0 || h == 0 {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("PNG image"), &["png"])
            .set_file_name(format!("{}.png", safe_name(&self.marker.name)))
            .set_title(tr("Save marker image"))
            .save_file()
        else {
            return;
        };
        let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
        let result = std::fs::File::create(&path).map_err(|e| e.to_string()).and_then(|f| {
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().map_err(|e| e.to_string())?;
            wr.write_image_data(&rgba).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => self.status = format!("Saved marker image {}.", file_name(&path)),
            Err(e) => error_box("Image not saved", &e),
        }
    }

    // ---------- automatic placement ----------

    fn start_job(&mut self, job: Job) {
        if self.nesting.is_some() || self.marker.instances.is_empty() {
            return;
        }
        let mut m = self.marker.clone();
        let opts = NestOptions { keep_placed: job == Job::Finish, ..self.nest_opts };
        let budget = self.prefs.optimize_secs as u128 * 1000;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = match job {
                Job::Optimize => nest::optimize(&mut m, NestOptions { keep_placed: false, ..opts }, budget),
                _ => nest::auto_nest(&mut m, opts),
            };
            let _ = tx.send((m, r));
        });
        self.nesting = Some((job, rx));
        self.held = None;
        self.drag = None;
        self.status = match job {
            Job::Optimize => format!("Optimizing (up to {} s)…", self.prefs.optimize_secs),
            _ => "Automatic finishing…".into(),
        };
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some((job, rx)) = &self.nesting else { return };
        let job = *job;
        match rx.try_recv() {
            Ok((m, r)) => {
                self.nesting = None;
                let before = self.marker.length();
                self.checkpoint();
                self.marker = m;
                self.history.clear();
                self.selected = None;
                self.fit_pending = true;
                let what = if job == Job::Optimize { "Optimizer" } else { "Automatic finishing" };
                let gain = if job == Job::Optimize && before > 0.0 { format!(" (was {:.3} m)", before / 1000.0) } else { String::new() };
                self.status = format!(
                    "{what}: {} placed in {:.1} s. Length {:.3} m{gain}, efficiency {:.2} %.{}",
                    r.placed,
                    r.millis as f64 / 1000.0,
                    self.marker.length() / 1000.0,
                    self.marker.efficiency(),
                    if r.not_placed.is_empty() { String::new() } else { format!(" {} copies are wider than the fabric and stay in the chart.", r.not_placed.len()) }
                );
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.nesting = None;
                self.status = "Automatic placement stopped unexpectedly.".into();
            }
        }
    }

    fn shaker(&mut self) {
        self.shake("Shaker", &|_, _| true);
    }

    fn shake(&mut self, what: &str, pick: &dyn Fn(usize, &BBox) -> bool) {
        if self.marker.placed_count() == 0 {
            return;
        }
        let before = self.marker.length();
        self.checkpoint();
        let moves = nest::compact_where(&mut self.marker, 4, pick);
        self.history.clear();
        self.status = format!("{what}: {moves} moves, length {:.3} m to {:.3} m.", before / 1000.0, self.marker.length() / 1000.0);
    }

    /// Shaker by zone: the pieces between two vertical work bars, or past the only one.
    fn shaker_zone(&mut self) {
        let mut xs: Vec<f64> = self.bars.iter().filter(|b| !b.horizontal).map(|b| b.at).collect();
        xs.sort_by(f64::total_cmp);
        let Some(&from) = xs.first() else {
            self.status = "Shaker by zone: add a vertical work bar first (V). Pieces past it are compacted; add two to work between them.".into();
            return;
        };
        let to = if xs.len() > 1 { xs[xs.len() - 1] } else { f64::MAX };
        self.shake("Shaker by zone", &|_, b| b.min.x >= from - 0.05 && b.max.x <= to + 0.05);
    }

    fn shaker_selected(&mut self) {
        let mut set = self.also.clone();
        set.extend(self.selected);
        self.shake("Shaker, selected pieces", &|i, _| set.contains(&i));
    }

    // ---------- piece operations ----------

    fn target(&self) -> Option<usize> {
        self.held.or(self.selected)
    }

    fn label(&self, i: usize) -> String {
        let inst = &self.marker.instances[i];
        let d = &self.marker.pieces[inst.def];
        let mut s = d.name.clone();
        if !d.size.is_empty() {
            s.push(' ');
            s.push_str(&d.size);
        }
        if inst.flipped {
            s.push_str(" (R)");
        }
        s
    }

    fn gap(&self) -> f64 {
        match self.spacing {
            Spacing::Contact => 0.0,
            Spacing::Gap => self.marker.gap,
        }
    }

    /// Changes orientation, keeping the piece centred where it was.
    fn reorient(&mut self, i: usize, rot: u8, flipped: bool, tilt: f64) {
        if self.marker.instances[i].pos.is_some() {
            self.edit_piece(i);
        }
        let old = BBox::of(&self.marker.shape(i));
        let inst = &mut self.marker.instances[i];
        (inst.rot, inst.flipped, inst.tilt) = (rot, flipped, tilt);
        if let Some(pos) = inst.pos {
            let c = Pt::new(pos.x + old.width() / 2.0, pos.y + old.height() / 2.0);
            let new = BBox::of(&self.marker.shape(i));
            self.marker.instances[i].pos = Some(Pt::new(c.x - new.width() / 2.0, c.y - new.height() / 2.0));
        }
    }

    fn rotate90(&mut self, i: usize) {
        let turns = self.marker.rotation.turns();
        if turns.len() < 2 {
            self.status = "Rotation is fixed for this marker (VariP/Rot.: Fixed).".into();
            return;
        }
        let x = &self.marker.instances[i];
        let idx = turns.iter().position(|&t| t == x.rot).unwrap_or(0);
        let (f, t) = (x.flipped, x.tilt);
        self.reorient(i, turns[(idx + 1) % turns.len()], f, t);
    }

    fn fine_rotate(&mut self, i: usize, sign: f64) {
        let x = &self.marker.instances[i];
        let tilt = (x.tilt + sign * self.prefs.fine_step).clamp(-45.0, 45.0);
        let (r, f) = (x.rot, x.flipped);
        self.reorient(i, r, f, tilt);
        self.status = format!("{}: fine rotation {:+.2}°.", self.label(i), tilt);
    }

    /// X: mirror across the length (top/bottom swap). Y: mirror across the width (left/right swap).
    fn symmetry(&mut self, i: usize, y_axis: bool) {
        if !self.marker.allow_flip {
            self.status = "Symmetry is off for this marker. Tick 'Mirror' in the data zone (fabric with no right/wrong side).".into();
            return;
        }
        let x = &self.marker.instances[i];
        let rot = if y_axis { (x.rot + 2) % 4 } else { x.rot };
        let (f, t) = (!x.flipped, -x.tilt);
        self.reorient(i, rot, f, t);
    }

    fn reject(&mut self, i: usize) {
        if self.held == Some(i) {
            self.held = None;
            return;
        }
        if self.marker.instances[i].pos.is_some() {
            let pose = self.pose(i);
            self.edit_piece(i);
            self.marker.divorce(i);
            self.marker.instances[i].pos = None;
            self.last_rejected = Some((i, pose));
            self.selected = None;
            self.status = format!("{} returned to the chart. 0 then 1 puts it back.", self.label(i));
        }
    }

    fn reject_all(&mut self) {
        if self.marker.placed_count() == 0 {
            return;
        }
        self.checkpoint();
        for x in &mut self.marker.instances {
            x.pos = None;
        }
        self.selected = None;
        self.history.clear();
        self.status = "All pieces returned to the chart.".into();
    }

    /// Rejects the placed pieces of the chart group shown (all pieces when the group is "All").
    fn reject_group(&mut self) {
        let Some(g) = self.chart_group.clone() else { return self.reject_all() };
        let hit: Vec<usize> = (0..self.marker.instances.len())
            .filter(|&i| {
                let x = &self.marker.instances[i];
                let d = &self.marker.pieces[x.def];
                x.pos.is_some() && (d.size == g || d.group == g)
            })
            .collect();
        if hit.is_empty() {
            self.status = format!("No placed pieces in {}.", self.group_name(&Some(g)));
            return;
        }
        self.checkpoint();
        for &i in &hit {
            self.marker.divorce(i);
            self.marker.instances[i].pos = None;
        }
        self.selected = None;
        self.history.clear();
        self.status = format!("{}: {} pieces returned to the chart.", self.group_name(&Some(g)), hit.len());
    }

    /// Shows a work bar in the middle of the view, or removes the bars in that direction.
    fn toggle_bar(&mut self, horizontal: bool) {
        if self.bars.iter().any(|b| b.horizontal == horizontal) {
            self.bars.retain(|b| b.horizontal != horizontal);
            return;
        }
        let c = (self.marker_rect.size() / 2.0 - self.view.offset) / self.view.scale;
        let at = if horizontal { (c.y as f64).clamp(0.0, self.marker.fabric_width) } else { (c.x as f64).max(0.0) };
        self.bars.push(Bar { horizontal, at });
        self.status = "Work bar added. Click the button again to remove it, or press H / V to add one at the mouse.".into();
    }

    /// Zooms about the middle of the marker zone.
    fn zoom_by(&mut self, k: f32) {
        let c = self.marker_rect.size() / 2.0;
        let world = (c - self.view.offset) / self.view.scale;
        self.view.scale = (self.view.scale * k).clamp(0.01, 20.0);
        self.view.offset = c - world * self.view.scale;
    }

    /// Opens Slicing, starting at the last work bar in that direction if there is one.
    fn open_slicing(&mut self, vertical: bool) {
        self.dlg.slice_vertical = vertical;
        self.dlg.slice_at = match self.bars.iter().rev().find(|b| b.horizontal != vertical) {
            Some(b) => b.at,
            None if vertical => self.marker.length() / 2.0,
            None => self.marker.fabric_width / 2.0,
        };
        self.dlg.slicing = true;
    }

    fn recover_last(&mut self) {
        let Some((i, pose)) = self.last_rejected.take() else { return };
        if i < self.marker.instances.len() && self.marker.instances[i].pos.is_none() {
            self.checkpoint();
            self.set_pose(i, pose);
            self.selected = Some(i);
            self.held = None;
            self.status = format!("{} put back.", self.label(i));
        }
    }

    fn previous_position(&mut self, i: usize) {
        let Some(p) = self.history.get_mut(&i).and_then(|h| h.pop()) else {
            self.status = "No earlier position remembered for this piece.".into();
            return;
        };
        self.checkpoint();
        self.set_pose(i, p);
        if p.0.is_none() {
            self.selected = None;
        }
        self.status = format!("{}: previous position restored.", self.label(i));
    }

    /// Moves copy `i` and everything married to it.
    fn move_group(&mut self, i: usize, d: Pt) {
        for j in self.marker.members(i) {
            self.marker.instances[j].pos = self.marker.instances[j].pos.map(|p| p + d);
        }
    }

    fn nudge(&mut self, i: usize, d: Pt) {
        if self.marker.instances[i].pos.is_some() {
            self.edit_piece(i);
            self.move_group(i, d);
        }
    }

    /// After a manual move: put a motif piece back on the stripe repeat.
    fn after_move(&mut self, i: usize) {
        let has_point = self.marker.pieces[self.marker.instances[i].def].motif_point.is_some();
        if self.motif_snap && self.marker.motif.is_some() && has_point && self.marker.instances[i].pos.is_some() && !self.marker.snap_to_motif(i) {
            self.status = format!("{}: no free spot on the motif repeat nearby.", self.label(i));
        }
    }

    /// Packs a piece in `dir` until it meets a neighbour or the fabric edge. Returns true if it moved.
    fn pack(&mut self, i: usize, dir: Pt, record: bool) -> bool {
        if self.marker.instances[i].pos.is_none() {
            return false;
        }
        let set = self.marker.members(i);
        match self.marker.slide_set(&set, dir, self.gap()) {
            Some(d) if d.dist(Pt::new(0.0, 0.0)) > 0.01 => {
                if record {
                    self.edit_piece(i);
                }
                self.move_group(i, d);
                if record {
                    self.after_move(i);
                }
                true
            }
            Some(_) => false,
            None => {
                self.status = "This piece overlaps another; move it to a free spot first.".into();
                false
            }
        }
    }

    /// Automatic lowering: towards the start of the marker, then the nearer fabric edge, then left again.
    fn lower(&mut self, i: usize) {
        let Some(s) = self.marker.placed_shape(i) else { return };
        let b = BBox::of(&s);
        let edge = if (b.min.y + b.max.y) / 2.0 < self.marker.fabric_width / 2.0 { Pt::new(0.0, -1.0) } else { Pt::new(0.0, 1.0) };
        for dir in [Pt::new(-1.0, 0.0), edge, Pt::new(-1.0, 0.0)] {
            self.pack(i, dir, false);
        }
    }

    /// F8: centre on the fabric, then against the far edge, then the near edge.
    fn align_fabric(&mut self, i: usize) {
        let Some(pos) = self.marker.instances[i].pos else { return };
        let h = BBox::of(&self.marker.shape(i)).height();
        let w = self.marker.fabric_width;
        let (y, what) = match self.align_step % 3 {
            0 => ((w - h) / 2.0, "centre"),
            1 => (w - h, "far edge"),
            _ => (0.0, "near edge"),
        };
        self.align_step = self.align_step.wrapping_add(1);
        self.edit_piece(i);
        self.marker.instances[i].pos = Some(Pt::new(pos.x, y));
        self.status = format!("{} aligned on the fabric {what} (F8 again for the next).", self.label(i));
    }

    /// F6: same horizontal line as the nearest piece; Shift+F6: same vertical line.
    fn align_neighbour(&mut self, i: usize, horizontal: bool) {
        let (Some(k), Some(pos)) = (self.marker.nearest(i), self.marker.instances[i].pos) else { return };
        let me = BBox::of(&self.marker.placed_shape(i).unwrap());
        let other = BBox::of(&self.marker.placed_shape(k).unwrap());
        self.edit_piece(i);
        let new = if horizontal {
            Pt::new(pos.x, pos.y + ((other.min.y + other.max.y) - (me.min.y + me.max.y)) / 2.0)
        } else {
            Pt::new(pos.x + ((other.min.x + other.max.x) - (me.min.x + me.max.x)) / 2.0, pos.y)
        };
        self.marker.instances[i].pos = Some(new);
        self.status = format!("{} aligned with {}.", self.label(i), self.label(k));
    }

    fn duplicate(&mut self, i: usize) {
        self.checkpoint();
        let n = self.marker.duplicate(i);
        let src = self.marker.instances[i].clone();
        let x = &mut self.marker.instances[n];
        (x.rot, x.tilt) = (src.rot, src.tilt);
        self.held = Some(n);
        self.selected = None;
        self.status = format!("Added one more {} (now {}). Click on the marker to place it.", self.label(n), self.marker.pieces[src.def].quantity);
    }

    fn complete_duplication(&mut self, i: usize) {
        let size = self.marker.pieces[self.marker.instances[i].def].size.clone();
        self.checkpoint();
        let n = self.marker.complete_duplication(&size);
        self.status = format!("Complete duplication: one more garment in size {}, {n} copies added to the chart.", if size.is_empty() { "-" } else { &size });
    }

    fn pick_next_copy(&mut self, def: usize) {
        match self.marker.instances.iter().position(|x| x.def == def && x.pos.is_none()) {
            Some(i) => {
                self.held = Some(i);
                self.selected = None;
                self.status = format!("Holding {}. Click on the marker to place it; Num 5 rotates, Num 7 puts it back.", self.label(i));
            }
            None => self.status = "All copies of this piece are on the marker.".into(),
        }
    }

    fn remaining(&self, def: usize) -> usize {
        self.marker.instances.iter().filter(|x| x.def == def && x.pos.is_none()).count()
    }

    /// "/": the next piece of the same size that still has copies in the chart.
    fn next_in_size(&mut self) {
        let n = self.marker.pieces.len();
        if n == 0 {
            return;
        }
        let cur = self.target().map(|i| self.marker.instances[i].def);
        let size = cur.map(|d| self.marker.pieces[d].size.clone());
        let start = cur.map(|d| d + 1).unwrap_or(0);
        for k in 0..n {
            let d = (start + k) % n;
            if size.as_ref().is_none_or(|s| *s == self.marker.pieces[d].size) && self.remaining(d) > 0 {
                return self.pick_next_copy(d);
            }
        }
        self.status = "No other piece of this size is left in the chart.".into();
    }

    /// "+" / "-": the identical piece in the next / previous size.
    fn other_size(&mut self, step: i32) {
        let Some(i) = self.target() else { return };
        let d = self.marker.instances[i].def;
        let sizes = self.marker.sizes();
        let Some(k) = sizes.iter().position(|s| *s == self.marker.pieces[d].size) else { return };
        let n = sizes.len() as i32;
        for s in 1..n {
            let want = &sizes[((k as i32 + step * s).rem_euclid(n)) as usize];
            let name = &self.marker.pieces[d].name;
            if let Some(nd) = (0..self.marker.pieces.len()).find(|&x| self.marker.pieces[x].name == *name && self.marker.pieces[x].size == *want && self.remaining(x) > 0) {
                return self.pick_next_copy(nd);
            }
        }
        self.status = "That piece has no copies left in another size.".into();
    }

    /// Drops the held piece centred on `p`. Refuses overlaps unless forced (0 then Enter).
    fn drop_held(&mut self, p: Pt, force: bool) {
        let Some(i) = self.held else { return };
        let bb = BBox::of(&self.marker.shape(i));
        let at = Pt::new(p.x - bb.width() / 2.0, p.y - bb.height() / 2.0);
        if !force && self.marker.collides_at(i, at) {
            self.status = "That spot overlaps another piece or the fabric edge. Choose a free spot, or press 0 then Enter to force it.".into();
            return;
        }
        self.edit_piece(i);
        self.marker.instances[i].pos = Some(at);
        if self.auto_lowering && !force {
            self.lower(i);
        }
        if !force {
            self.after_move(i);
        }
        self.held = None;
        self.selected = Some(i);
        let def = self.marker.instances[i].def;
        self.status = format!("Placed {}{}.", self.label(i), if force { " (forced — overlaps are shown in red)" } else { "" });
        if self.pairing && !force {
            self.place_mate(i);
        }
        if self.remaining(def) > 0 {
            self.pick_next_copy(def);
        }
    }

    /// Pairing: puts the mirrored mate of a left/right piece right after it.
    fn place_mate(&mut self, i: usize) {
        let x = self.marker.instances[i].clone();
        let Some(mate) = (0..self.marker.instances.len()).find(|&j| {
            let y = &self.marker.instances[j];
            j != i && y.def == x.def && y.pos.is_none() && y.flipped != x.flipped
        }) else {
            return;
        };
        let Some(s) = self.marker.placed_shape(i) else { return };
        let b = BBox::of(&s);
        let m = &mut self.marker.instances[mate];
        (m.rot, m.tilt) = (x.rot, -x.tilt);
        let mh = BBox::of(&self.marker.shape(mate));
        let gap = self.gap();
        for at in [Pt::new(b.max.x + gap, b.min.y), Pt::new(b.min.x, b.max.y + gap), Pt::new(b.min.x, b.min.y - mh.height() - gap)] {
            if !self.marker.collides_at(mate, at) {
                self.marker.instances[mate].pos = Some(at);
                if self.auto_lowering {
                    self.lower(mate);
                }
                self.after_move(mate);
                self.status = format!("Placed {} with its pair.", self.label(i));
                return;
            }
        }
        self.status = format!("Placed {}; no room right next to it for its pair.", self.label(i));
    }

    /// F5: marries the selected pieces, or separates a married piece selected alone.
    fn marriage(&mut self) {
        let Some(i) = self.selected.filter(|&i| self.marker.instances[i].pos.is_some()) else {
            self.status = "Marriage: select a piece, Shift+click the others, then press F5.".into();
            return;
        };
        let mut set = vec![i];
        set.extend(self.also.iter().copied().filter(|&j| j != i && self.marker.instances.get(j).is_some_and(|x| x.pos.is_some())));
        self.checkpoint();
        if set.len() == 1 {
            if self.marker.instances[i].married.is_some() {
                self.marker.divorce(i);
                self.status = format!("{} is no longer married.", self.label(i));
            } else {
                self.status = "Marriage: Shift+click the pieces to join, then press F5.".into();
            }
        } else {
            self.marker.marry(&set);
            self.status = format!("{} pieces married: they now move together. F5 on one of them alone separates them.", self.marker.members(i).len());
        }
        self.also.clear();
    }

    // ---------- drawing helpers ----------

    fn tris(&mut self, def: usize) -> Triangulated {
        if self.tri_cache.len() != self.marker.pieces.len() {
            self.tri_cache = vec![None; self.marker.pieces.len()];
        }
        if self.tri_cache[def].is_none() {
            let outline = &self.marker.pieces[def].outline;
            self.tri_cache[def] = Some((geom::ccw_points(outline), geom::triangulate(outline)));
        }
        self.tri_cache[def].clone().unwrap()
    }

    fn size_color(&self, def: usize) -> Color32 {
        let sizes = self.marker.sizes();
        let k = sizes.iter().position(|s| *s == self.marker.pieces[def].size).unwrap_or(0);
        PALETTE[k % PALETTE.len()]
    }

    /// Draws copy `i` (in its current orientation) with `map` from mm to screen.
    #[allow(clippy::too_many_arguments)]
    fn paint_piece(&mut self, painter: &egui::Painter, i: usize, at: Pt, map: &dyn Fn(Pt) -> Pos2, fill: Color32, stroke: Stroke, labels: bool, font: f32) {
        let inst = self.marker.instances[i].clone();
        let (pts, tris) = self.tris(inst.def);
        let shape: Vec<Pt> = geom::translate(&geom::orient_tilt(&pts, inst.rot, inst.flipped, inst.tilt), at);
        let screen: Vec<Pos2> = shape.iter().map(|&p| map(p)).collect();
        let mut mesh = Mesh::default();
        for &p in &screen {
            mesh.colored_vertex(p, fill);
        }
        for t in &tris {
            mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
        }
        painter.add(Shape::mesh(mesh));
        painter.extend(outline_shapes(&screen, stroke));

        let def = &self.marker.pieces[inst.def];
        if let (Some([a, b]), true) = (def.grain, self.prefs.show_grain) {
            let tf = |p| map(geom::orient_point_tilt(p, &def.outline, inst.rot, inst.flipped, inst.tilt) + at);
            let (sa, sb) = (tf(a), tf(b));
            let gs = Stroke::new(1.0, Color32::from_black_alpha(170));
            painter.line_segment([sa, sb], gs);
            let dir = (sb - sa).normalized() * 6.0;
            for (end, d) in [(sb, dir), (sa, -dir)] {
                painter.line_segment([end, end - d + d.rot90() * 0.6], gs);
                painter.line_segment([end, end - d - d.rot90() * 0.6], gs);
            }
        }
        if labels && self.prefs.show_labels && font >= 7.0 {
            let bb = BBox::of(&shape);
            let c = map(Pt::new((bb.min.x + bb.max.x) / 2.0, (bb.min.y + bb.max.y) / 2.0));
            // Just below the centre so the name does not sit on the grain line.
            painter.text(c + Vec2::new(0.0, font * 0.85), Align2::CENTER_CENTER, self.label(i), FontId::proportional(font), Color32::from_black_alpha(230));
        }
    }

    /// Fits the view when asked to, or when the zone or the fabric changed size and the user has not
    /// zoomed or moved the view since the last fit.
    fn update_fit(&mut self, rect: Rect) {
        let fw = self.marker.fabric_width;
        let outdated = self.fitted.is_some_and(|(size, w, offset, scale)| {
            (size != rect.size() || w != fw) && offset == self.view.offset && scale == self.view.scale
        });
        if !self.fit_pending && !outdated {
            return;
        }
        self.fit_pending = false;
        // Room above for the ruler, below for the length label and bars, right for the label.
        let (left, right, top, bottom) = (36.0, 96.0, 34.0, 44.0);
        let (w, h) = (self.marker.length().max(1000.0) as f32, fw as f32);
        let room = rect.height() - top - bottom;
        let mut scale = room / h;
        if !self.fit_full_width {
            scale = scale.min((rect.width() - left - right) / w);
        }
        self.view.scale = scale.clamp(0.01, 20.0);
        self.view.offset = Vec2::new(left, top + (room - h * self.view.scale) / 2.0);
        self.fitted = Some((rect.size(), fw, self.view.offset, self.view.scale));
    }

    fn show_whole_marker(&mut self) {
        self.zoom_mode = false;
        self.fit_full_width = false;
        self.fit_pending = true;
    }

    fn show_full_width(&mut self) {
        self.zoom_mode = false;
        self.fit_full_width = true;
        self.fit_pending = true;
    }

    // ---------- panels ----------

    fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").frame(theme::panel().inner_margin(egui::Margin::symmetric(6, 3))).show_separator_line(false).show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(RichText::new(tr("✂ Domino")).strong().color(theme::ACCENT));
                ui.add_space(6.0);
                let info_w = 30.0;
                let w = ((ui.available_width() - info_w - 6.0 * 3.0) / 5.0).max(60.0);
                let item = |label: &'static str| egui::Button::new(tr(label)).min_size(Vec2::new(w, 24.0)).frame_when_inactive(true);
                MenuButton::from_button(item("File")).ui(ui, |ui| self.file_menu(ui, ctx));
                MenuButton::from_button(item("Edit")).ui(ui, |ui| self.edit_menu(ui));
                MenuButton::from_button(item("Display")).ui(ui, |ui| self.display_menu(ui));
                MenuButton::from_button(item("Tools")).ui(ui, |ui| self.tools_menu(ui));
                MenuButton::from_button(item("Motif tools")).ui(ui, |ui| self.motif_menu(ui));
                MenuButton::from_button(egui::Button::new(RichText::new(tr("ℹ")).color(theme::ACCENT)).min_size(Vec2::new(info_w, 24.0)).frame_when_inactive(true)).ui(ui, |ui| {
                    if ui.button(tr("Keyboard and mouse…  Ctrl+H")).clicked() {
                        self.win.help = true;
                    }
                    if ui.button(tr("About Domino-Marker Making…")).clicked() {
                        self.win.about = true;
                    }
                });
            });
        });
    }

    fn motif_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("Stripe / check repeat (wefts)…")).clicked() {
            if let Some(m) = &self.marker.motif {
                self.dlg.motif_edit = m.clone();
            }
            self.dlg.motif = true;
        }
        let t = self.target();
        ui.separator();
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Motif point at piece centre"))).clicked() {
            self.set_motif_point(t.unwrap(), false);
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Motif point at grain-line middle"))).clicked() {
            self.set_motif_point(t.unwrap(), true);
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Remove motif point"))).clicked() {
            let d = self.marker.instances[t.unwrap()].def;
            self.checkpoint();
            self.marker.pieces[d].motif_point = None;
        }
        ui.separator();
        let placed = self.selected.filter(|&i| self.marker.instances[i].pos.is_some());
        if ui.add_enabled(placed.is_some() && self.marker.motif.is_some(), egui::Button::new(tr("Snap piece to the repeat"))).clicked() {
            let i = placed.unwrap();
            self.edit_piece(i);
            if !self.marker.snap_to_motif(i) {
                self.status = "No free spot on the repeat near this piece.".into();
            }
        }
        ui.checkbox(&mut self.motif_snap, tr("Snap motif pieces when moved"));
        if ui.add_enabled(self.marker.motif.is_some(), egui::Button::new(tr("Switch motif matching off"))).clicked() {
            self.checkpoint();
            self.marker.motif = None;
        }
    }

    /// Gives the piece of copy `i` a motif point (all its copies and sizes share it by name).
    fn set_motif_point(&mut self, i: usize, grain: bool) {
        let d = self.marker.instances[i].def;
        let def = &self.marker.pieces[d];
        let p = match (grain, def.grain) {
            (true, Some([a, b])) => Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
            _ => {
                let b = BBox::of(&def.outline);
                let c = Pt::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0);
                if geom::point_in_polygon(c, &def.outline) { c } else { geom::interior_point(&def.outline).unwrap_or(c) }
            }
        };
        self.checkpoint();
        self.marker.pieces[d].motif_point = Some(p);
        if self.marker.motif.is_none() {
            self.dlg.motif = true;
        }
        self.status = format!("{} now has a motif point; it will sit on the stripe repeat.", self.label(i));
    }

    fn file_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if ui.button(tr("New marker")).clicked() {
            self.pending = Pending::New;
        }
        if ui.button(tr("Open marker (.dfm / AAMA .dxf)…  Ctrl+O")).clicked() {
            self.pending = Pending::Open;
        }
        if ui.button(tr("Import pieces (.mdro, .mdl, .dxf)…  Ctrl+I")).clicked() {
            self.pending = Pending::Import;
        }
        if ui.button(tr("Add pieces from another pattern…")).clicked() {
            self.import_dialog(true);
        }
        if ui.button(tr("Open Diamino order or marker (.PLX)…")).clicked() {
            self.open_plx_dialog();
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Add another marker at the end…")).clicked() {
                self.add_marker_dialog();
            }
            ui.checkbox(&mut self.dlg.add_marker_turn, tr("turned 180°"));
        });
        ui.separator();
        if ui.button(tr("Save  Ctrl+E")).clicked() {
            self.save(false);
        }
        if ui.button(tr("Save as…")).clicked() {
            self.save(true);
        }
        let from_diamino = self.marker.diamino.is_some();
        if ui
            .add_enabled(from_diamino, egui::Button::new(tr("Save as Diamino marker (.PLX)…")))
            .on_disabled_hover_text(tr("Only for markers opened from a Diamino .PLX with its DXF export."))
            .clicked()
        {
            self.save_diamino();
        }
        ui.separator();
        ui.label(RichText::new(tr("Export")).small().color(theme::TEXT_DIM));
        if ui.button(tr("Marker for Gerber / Optitex (AAMA DXF)…")).clicked() {
            self.export("aama");
        }
        if ui.button(tr("Pieces only (AAMA DXF)…")).clicked() {
            self.export("aama_pieces");
        }
        if ui.button(tr("Cutter / CAD outline (plain DXF)…")).clicked() {
            self.export("dxf");
        }
        if ui.button(tr("Plot (HP-GL .plt)…  Ctrl+T")).clicked() {
            self.export("plt");
        }
        ui.separator();
        if ui.button(tr("Print data…  Ctrl+R")).clicked() {
            self.win.print = true;
        }
        if ui.button(tr("Save marker image (PNG)…")).clicked() {
            self.shot_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        ui.separator();
        if ui.button(tr("Quit  Ctrl+X")).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        let t = self.target();
        let placed = self.selected.filter(|&i| self.marker.instances.get(i).is_some_and(|x| x.pos.is_some()));
        if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(tr("Undo  Ctrl+Z"))).clicked() {
            self.undo();
        }
        if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(tr("Redo  Ctrl+Y"))).clicked() {
            self.redo();
        }
        ui.separator();
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Rotate 90°  Num 5"))).clicked() {
            self.rotate90(t.unwrap());
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Fine rotation +  Num 9"))).clicked() {
            self.fine_rotate(t.unwrap(), 1.0);
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Fine rotation −  Num 3"))).clicked() {
            self.fine_rotate(t.unwrap(), -1.0);
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Symmetry X  X"))).clicked() {
            self.symmetry(t.unwrap(), false);
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Symmetry Y  Y"))).clicked() {
            self.symmetry(t.unwrap(), true);
        }
        ui.separator();
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Duplicate piece  ."))).clicked() {
            self.duplicate(t.unwrap());
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Complete duplication (one more garment)  *"))).clicked() {
            self.complete_duplication(t.unwrap());
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Reject piece to chart  Num 7"))).clicked() {
            self.reject(t.unwrap());
        }
        if ui.button(tr("Reject all  0, 7")).clicked() {
            self.reject_all();
        }
        if ui.add_enabled(placed.is_some(), egui::Button::new(tr("Previous position  Num 1"))).clicked() {
            self.previous_position(placed.unwrap());
        }
        if ui.add_enabled(self.last_rejected.is_some(), egui::Button::new(tr("Recover last rejected piece  0, 1"))).clicked() {
            self.recover_last();
        }
        ui.separator();
        if ui.add_enabled(placed.is_some(), egui::Button::new(tr("Align on fabric centre / edges  F8"))).clicked() {
            self.align_fabric(placed.unwrap());
        }
        if ui.add_enabled(placed.is_some(), egui::Button::new(tr("Align with nearest piece (horizontal)  F6"))).clicked() {
            self.align_neighbour(placed.unwrap(), true);
        }
        if ui.add_enabled(placed.is_some(), egui::Button::new(tr("Align with nearest piece (vertical)  Shift+F6"))).clicked() {
            self.align_neighbour(placed.unwrap(), false);
        }
    }

    fn display_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(tr("Language / Bahasa"), |ui| {
            for (l, name) in [(Lang::English, "English"), (Lang::Bahasa, "Bahasa Indonesia")] {
                if ui.selectable_label(lang::now() == l, name).clicked() {
                    lang::set(l);
                    if let Err(e) = lang::keep() {
                        self.status = format!("The language could not be kept for next time: {e}");
                    }
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.button(tr("Full marker  Home")).clicked() {
            self.show_whole_marker();
        }
        if ui.button(tr("Full width  Shift+Home")).clicked() {
            self.show_full_width();
        }
        if ui.button(tr("Zoom window  F7")).clicked() {
            self.zoom_mode = true;
            self.status = "Zoom: drag a rectangle on the marker.".into();
        }
        ui.separator();
        ui.checkbox(&mut self.prefs.show_labels, tr("Piece names"));
        ui.checkbox(&mut self.prefs.show_grain, tr("Grain lines"));
        ui.checkbox(&mut self.prefs.show_end_bar, tr("End-of-marker bar  Shift+F3"));
        ui.horizontal(|ui| {
            ui.label(tr("Piece transparency"));
            ui.add(egui::Slider::new(&mut self.prefs.piece_alpha, 0.3..=1.0).show_value(false));
        });
        ui.separator();
        if ui.add_enabled(!self.bars.is_empty(), egui::Button::new(tr("Clear work bars"))).clicked() {
            self.bars.clear();
        }
        if ui.button(tr("Background image…")).clicked() {
            if let Some(b) = &self.marker.background {
                self.dlg.bg_edit = b.clone();
            }
            self.dlg.background = true;
        }
    }

    fn tools_menu(&mut self, ui: &mut egui::Ui) {
        let busy = self.nesting.is_some();
        if ui.button(tr("Marker generalities…")).clicked() {
            self.win.generalities = true;
        }
        if ui.button(tr("Additions / deletions (pieces and quantities)…")).clicked() {
            self.win.pieces = true;
        }
        if ui.button(tr("Preferences…")).clicked() {
            self.win.prefs = true;
        }
        ui.separator();
        let t = self.target();
        if ui.button(tr("Marriage / separate  F5")).clicked() {
            self.marriage();
        }
        if ui.button(tr("Slicing (insert or close a gap)…")).clicked() {
            self.dlg.slice_at = self.pointer_world.map(|p| p.x).unwrap_or(0.0).max(0.0);
            self.dlg.slicing = true;
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Cut piece…"))).clicked() {
            self.dlg.cut = true;
        }
        if ui.add_enabled(t.is_some(), egui::Button::new(tr("Fuse block (LogiCut)…"))).clicked() {
            self.dlg.fuse = true;
        }
        if ui.button(tr("Analogies (size / fabric width)…")).clicked() {
            let sizes = self.marker.sizes();
            if self.dlg.analogy_from.is_empty() {
                self.dlg.analogy_from = sizes.first().cloned().unwrap_or_default();
                self.dlg.analogy_to = sizes.get(1).cloned().unwrap_or_default();
            }
            self.dlg.analogy_width = self.marker.fabric_width;
            self.dlg.analogy = true;
        }
        ui.horizontal(|ui| {
            ui.label(tr("Pairing"));
            ui.selectable_value(&mut self.pairing, true, tr("On  F10"));
            ui.selectable_value(&mut self.pairing, false, tr("Off  F11"));
        });
        ui.separator();
        if ui.add_enabled(!busy, egui::Button::new(tr("Automatic finishing (place the chart)  F9"))).clicked() {
            self.start_job(Job::Finish);
        }
        if ui.add_enabled(!busy, egui::Button::new(tr("Automatic placement of everything again"))).clicked() {
            self.start_job(Job::Renest);
        }
        if ui.add_enabled(!busy, egui::Button::new(tr("Optimizer (several tries, keep the shortest)"))).clicked() {
            self.start_job(Job::Optimize);
        }
        if ui.add_enabled(!busy, egui::Button::new(tr("Shaker (compact towards the start)"))).clicked() {
            self.shaker();
        }
        ui.separator();
        if ui.button(tr("Overlap check…  Shift+F4")).clicked() {
            self.win.overlaps = true;
        }
        if ui.add_enabled(self.target().is_some(), egui::Button::new(tr("Piece information…  Shift+F5"))).clicked() {
            self.win.info = true;
        }
    }

    /// Pieces of the chart group shown, each with the copies still to place. As in Diamino, a piece
    /// keeps its position in the chart when all its copies are on the marker (count 0).
    fn chart_pieces(&self) -> Vec<(usize, usize)> {
        let group = self.chart_group.as_ref();
        (0..self.marker.pieces.len())
            .filter(|&d| group.is_none_or(|g| *g == self.marker.pieces[d].size || *g == self.marker.pieces[d].group))
            .filter(|&d| self.marker.instances.iter().any(|x| x.def == d))
            .map(|d| (d, self.remaining(d)))
            .collect()
    }

    fn chart(&mut self, ctx: &egui::Context) {
        let defs = self.chart_pieces();
        let held_def = self.held.map(|i| self.marker.instances[i].def);
        egui::TopBottomPanel::top("chart").frame(theme::panel()).show_separator_line(false).exact_height(TILE.y + 24.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let tiles_w = ui.available_width().max(TILE.x);
                ui.allocate_ui_with_layout(Vec2::new(tiles_w, TILE.y + 4.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(tiles_w);
                    if self.marker.pieces.is_empty() {
                        ui.label(RichText::new(tr("Chart — pieces to place appear here after File > Import pieces.")).color(theme::TEXT_DIM));
                        return;
                    }
                    if defs.is_empty() {
                        (self.chart_page, self.chart_pages) = (0, 1);
                        ui.label(RichText::new(tr("No pieces in this group.")).color(theme::TEXT_DIM));
                        return;
                    }
                    let per_page = ((tiles_w + 6.0) / (TILE.x + 6.0)).floor().max(1.0) as usize;
                    self.chart_pages = defs.len().div_ceil(per_page).max(1);
                    self.chart_page = self.chart_page.min(self.chart_pages - 1);
                    for &(d, n) in defs.iter().skip(self.chart_page * per_page).take(per_page) {
                        let (resp, painter) = ui.allocate_painter(TILE, Sense::click());
                        let on = held_def == Some(d);
                        let fill = if on { theme::ACCENT.gamma_multiply(0.30) } else if resp.hovered() { Color32::from_white_alpha(34) } else { Color32::from_white_alpha(16) };
                        painter.rect(resp.rect, CornerRadius::same(10), fill, Stroke::new(1.0, if on { theme::ACCENT } else { Color32::from_white_alpha(40) }), StrokeKind::Inside);
                        let copies = || self.marker.instances.iter().enumerate().filter(|(_, x)| x.def == d);
                        let Some((i, _)) = copies().find(|(_, x)| x.pos.is_none()).or_else(|| copies().next()) else { continue };
                        // Nothing left to place: dimmed.
                        let dim = if n == 0 { 0.35 } else { 1.0 };
                        let shape = self.marker.shape(i);
                        let bb = BBox::of(&shape);
                        let inner = Rect::from_min_max(resp.rect.min + Vec2::new(8.0, 6.0), resp.rect.max - Vec2::new(8.0, 26.0));
                        let s = (inner.width() / bb.width() as f32).min(inner.height() / bb.height() as f32);
                        let origin = inner.center() - Vec2::new(bb.width() as f32 * s / 2.0, bb.height() as f32 * s / 2.0);
                        let map = move |p: Pt| origin + Vec2::new(p.x as f32 * s, p.y as f32 * s);
                        let color = self.size_color(d);
                        self.paint_piece(&painter, i, Pt::new(0.0, 0.0), &map, color.gamma_multiply(0.85 * dim), Stroke::new(1.0, Color32::from_black_alpha(160)), false, 0.0);
                        let p = &self.marker.pieces[d];
                        let name = if p.size.is_empty() { p.name.clone() } else { format!("{} {}", p.name, p.size) };
                        painter.text(Pos2::new(resp.rect.center().x, resp.rect.bottom() - 17.0), Align2::CENTER_CENTER, name, FontId::proportional(10.5), if n == 0 { theme::TEXT_DIM } else { theme::TEXT });
                        painter.text(Pos2::new(resp.rect.center().x, resp.rect.bottom() - 6.0), Align2::CENTER_CENTER, format!("{n}"), FontId::proportional(10.5), if n == 0 { theme::TEXT_DIM } else { theme::WARN });
                        let tip = if n == 0 { "All copies of this piece are on the marker" } else { "Click to take this piece, then click on the marker" };
                        if resp.on_hover_text(tr(tip)).clicked() {
                            if on {
                                self.held = None;
                            } else {
                                self.pick_next_copy(d);
                            }
                        }
                    }
                });
            });
        });
    }

    /// The data zone, laid out like Diamino's: two rows of marker fields, then the piece row.
    /// Our extra options (spacing, lowering, lay-up, pairing...) sit on the right, where Diamino's zone is empty.
    fn data_zone(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("data").frame(theme::panel().inner_margin(egui::Margin::symmetric(10, 8))).show_separator_line(false).show(ctx, |ui| {
            let before = (self.marker.fabric_width, self.marker.gap, self.marker.rotation, self.marker.allow_flip, self.marker.name.clone());
            let panel_w = ui.available_width();
            // Diamino's fields need about 980 points; our extra options fit inline only on wide screens.
            let wide = panel_w >= 1680.0;
            let t = self.target();
            let (pos_max, rot, pos_tip) = match t {
                Some(i) => {
                    let x = &self.marker.instances[i];
                    let mut rot = format!("{:.1}", self.marker.angle_deg(i));
                    if x.flipped {
                        rot.push_str(" M");
                    }
                    match x.pos {
                        Some(p) => {
                            let bb = BBox::of(&self.marker.shape(i));
                            (format!("{:.3}", (p.x + bb.max.x) / 1000.0), rot, format!("Far end of the piece along the marker. Position x {:.1} mm, y {:.1} mm", p.x, p.y))
                        }
                        None => ("—".into(), rot, "The piece is still in the chart".into()),
                    }
                }
                None => (String::new(), String::new(), "Select or take a piece".into()),
            };
            let h = 22.0;
            let fld = Vec2::new(84.0, h);
            let right = Align2::RIGHT_CENTER;
            egui::Grid::new("data_grid").spacing([6.0, 5.0]).show(ui, |ui| {
                // Row 1.
                ui.add_sized([210.0, h], egui::TextEdit::singleline(&mut self.marker.name).hint_text(tr("Marker name"))).on_hover_text(tr("Marker name"));
                tag(ui, "Length", true);
                value_box(ui, fld, &format!("{:.3}", self.marker.length() / 1000.0), right, Sense::hover()).on_hover_text(tr("Marker length"));
                unit(ui, "m");
                tag(ui, "Posit.", false);
                value_box(ui, fld, &format!("{} / {}", self.marker.placed_count(), self.marker.instances.len()), right, Sense::hover()).on_hover_text(tr("Pieces placed / pieces in the order"));
                unit(ui, "");
                tag(ui, "Used", false);
                // "+ 0.0" turns -0.0 into 0.0, so an empty marker shows 0.000, not -0.000.
                value_box(ui, fld, &format!("{:.3}", (self.marker.placed_area() / 1e6).max(0.0) + 0.0), right, Sense::hover()).on_hover_text(tr("Area of the placed pieces"));
                unit(ui, "m²");
                ui.vertical_centered(|ui| ui.label(RichText::new(tr("Scale")).size(12.5)));
                tag(ui, "Pos.max", false);
                value_box(ui, fld, &pos_max, right, Sense::hover()).on_hover_text(tr(&pos_tip));
                unit(ui, "m");
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    if wide {
                        self.options_row1(ui);
                    } else {
                        MenuButton::from_button(egui::Button::new(tr("Options…")).min_size(Vec2::new(90.0, h))).ui(ui, |ui| {
                            ui.horizontal(|ui| self.options_row1(ui));
                            ui.horizontal(|ui| self.options_row2(ui));
                        });
                    }
                });
                ui.end_row();

                // Row 2.
                let left = self.marker.instances.len() - self.marker.placed_count();
                ui.allocate_ui_with_layout(Vec2::new(210.0, h), Layout::right_to_left(Align::Center), |ui| {
                    value_box(ui, Vec2::new(84.0, h), &format!("{left}"), right, Sense::hover()).on_hover_text(tr("Pieces left in the chart"));
                });
                tag(ui, "Width", true);
                let mut wm = self.marker.fabric_width / 1000.0;
                if ui.add_sized(fld, egui::DragValue::new(&mut wm).range(0.1..=6.0).speed(0.001).fixed_decimals(3)).on_hover_text(tr("Fabric width (drag or type)")).changed() {
                    self.marker.fabric_width = (wm * 1000.0).round();
                }
                unit(ui, "m");
                tag(ui, "Page", false);
                value_box(ui, fld, &format!("{} / {}", self.chart_page + 1, self.chart_pages), right, Sense::hover()).on_hover_text(tr("Chart page"));
                unit(ui, "");
                tag(ui, "Effic.", true);
                value_box(ui, fld, &format!("{:.2}", self.marker.efficiency()), right, Sense::hover()).on_hover_text(tr("Efficiency"));
                unit(ui, "%");
                // 1 point ≈ 0.2646 mm on a 96 dpi screen at 100 % zoom.
                let ratio = 1.0 / (self.view.scale * ui.ctx().pixels_per_point() * 0.2646).max(1e-6);
                value_box(ui, Vec2::new(64.0, h), &format!("1:{ratio:.0}"), Align2::CENTER_CENTER, Sense::hover()).on_hover_text(tr("Screen scale"));
                tag(ui, "Rot.", false);
                value_box(ui, Vec2::new(78.0, h), &rot, right, Sense::hover()).on_hover_text(tr("Rotation of the piece (M = mirrored)"));
                unit(ui, "deg");
                if wide {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        self.options_row2(ui);
                    });
                } else {
                    ui.label(tr(""));
                }
                ui.end_row();
            });
            let after = (self.marker.fabric_width, self.marker.gap, self.marker.rotation, self.marker.allow_flip, self.marker.name.clone());
            if before != after {
                self.dirty = true;
            }

            // Row 3: piece, size, code | model, variant (Diamino's piece line).
            ui.add_space(6.0);
            let (name, size, code) = match t {
                Some(i) => {
                    let x = &self.marker.instances[i];
                    let d = &self.marker.pieces[x.def];
                    (d.name.clone(), d.size.clone(), format!("{} of {}", x.copy + 1, d.quantity))
                }
                None => Default::default(),
            };
            let model = if t.is_some() { self.file.as_ref().map(|p| file_name(p)).unwrap_or_else(|| self.marker.name.clone()) } else { String::new() };
            let avail = panel_w;
            // Width shares taken from Diamino's piece line: three fields, a gap, two fields.
            let unit_w = (avail - 4.0 * 3.0) / (345.0 * 4.0 + 203.0 + 145.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (k, (val, hint)) in [(name, "piece"), (size, "size"), (code, "copy")].into_iter().enumerate() {
                    let w = if k == 2 { 203.0 } else { 345.0 } * unit_w;
                    piece_field(ui, Vec2::new(w, h), &if k == 2 { tr(&val) } else { val }, &tr(hint));
                }
                ui.add_space(145.0 * unit_w - 3.0);
                piece_field(ui, Vec2::new(345.0 * unit_w, h), &model, &tr("model"));
                piece_field(ui, Vec2::new(345.0 * unit_w, h), "", &tr("variant"));
            });
        });
    }

    /// Spacing, lowering and the rotation rule (inline on wide screens, else under "Options…").
    fn options_row1(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Spacing F2")).color(theme::TEXT_DIM));
        ui.selectable_value(&mut self.spacing, Spacing::Contact, tr("Contact"));
        ui.selectable_value(&mut self.spacing, Spacing::Gap, tr("Gap"));
        ui.add_enabled(self.spacing == Spacing::Gap, egui::DragValue::new(&mut self.marker.gap).range(0.0..=50.0).speed(0.1).suffix(" mm"));
        ui.add_space(8.0);
        ui.label(RichText::new(tr("Lowering F3")).color(theme::TEXT_DIM));
        ui.selectable_value(&mut self.auto_lowering, true, tr("Auto"));
        ui.selectable_value(&mut self.auto_lowering, false, tr("Manual"));
        ui.add_space(8.0);
        ui.label(RichText::new(tr("VariP")).color(theme::TEXT_DIM));
        egui::ComboBox::from_id_salt("rotation").width(110.0).selected_text(tr(self.marker.rotation.label())).show_ui(ui, |ui| {
            for r in [RotationRule::Fixed, RotationRule::Half, RotationRule::Quarter] {
                ui.selectable_value(&mut self.marker.rotation, r, tr(r.label()));
            }
        }).response.on_hover_text(tr("Rotations allowed for every piece"));
    }

    /// Lay-up, pairing and mirror.
    fn options_row2(&mut self, ui: &mut egui::Ui) {
                ui.label(RichText::new(tr("Lay-up")).color(theme::TEXT_DIM));
                let mut f = self.marker.fabric;
                egui::ComboBox::from_id_salt("layup").width(100.0).selected_text(tr(f.label())).show_ui(ui, |ui| {
                    for k in FabricType::ALL {
                        ui.selectable_value(&mut f, k, tr(k.label()));
                    }
                });
                if f != self.marker.fabric {
                    self.checkpoint();
                    self.marker.set_fabric(f);
                    self.reset_interaction();
                    self.status = match f {
                        FabricType::Open => "Open fabric: every placement cuts one piece.".into(),
                        _ => format!("{}: every placement cuts two pieces, so half as many copies are needed.", f.label()),
                    };
                }
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Pairing F10/F11")).color(theme::TEXT_DIM));
                ui.selectable_value(&mut self.pairing, true, tr("On"));
                ui.selectable_value(&mut self.pairing, false, tr("Off"));
                ui.add_space(8.0);
                ui.checkbox(&mut self.marker.allow_flip, tr("Mirror")).on_hover_text(tr("Allows X / Y symmetry (fabric with no right/wrong side)"));
    }

    /// The function column on the right, laid out like Diamino's: Page and Group spinners on top,
    /// then the tool buttons in their groups, then the arrow pad.
    fn functions(&mut self, ctx: &egui::Context) {
        // The glass frame sits inside a bare panel: SidePanel ignores a frame's outer margin when it
        // sizes the content, which pushed the column past the window edge.
        egui::SidePanel::right("functions")
            .frame(egui::Frame::NONE)
            .resizable(false)
            .exact_width(154.0)
            .show_separator_line(false)
            .show(ctx, |ui| {
                theme::panel().inner_margin(egui::Margin::symmetric(7, 10)).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    egui::ScrollArea::vertical()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| self.function_column(ui));
                });
            });
    }

    fn function_column(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = Vec2::new(TOOL_GAP, TOOL_GAP);
        let busy = self.nesting.is_some();
        let t = self.target();
        let placed = self.selected.filter(|&i| self.marker.instances.get(i).is_some_and(|x| x.pos.is_some()));
        let has = !self.marker.instances.is_empty();
        let any_placed = self.marker.placed_count() > 0;
        let w = ui.available_width();

        let total = self.marker.instances.len();
        ui.vertical_centered(|ui| ui.label(RichText::new(tr(&format!("{} / {total}", total - self.marker.placed_count()))).size(13.0)))
            .response
            .on_hover_text(tr("Pieces still in the chart / all pieces"));
        ui.add_space(4.0);
        caption(ui, "Page");
        let page = format!("{}/{}", self.chart_page + 1, self.chart_pages);
        let (step, _) = spinner(ui, w, &page, "Previous page (P)", "Next page (O)", "Chart page");
        match step {
            -1 => self.chart_page = self.chart_page.saturating_sub(1),
            1 => self.chart_page = (self.chart_page + 1).min(self.chart_pages.saturating_sub(1)),
            _ => {}
        }
        ui.add_space(6.0);
        caption(ui, "Group");
        let (step, mid) = spinner(ui, w, &tr(&self.group_label()), "Previous group (Shift+F1)", "Next group (F1)", "Click to choose a size or group");
        if step != 0 {
            self.cycle_group(step);
        }
        egui::Popup::menu(&mid).show(|ui| {
            for g in self.group_choices() {
                let text = tr(&self.group_name(&g));
                if ui.selectable_label(self.chart_group == g, text).clicked() {
                    self.chart_group = g;
                    self.chart_page = 0;
                }
            }
        });
        ui.add_space(12.0);

        let big = |n: usize| ((w - TOOL_GAP * (n as f32 - 1.0)) / n as f32, (w - TOOL_GAP) / 2.0 * 0.84);
        let small = |n: usize| {
            let c = (w - TOOL_GAP * (n as f32 - 1.0)) / n as f32;
            (c, c * 0.92)
        };

        // The order and the meaning of the buttons follow Diamino's column. Tools without a button
        // here (rotation, symmetry, duplicate, align...) are on their keys and in the Edit menu.
        match tool_row(ui, big(2), &[
            (Glyph::RejectGroup, "Reject the placed pieces of the current group back to the chart (0 then 7 rejects all)", any_placed, false),
            (Glyph::RestoreSaved, "Put the pieces back where they were when the marker was last opened or saved", self.can_restore_saved(), false),
        ]) {
            Some(0) => self.reject_group(),
            Some(1) => self.restore_saved(),
            _ => {}
        }
        ui.add_space(TOOL_GROUP);
        match tool_row(ui, big(2), &[
            (Glyph::Lowering, "Automatic lowering on / off: a dropped piece slides against its neighbours (F3)", true, self.auto_lowering),
            (Glyph::Fuse, "Fuse block (LogiCut): block around the selected piece", t.is_some(), self.dlg.fuse),
        ]) {
            Some(0) => self.auto_lowering = !self.auto_lowering,
            Some(1) => self.dlg.fuse = !self.dlg.fuse,
            _ => {}
        }
        ui.add_space(TOOL_GROUP);
        match tool_row(ui, big(2), &[
            (Glyph::Marriage, "Marriage: join selected pieces so they move together (F5, Shift+click to select)", has, false),
            (Glyph::CutPiece, "Cut the selected piece in two", t.is_some(), self.dlg.cut),
        ]) {
            Some(0) => self.marriage(),
            Some(1) => self.dlg.cut = !self.dlg.cut,
            _ => {}
        }
        match tool_row(ui, big(2), &[
            (Glyph::Zoom, "Zoom window: drag a rectangle on the marker (F7)", true, self.zoom_mode),
            (Glyph::Overlaps, "Overlap check (Shift+F4)", has, self.win.overlaps),
        ]) {
            Some(0) => self.zoom_mode = !self.zoom_mode,
            Some(1) => self.win.overlaps = !self.win.overlaps,
            _ => {}
        }
        let bar = |h: bool| self.bars.iter().any(|b| b.horizontal == h);
        match tool_row(ui, small(3), &[
            (Glyph::BarV, "Vertical work bar: show / remove (V adds one at the mouse)", true, bar(false)),
            (Glyph::BarH, "Horizontal work bar: show / remove (H adds one at the mouse)", true, bar(true)),
            (Glyph::EndBar, "End-of-marker bar on / off (Shift+F3)", true, self.prefs.show_end_bar),
        ]) {
            Some(0) => self.toggle_bar(false),
            Some(1) => self.toggle_bar(true),
            Some(2) => self.prefs.show_end_bar = !self.prefs.show_end_bar,
            _ => {}
        }
        match tool_row(ui, small(3), &[
            (Glyph::ZoomIn, "Larger scale", true, false),
            (Glyph::Whole, "Whole marker (Home / Shift+F7)", true, false),
            (Glyph::ZoomOut, "Smaller scale", true, false),
        ]) {
            Some(0) => self.zoom_by(1.25),
            Some(1) => self.show_whole_marker(),
            Some(2) => self.zoom_by(0.8),
            _ => {}
        }
        match tool_row(ui, big(2), &[
            (Glyph::SliceV, "Slicing along the length: move everything past a line by a set gap", any_placed, self.dlg.slicing && self.dlg.slice_vertical),
            (Glyph::SliceH, "Slicing across the width: move everything past a line by a set gap", any_placed, self.dlg.slicing && !self.dlg.slice_vertical),
        ]) {
            Some(0) => self.open_slicing(true),
            Some(1) => self.open_slicing(false),
            _ => {}
        }
        ui.add_space(TOOL_GROUP);
        match tool_row(ui, big(2), &[
            (Glyph::Finish, "Automatic finishing: place everything left in the chart (F9)", has && !busy, false),
            (Glyph::Optimize, "Optimizer: tries several placements and keeps the shortest marker", has && !busy, false),
        ]) {
            Some(0) => self.start_job(Job::Finish),
            Some(1) => self.start_job(Job::Optimize),
            _ => {}
        }
        match tool_row(ui, small(3), &[
            (Glyph::ShakeAll, "Shaker: compact all placed pieces towards the start of the marker", any_placed && !busy, false),
            (Glyph::ShakeZone, "Shaker by zone: compact the pieces past a vertical work bar, or between two", any_placed && !busy, false),
            (Glyph::ShakeSelected, "Shaker on the selected pieces only (Shift+click selects more)", placed.is_some() && !busy, false),
        ]) {
            Some(0) => self.shaker(),
            Some(1) => self.shaker_zone(),
            Some(2) => self.shaker_selected(),
            _ => {}
        }
        ui.add_space(16.0);

        // Arrow pad: packs the selected piece in that direction, like the arrow keys.
        let c = small(3).0.min(36.0);
        let pad = Vec2::splat(c);
        let left_x = (w - 3.0 * c) / 2.0;
        let mut dir = None;
        let tip = |d: &str| format!("Pack the selected piece {d} (arrow key)");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(left_x + c);
            if tool_button(ui, pad, Glyph::Up, &tip("up"), placed.is_some(), false) {
                dir = Some(Pt::new(0.0, -1.0));
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(left_x);
            if tool_button(ui, pad, Glyph::Left, &tip("to the start"), placed.is_some(), false) {
                dir = Some(Pt::new(-1.0, 0.0));
            }
            let (r, _) = ui.allocate_exact_size(pad, Sense::hover());
            ui.painter().rect(r, CornerRadius::ZERO, Color32::from_white_alpha(10), Stroke::new(1.0, Color32::from_white_alpha(24)), StrokeKind::Inside);
            if busy {
                egui::Spinner::new().size(c * 0.55).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(c * 0.55)));
            }
            if tool_button(ui, pad, Glyph::Right, &tip("to the end"), placed.is_some(), false) {
                dir = Some(Pt::new(1.0, 0.0));
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(left_x + c);
            if tool_button(ui, pad, Glyph::Down, &tip("down"), placed.is_some(), false) {
                dir = Some(Pt::new(0.0, 1.0));
            }
        });
        if let (Some(d), Some(i)) = (dir, placed) {
            self.pack(i, d, true);
        }
    }

    /// Every chart filter in order: all, each size, then each custom group.
    fn group_choices(&self) -> Vec<Option<String>> {
        let mut all: Vec<Option<String>> = vec![None];
        all.extend(self.marker.sizes().into_iter().map(Some));
        for p in &self.marker.pieces {
            if !p.group.is_empty() && !all.contains(&Some(p.group.clone())) {
                all.push(Some(p.group.clone()));
            }
        }
        all
    }

    fn group_name(&self, g: &Option<String>) -> String {
        match g {
            None => "All".into(),
            Some(g) if g.is_empty() => "-".into(),
            Some(g) if self.marker.sizes().contains(g) => format!("Size {g}"),
            Some(g) => format!("Group {g}"),
        }
    }

    fn group_label(&self) -> String {
        match &self.chart_group {
            None => "All".into(),
            Some(g) if g.is_empty() => "-".into(),
            Some(g) => g.clone(),
        }
    }

    /// F1 / Shift+F1 and the Group spinner: next or previous chart filter.
    fn cycle_group(&mut self, step: i32) {
        let all = self.group_choices();
        let k = all.iter().position(|g| *g == self.chart_group).unwrap_or(0) as i32;
        self.chart_group = all[(k + step).rem_euclid(all.len() as i32) as usize].clone();
        self.chart_page = 0;
    }

    fn status_line(&mut self, ctx: &egui::Context, problems: usize) {
        egui::TopBottomPanel::bottom("status").frame(theme::panel().inner_margin(egui::Margin::symmetric(12, 5))).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if problems > 0 {
                    ui.colored_label(PROBLEM, tr(&format!("⚠ {problems} problems (Shift+F4)")));
                } else {
                    ui.colored_label(theme::ACCENT, tr("✔ No overlaps"));
                }
                ui.separator();
                ui.label(tr(&self.status));
            });
        });
    }

    fn paint_background(&mut self, ctx: &egui::Context, painter: &egui::Painter, fabric: Rect, to_screen: &dyn Fn(Pt) -> Pos2, to_world: &dyn Fn(Pos2) -> Pt) {
        let Some(bg) = self.marker.background.clone() else { return };
        if bg.tile_w <= 0.0 || bg.tile_h <= 0.0 {
            return;
        }
        if self.bg_tex.as_ref().is_none_or(|(p, _)| *p != bg.path) && self.bg_error.as_deref() != Some(bg.path.as_str()) {
            match image::open(&bg.path) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    self.bg_tex = Some((bg.path.clone(), ctx.load_texture("background", ci, egui::TextureOptions::LINEAR)));
                    self.bg_error = None;
                }
                Err(e) => {
                    self.bg_error = Some(bg.path.clone());
                    self.status = format!("Background image not loaded ({}): {e}", bg.path);
                    return;
                }
            }
        }
        let Some((_, tex)) = &self.bg_tex else { return };
        let vis = fabric.intersect(painter.clip_rect());
        if !vis.is_positive() {
            return;
        }
        let (a, b) = (to_world(vis.min), to_world(vis.max));
        let tint = Color32::from_white_alpha((bg.opacity.clamp(0.0, 1.0) * 255.0) as u8);
        let k0 = ((a.x - bg.origin.x) / bg.tile_w).floor() as i64;
        let k1 = ((b.x - bg.origin.x) / bg.tile_w).ceil() as i64;
        let j0 = ((a.y - bg.origin.y) / bg.tile_h).floor() as i64;
        let j1 = ((b.y - bg.origin.y) / bg.tile_h).ceil() as i64;
        if (k1 - k0) * (j1 - j0) > 4000 {
            return; // too small to see at this zoom
        }
        let p = painter.with_clip_rect(vis);
        for k in k0..k1 {
            for j in j0..j1 {
                let x = bg.origin.x + k as f64 * bg.tile_w;
                let y = bg.origin.y + j as f64 * bg.tile_h;
                let r = Rect::from_min_max(to_screen(Pt::new(x, y)), to_screen(Pt::new(x + bg.tile_w, y + bg.tile_h)));
                p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, problems: &[bool], rules: &[Option<String>]) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        let painter = painter.with_clip_rect(rect);
        self.marker_rect = rect;
        self.update_fit(rect);
        let busy = self.nesting.is_some();

        if let Some(hp) = resp.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let world = (hp - rect.min - self.view.offset) / self.view.scale;
                let ns = (self.view.scale * (scroll * 0.002).exp()).clamp(0.01, 20.0);
                self.view.offset = hp - rect.min - world * ns;
                self.view.scale = ns;
            }
        }
        if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
            self.view.offset += resp.drag_delta();
        }

        let (off, sc, origin) = (self.view.offset, self.view.scale, rect.min);
        let to_screen = move |p: Pt| origin + off + Vec2::new(p.x as f32 * sc, p.y as f32 * sc);
        let to_world = move |s: Pos2| {
            let v = (s - origin - off) / sc;
            Pt::new(v.x as f64, v.y as f64)
        };
        let pointer = resp.hover_pos().or(resp.interact_pointer_pos()).map(to_world);
        if resp.hover_pos().is_some() {
            self.pointer_world = pointer;
        }
        let hit = |m: &Marker, p: Pt| (0..m.instances.len()).rev().find(|&i| m.placed_shape(i).is_some_and(|s| geom::point_in_polygon(p, &s)));

        if !busy && self.zoom_mode {
            if resp.drag_started_by(PointerButton::Primary) {
                self.zoom_start = resp.interact_pointer_pos();
            }
            if resp.drag_stopped() {
                if let (Some(a), Some(b)) = (self.zoom_start.take(), resp.interact_pointer_pos()) {
                    let (wa, wb) = (to_world(a), to_world(b));
                    let (w, h) = ((wa.x - wb.x).abs().max(10.0), (wa.y - wb.y).abs().max(10.0));
                    let ns = ((rect.width() / w as f32).min(rect.height() / h as f32)).clamp(0.01, 20.0);
                    let c = Pt::new((wa.x + wb.x) / 2.0, (wa.y + wb.y) / 2.0);
                    self.view.scale = ns;
                    self.view.offset = rect.size() / 2.0 - Vec2::new(c.x as f32 * ns, c.y as f32 * ns);
                    self.zoom_mode = false;
                }
            }
        } else if !busy {
            if resp.drag_started_by(PointerButton::Primary) && self.held.is_none() {
                if let Some(p) = pointer {
                    if let Some(i) = hit(&self.marker, p) {
                        self.edit_piece(i);
                        self.selected = Some(i);
                        self.drag = Some((i, p - self.marker.instances[i].pos.unwrap()));
                    }
                }
            }
            if let (Some((i, grab)), Some(p)) = (self.drag, pointer) {
                if resp.dragged_by(PointerButton::Primary) {
                    if let Some(cur) = self.marker.instances[i].pos {
                        self.move_group(i, (p - grab) - cur);
                    }
                }
            }
            if resp.drag_stopped() {
                if let Some((i, _)) = self.drag.take() {
                    self.after_move(i);
                }
            }
            if resp.clicked() {
                let shift = ui.input(|i| i.modifiers.shift);
                match (self.held, pointer) {
                    (Some(_), Some(p)) => self.drop_held(p, false),
                    _ => {
                        let h = pointer.and_then(|p| hit(&self.marker, p));
                        if shift && self.selected.is_some() {
                            if let Some(j) = h {
                                if let Some(k) = self.also.iter().position(|&x| x == j) {
                                    self.also.remove(k);
                                } else if Some(j) != self.selected {
                                    self.also.push(j);
                                }
                            }
                        } else {
                            self.selected = h;
                            self.also.clear();
                        }
                    }
                }
            }
            if resp.secondary_clicked() {
                if self.held.is_some() {
                    self.held = None;
                } else {
                    self.ctx_target = pointer.and_then(|p| hit(&self.marker, p));
                    if self.ctx_target.is_some() {
                        self.selected = self.ctx_target;
                    }
                }
            }
        }

        // ----- draw -----
        let m_len = self.marker.length();
        let fw = self.marker.fabric_width;
        let right = to_world(rect.right_top()).x.max(m_len + 500.0);
        let fabric = Rect::from_min_max(to_screen(Pt::new(0.0, 0.0)), to_screen(Pt::new(right, fw)));
        painter.rect_filled(fabric, CornerRadius::same(2), Color32::from_rgba_unmultiplied(226, 236, 246, 228));
        self.paint_background(ui.ctx(), &painter, fabric, &to_screen, &to_world);
        theme::sheen(&painter, fabric);
        // Stripe / check repeat.
        if let Some(m) = self.marker.motif.clone() {
            let ms = Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 60, 140, 110));
            let x_end = right;
            if m.repeat_x > 0.0 && m.repeat_x * sc as f64 > 3.0 {
                let mut x = m.origin.x - ((m.origin.x / m.repeat_x).floor()) * m.repeat_x;
                while x <= x_end {
                    painter.line_segment([to_screen(Pt::new(x, 0.0)), to_screen(Pt::new(x, fw))], ms);
                    x += m.repeat_x;
                }
            }
            if m.repeat_y > 0.0 && m.repeat_y * sc as f64 > 3.0 {
                let mut y = m.origin.y - ((m.origin.y / m.repeat_y).floor()) * m.repeat_y;
                while y <= fw {
                    painter.line_segment([to_screen(Pt::new(0.0, y)), to_screen(Pt::new(x_end, y))], ms);
                    y += m.repeat_y;
                }
            }
        }
        // Fold edges.
        let (near, far) = self.marker.fabric.folds();
        for (on, y) in [(near, 0.0), (far, fw)] {
            if on {
                let (a, b) = (to_screen(Pt::new(0.0, y)), to_screen(Pt::new(right, y)));
                painter.extend(Shape::dashed_line(&[a, b], Stroke::new(3.0, Color32::from_rgb(230, 120, 40)), 10.0, 5.0));
                let off = if y == 0.0 { Vec2::new(4.0, 3.0) } else { Vec2::new(4.0, -15.0) };
                painter.text(a + off, Align2::LEFT_TOP, tr("FOLD"), FontId::proportional(11.0), Color32::from_rgb(200, 90, 20));
            }
        }
        let edge = Stroke::new(1.5, Color32::from_white_alpha(170));
        painter.line_segment([fabric.left_top(), fabric.right_top()], edge);
        painter.line_segment([fabric.left_bottom(), fabric.right_bottom()], edge);
        painter.line_segment([fabric.left_top(), fabric.left_bottom()], edge);

        // Ruler every 100 mm, labels every metre.
        let step = if sc > 0.15 { 100.0 } else { 500.0 };
        let mut x = 0.0;
        while x <= right {
            let top = to_screen(Pt::new(x, 0.0));
            let major = (x % 1000.0).abs() < 1e-6;
            let len = if major { 12.0 } else { 6.0 };
            painter.line_segment([top, top - Vec2::new(0.0, len)], Stroke::new(1.0, Color32::from_white_alpha(120)));
            if major {
                painter.text(top - Vec2::new(-3.0, 14.0), Align2::LEFT_BOTTOM, format!("{} m", x / 1000.0), FontId::proportional(11.0), theme::TEXT_DIM);
            }
            x += step;
        }

        if self.marker.pieces.is_empty() {
            painter.text(rect.center(), Align2::CENTER_CENTER, tr("File > Import pieces to start a marker"), FontId::proportional(18.0), Color32::from_black_alpha(120));
        }

        let font = (11.0 * (sc / 0.3).sqrt()).clamp(0.0, 16.0);
        let alpha = self.prefs.piece_alpha;
        for i in 0..self.marker.instances.len() {
            let Some(pos) = self.marker.instances[i].pos else { continue };
            let def = self.marker.instances[i].def;
            let bad = problems.get(i).copied().unwrap_or(false);
            let fill = if bad { PROBLEM.gamma_multiply(alpha) } else { self.size_color(def).gamma_multiply(alpha) };
            let rule_bad = rules.get(i).is_some_and(|r| r.is_some());
            let stroke = if self.selected == Some(i) || self.also.contains(&i) {
                Stroke::new(2.5, Color32::from_rgb(10, 40, 90))
            } else if rule_bad {
                Stroke::new(2.5, Color32::from_rgb(240, 140, 20))
            } else {
                Stroke::new(1.0, Color32::from_black_alpha(150))
            };
            self.paint_piece(&painter, i, pos, &to_screen, fill, stroke, true, font);
        }

        // Motif points and marriage links.
        for i in 0..self.marker.instances.len() {
            let x = &self.marker.instances[i];
            if x.pos.is_none() {
                continue;
            }
            if let (Some(_), Some(mp)) = (&self.marker.motif, self.marker.pieces[x.def].motif_point) {
                if let Some(p) = self.marker.to_marker(i, mp) {
                    let c = to_screen(p);
                    let k = Stroke::new(1.5, Color32::from_rgb(200, 40, 120));
                    painter.line_segment([c - Vec2::new(5.0, 0.0), c + Vec2::new(5.0, 0.0)], k);
                    painter.line_segment([c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0)], k);
                }
            }
            if x.married.is_some() {
                let members = self.marker.members(i);
                if members.first() == Some(&i) {
                    let centres: Vec<Pos2> = members
                        .iter()
                        .filter_map(|&j| self.marker.placed_shape(j))
                        .map(|s| {
                            let b = BBox::of(&s);
                            to_screen(Pt::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0))
                        })
                        .collect();
                    for w in centres.windows(2) {
                        painter.extend(Shape::dashed_line(&[w[0], w[1]], Stroke::new(2.0, Color32::from_rgb(120, 60, 200)), 6.0, 4.0));
                    }
                    for c in centres {
                        painter.circle_filled(c, 3.5, Color32::from_rgb(120, 60, 200));
                    }
                }
            }
        }

        // Work bars with measurements.
        let bar_stroke = Stroke::new(1.2, Color32::from_rgb(0, 150, 200));
        let mut xs: Vec<f64> = vec![0.0];
        for b in &self.bars {
            if b.horizontal {
                let (a, c) = (to_screen(Pt::new(0.0, b.at)), to_screen(Pt::new(right, b.at)));
                painter.extend(Shape::dashed_line(&[a, c], bar_stroke, 8.0, 4.0));
                painter.text(a + Vec2::new(4.0, -2.0), Align2::LEFT_BOTTOM, format!("{:.1} mm", b.at), FontId::proportional(11.0), Color32::from_rgb(0, 110, 160));
            } else {
                let (a, c) = (to_screen(Pt::new(b.at, -20.0)), to_screen(Pt::new(b.at, fw + 20.0)));
                painter.extend(Shape::dashed_line(&[a, c], bar_stroke, 8.0, 4.0));
                painter.text(c + Vec2::new(3.0, 2.0), Align2::LEFT_TOP, format!("{:.1}", b.at), FontId::proportional(11.0), theme::ACCENT);
                xs.push(b.at);
            }
        }
        if xs.len() > 1 {
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for w in xs.windows(2) {
                let mid = to_screen(Pt::new((w[0] + w[1]) / 2.0, fw / 2.0));
                painter.text(mid, Align2::CENTER_CENTER, format!("↔ {:.1} mm", w[1] - w[0]), FontId::proportional(12.0), Color32::from_rgb(0, 90, 140));
            }
        }

        // End-of-marker bar.
        if m_len > 0.0 && self.prefs.show_end_bar {
            let a = to_screen(Pt::new(m_len, -30.0));
            let b = to_screen(Pt::new(m_len, fw + 30.0));
            painter.extend(Shape::dashed_line(&[a, b], Stroke::new(1.8, theme::WARN), 6.0, 4.0));
            painter.text(b + Vec2::new(4.0, 2.0), Align2::LEFT_TOP, format!("{:.3} m", m_len / 1000.0), FontId::proportional(13.0), theme::WARN);
        }

        // Efficiency and placement bars, top right of the marker zone.
        let bars_at = rect.left_bottom() + Vec2::new(14.0, -26.0);
        for (k, (label, frac, col)) in [
            ("Effic.", (self.marker.efficiency() / 100.0) as f32, theme::ACCENT),
            ("Posit.", if self.marker.instances.is_empty() { 0.0 } else { self.marker.placed_count() as f32 / self.marker.instances.len() as f32 }, theme::ACCENT_SOFT),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(bars_at + Vec2::new(44.0, k as f32 * 12.0), Vec2::new(130.0, 7.0));
            painter.text(r.left_center() - Vec2::new(6.0, 0.0), Align2::RIGHT_CENTER, tr(label), FontId::proportional(10.0), theme::TEXT_DIM);
            painter.rect_filled(r, CornerRadius::same(3), Color32::from_white_alpha(30));
            painter.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * frac.clamp(0.0, 1.0), r.height())), CornerRadius::same(3), col);
        }

        // Piece taken from the chart follows the mouse.
        if let (Some(i), Some(hp)) = (self.held, resp.hover_pos()) {
            let p = to_world(hp);
            let bb = BBox::of(&self.marker.shape(i));
            let at = Pt::new(p.x - bb.width() / 2.0, p.y - bb.height() / 2.0);
            let bad = self.marker.collides_at(i, at);
            let color = if bad { PROBLEM } else { self.size_color(self.marker.instances[i].def) };
            self.paint_piece(&painter, i, at, &to_screen, color.gamma_multiply(0.5), Stroke::new(1.5, Color32::WHITE), true, font);
            ui.ctx().request_repaint();
        }

        // Zoom rectangle.
        if let (Some(a), Some(b)) = (self.zoom_start, resp.interact_pointer_pos()) {
            painter.rect(Rect::from_two_pos(a, b), CornerRadius::ZERO, theme::ACCENT.gamma_multiply(0.12), Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
        }
        if self.zoom_mode {
            painter.text(rect.left_top() + Vec2::new(10.0, 8.0), Align2::LEFT_TOP, tr("Zoom window: drag a rectangle (Esc cancels)"), FontId::proportional(12.0), theme::ACCENT);
        }

        // Right click: piece menu on a piece, marker menu on empty space.
        if !busy && self.held.is_none() {
            resp.context_menu(|ui| match self.ctx_target.filter(|&i| i < self.marker.instances.len()) {
                Some(i) => {
                    ui.label(RichText::new(self.label(i)).strong());
                    ui.separator();
                    if ui.button(tr("Rotate 90°  Num 5")).clicked() {
                        self.rotate90(i);
                        ui.close();
                    }
                    if ui.button(tr("Symmetry X  X")).clicked() {
                        self.symmetry(i, false);
                        ui.close();
                    }
                    if ui.button(tr("Symmetry Y  Y")).clicked() {
                        self.symmetry(i, true);
                        ui.close();
                    }
                    if ui.button(tr("Duplicate  .")).clicked() {
                        self.duplicate(i);
                        ui.close();
                    }
                    if ui.button(tr("Align on fabric centre  F8")).clicked() {
                        self.align_fabric(i);
                        ui.close();
                    }
                    if ui.button(tr("Reject to chart  Num 7")).clicked() {
                        self.reject(i);
                        ui.close();
                    }
                    if ui.button(tr("Piece information…  Shift+F5")).clicked() {
                        self.win.info = true;
                        ui.close();
                    }
                }
                None => {
                    if ui.button(tr("Marker generalities…")).clicked() {
                        self.win.generalities = true;
                        ui.close();
                    }
                    if ui.button(tr("Automatic finishing  F9")).clicked() {
                        self.start_job(Job::Finish);
                        ui.close();
                    }
                    if ui.button(tr("Add horizontal work bar here  H")).clicked() {
                        if let Some(p) = self.pointer_world {
                            self.bars.push(Bar { horizontal: true, at: p.y });
                        }
                        ui.close();
                    }
                    if ui.button(tr("Add vertical work bar here  V")).clicked() {
                        if let Some(p) = self.pointer_world {
                            self.bars.push(Bar { horizontal: false, at: p.x });
                        }
                        ui.close();
                    }
                    if ui.button(tr("Full marker  Home")).clicked() {
                        self.show_whole_marker();
                        ui.close();
                    }
                }
            });
        }
    }

    // ---------- keyboard (classic marker-making keys) ----------

    fn keyboard(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() || self.nesting.is_some() {
            return;
        }
        let (events, now) = ctx.input(|i| (i.events.clone(), i.time));
        for e in events {
            match e {
                Event::Key { key, pressed: true, repeat, modifiers, .. } => self.on_key(key, modifiers, repeat, now),
                Event::Text(t) => {
                    for ch in t.chars() {
                        self.on_char(ch);
                    }
                }
                Event::Cut => self.pending = Pending::Close, // Ctrl+X quits
                _ => {}
            }
        }
    }

    fn on_char(&mut self, ch: char) {
        let t = self.target();
        match (ch, t) {
            ('.', Some(i)) => self.duplicate(i),
            ('*', Some(i)) => self.complete_duplication(i),
            ('/', _) => self.next_in_size(),
            ('+', Some(_)) => self.other_size(1),
            ('-', Some(_)) => self.other_size(-1),
            _ => {}
        }
    }

    fn on_key(&mut self, key: Key, mods: egui::Modifiers, repeat: bool, now: f64) {
        let t = self.target();
        let placed = self.selected.filter(|&i| self.marker.instances.get(i).is_some_and(|x| x.pos.is_some()));
        let dir = match key {
            Key::ArrowLeft => Some(Pt::new(-1.0, 0.0)),
            Key::ArrowRight => Some(Pt::new(1.0, 0.0)),
            Key::ArrowUp => Some(Pt::new(0.0, -1.0)),
            Key::ArrowDown => Some(Pt::new(0.0, 1.0)),
            _ => None,
        };
        if let (Some(d), Some(i)) = (dir, placed) {
            if mods.command {
                let s = if mods.shift { 10.0 } else { 1.0 };
                self.nudge(i, Pt::new(d.x * s, d.y * s));
            } else {
                self.pack(i, d, true);
            }
            return;
        }
        if mods.command {
            match key {
                Key::O => self.pending = Pending::Open,
                Key::E | Key::S => {
                    self.save(false);
                }
                Key::I => self.pending = Pending::Import,
                Key::T => self.export("plt"),
                Key::R => self.win.print = true,
                Key::H => self.win.help = true,
                Key::Z => self.undo(),
                Key::Y => self.redo(),
                _ => {}
            }
            return;
        }
        if repeat && !matches!(key, Key::Num3 | Key::Num9 | Key::Num2 | Key::Num4 | Key::Num6 | Key::Num8) {
            return;
        }
        let zero = self.zero_armed.take().is_some_and(|t0| now - t0 < 1.5);
        let step = (self.marker_rect.width() * 0.25, self.marker_rect.height() * 0.25);
        match key {
            Key::Num0 => self.zero_armed = Some(now),
            Key::Num7 if zero => self.reject_all(),
            Key::Num1 if zero => self.recover_last(),
            Key::Enter if zero => {
                if let Some(p) = self.pointer_world {
                    self.drop_held(p, true);
                }
            }
            Key::Num4 if zero => self.view.offset.x = 36.0,
            Key::Num6 if zero => self.view.offset.x = self.marker_rect.width() - 96.0 - self.marker.length() as f32 * self.view.scale,
            Key::Num8 if zero => self.view.offset.y = 34.0,
            Key::Num2 if zero => self.view.offset.y = self.marker_rect.height() - 30.0 - self.marker.fabric_width as f32 * self.view.scale,
            Key::Num4 => self.view.offset.x += step.0,
            Key::Num6 => self.view.offset.x -= step.0,
            Key::Num8 => self.view.offset.y += step.1,
            Key::Num2 => self.view.offset.y -= step.1,
            Key::Num1 => {
                if let Some(i) = placed {
                    self.previous_position(i)
                }
            }
            Key::Num5 | Key::R => {
                if let Some(i) = t {
                    self.rotate90(i)
                }
            }
            Key::Num9 => {
                if let Some(i) = t {
                    self.fine_rotate(i, 1.0)
                }
            }
            Key::Num3 => {
                if let Some(i) = t {
                    self.fine_rotate(i, -1.0)
                }
            }
            Key::Num7 | Key::Delete | Key::Backspace => {
                if let Some(i) = t {
                    self.reject(i)
                }
            }
            Key::X => {
                if let Some(i) = t {
                    self.symmetry(i, false)
                }
            }
            Key::Y => {
                if let Some(i) = t {
                    self.symmetry(i, true)
                }
            }
            Key::H | Key::V => {
                let horizontal = key == Key::H;
                if mods.shift {
                    self.bars.retain(|b| b.horizontal != horizontal);
                } else if let Some(p) = self.pointer_world {
                    self.bars.push(Bar { horizontal, at: if horizontal { p.y } else { p.x } });
                    self.status = "Work bar added. Shift+H / Shift+V removes them.".into();
                }
            }
            Key::F1 => self.cycle_group(if mods.shift { -1 } else { 1 }),
            Key::F2 => {
                self.spacing = if self.spacing == Spacing::Contact { Spacing::Gap } else { Spacing::Contact };
                self.status = format!("Spacing: {}.", if self.spacing == Spacing::Contact { "contact" } else { "gap" });
            }
            Key::F3 if mods.shift => self.prefs.show_end_bar = !self.prefs.show_end_bar,
            Key::F3 => {
                self.auto_lowering = !self.auto_lowering;
                self.status = format!("Lowering: {}.", if self.auto_lowering { "automatic" } else { "manual" });
            }
            Key::F4 if mods.shift => self.win.overlaps = true,
            Key::F5 if mods.shift => self.win.info = t.is_some(),
            Key::F5 => self.marriage(),
            Key::F10 => {
                self.pairing = true;
                self.status = "Pairing on: a left/right piece brings its pair along (F11 turns it off).".into();
            }
            Key::F11 => {
                self.pairing = false;
                self.status = "Pairing off.".into();
            }
            Key::F6 => {
                if let Some(i) = placed {
                    self.align_neighbour(i, !mods.shift)
                }
            }
            Key::F7 if mods.shift => self.show_whole_marker(),
            Key::F7 => self.zoom_mode = true,
            Key::F8 => {
                if let Some(i) = placed {
                    self.align_fabric(i)
                }
            }
            Key::F9 => self.start_job(Job::Finish),
            Key::P => self.chart_page = self.chart_page.saturating_sub(1),
            Key::O => self.chart_page = (self.chart_page + 1).min(self.chart_pages.saturating_sub(1)),
            Key::Home if mods.shift => self.show_full_width(),
            Key::Home => self.show_whole_marker(),
            Key::Escape => {
                if self.held.is_some() {
                    self.status = "Piece put back in the chart.".into();
                }
                self.held = None;
                self.selected = None;
                self.zoom_mode = false;
                self.zoom_start = None;
            }
            _ => {}
        }
    }

    // ---------- windows ----------

    fn windows(&mut self, ctx: &egui::Context) {
        let mut open = self.win.help;
        egui::Window::new(tr("Keyboard and mouse")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("help").num_columns(2).striped(true).show(ui, |ui| {
                for (k, v) in [
                    ("Click chart piece, click marker", "Take a piece and place it"),
                    ("Drag a piece", "Move it"),
                    ("Right click", "Piece menu / marker menu"),
                    ("Wheel · right or middle drag", "Zoom · pan"),
                    ("Arrow keys", "Pack the piece in that direction"),
                    ("Ctrl+Arrow · Ctrl+Shift+Arrow", "Nudge 1 mm · 10 mm"),
                    ("Num 5 (or R)", "Rotate 90°"),
                    ("Num 9 · Num 3", "Fine rotation + / −"),
                    ("X · Y", "Symmetry X · Y"),
                    ("Num 7 · 0 then 7", "Reject piece · reject all"),
                    ("Num 1 · 0 then 1", "Previous position · recover last rejected"),
                    (". · *", "Duplicate · complete duplication"),
                    ("/ · + · -", "Next piece same size · same piece next / previous size"),
                    ("0 then Enter", "Force placement (allow overlap)"),
                    ("F2 · F3", "Spacing contact/gap · lowering auto/manual"),
                    ("F6 · Shift+F6", "Align with nearest piece horizontally · vertically"),
                    ("F8", "Align on fabric centre / edges"),
                    ("H · V (Shift removes)", "Horizontal · vertical work bar"),
                    ("Shift+F3 · Shift+F4 · Shift+F5", "End bar · overlap check · piece info"),
                    ("F7 · Shift+F7 · Home", "Zoom window · zoom off · whole marker"),
                    ("Shift+Home", "Full width: the fabric fills the marker zone"),
                    ("F1 · Shift+F1 · P · O", "Chart group next/prev · chart page prev/next"),
                    ("Num 4/6/8/2 · 0 then 4/6/8/2", "Scroll · jump to start/end/top/bottom"),
                    ("F5 · Shift+click", "Marry selected pieces (divorce if married) · add a piece to the selection"),
                    ("F10 · F11", "Pairing on · off (left/right piece brings its pair)"),
                    ("F9", "Automatic finishing"),
                    ("Ctrl+O · Ctrl+E · Ctrl+I", "Open · save · import pieces"),
                    ("Ctrl+T · Ctrl+R · Ctrl+H", "Plot · print data · this help"),
                    ("Ctrl+Z · Ctrl+Y · Ctrl+X", "Undo · redo · quit"),
                ] {
                    ui.strong(tr(k));
                    ui.label(tr(v));
                    ui.end_row();
                }
            });
        });
        self.win.help = open;

        let mut open = self.win.about;
        egui::Window::new(tr("About Domino-Marker Making")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.heading(tr("Domino-Marker Making"));
            ui.label(tr(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
            ui.label(RichText::new(tr("Created by @mrtnbdnt")).color(theme::ACCENT));
            ui.label(tr("Open-source marker making for garment cutting rooms."));
            ui.label(tr("Reads DXF-AAMA pieces and AAMA markers; writes AAMA markers, DXF and HP-GL."));
            self.updates.settings(ui);
        });
        self.win.about = open;

        let mut open = self.win.generalities;
        egui::Window::new(tr("Marker generalities")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            let before = (self.marker.fabric_width, self.marker.gap, self.marker.rotation, self.marker.allow_flip, self.marker.name.clone());
            egui::Grid::new("gen").num_columns(2).show(ui, |ui| {
                ui.label(tr("Marker name"));
                ui.text_edit_singleline(&mut self.marker.name);
                ui.end_row();
                ui.label(tr("Fabric width"));
                ui.add(egui::DragValue::new(&mut self.marker.fabric_width).range(100.0..=6000.0).suffix(" mm"));
                ui.end_row();
                ui.label(tr("Gap between pieces"));
                ui.add(egui::DragValue::new(&mut self.marker.gap).range(0.0..=50.0).speed(0.1).suffix(" mm"));
                ui.end_row();
                ui.label(tr("Rotation allowed"));
                egui::ComboBox::from_id_salt("gen_rot").selected_text(tr(self.marker.rotation.label())).show_ui(ui, |ui| {
                    for r in [RotationRule::Fixed, RotationRule::Half, RotationRule::Quarter] {
                        ui.selectable_value(&mut self.marker.rotation, r, tr(r.label()));
                    }
                });
                ui.end_row();
                ui.label(tr("Symmetry (mirror) allowed"));
                ui.checkbox(&mut self.marker.allow_flip, tr(""));
                ui.end_row();
                ui.label(tr("Length"));
                ui.label(tr(&format!("{:.1} mm", self.marker.length())));
                ui.end_row();
                ui.label(tr("Efficiency"));
                ui.label(tr(&format!("{:.2} %", self.marker.efficiency())));
                ui.end_row();
                ui.label(tr("Pieces placed"));
                ui.label(tr(&format!("{} of {}", self.marker.placed_count(), self.marker.instances.len())));
                ui.end_row();
            });
            let after = (self.marker.fabric_width, self.marker.gap, self.marker.rotation, self.marker.allow_flip, self.marker.name.clone());
            if before != after {
                self.dirty = true;
            }
        });
        self.win.generalities = open;

        let mut open = self.win.prefs;
        egui::Window::new(tr("Preferences")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("prefs").num_columns(2).show(ui, |ui| {
                ui.label(tr("Automatic placement precision"));
                egui::ComboBox::from_id_salt("res").selected_text(tr(&format!("{} mm", self.nest_opts.resolution))).show_ui(ui, |ui| {
                    for r in [2.0, 3.0, 4.0, 6.0, 10.0] {
                        ui.selectable_value(&mut self.nest_opts.resolution, r, format!("{r} mm"));
                    }
                });
                ui.end_row();
                ui.label(tr("Placement order"));
                egui::ComboBox::from_id_salt("order")
                    .selected_text(match self.nest_opts.order {
                        Order::Area => tr("Largest first"),
                        Order::Length => tr("Longest first"),
                        Order::Width => tr("Widest first"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.nest_opts.order, Order::Area, tr("Largest first"));
                        ui.selectable_value(&mut self.nest_opts.order, Order::Length, tr("Longest first"));
                        ui.selectable_value(&mut self.nest_opts.order, Order::Width, tr("Widest first"));
                    });
                ui.end_row();
                ui.label(tr("Optimizer time limit"));
                ui.add(egui::DragValue::new(&mut self.prefs.optimize_secs).range(1..=300).suffix(" s"));
                ui.end_row();
                ui.label(tr("Fine rotation step"));
                ui.add(egui::DragValue::new(&mut self.prefs.fine_step).range(0.05..=15.0).speed(0.05).suffix("°"));
                ui.end_row();
                ui.label(tr("DXF units on import"));
                egui::ComboBox::from_id_salt("units").selected_text(tr(self.import_units.label())).show_ui(ui, |ui| {
                    for u in [Units::Auto, Units::Mm, Units::Cm, Units::Inch] {
                        ui.selectable_value(&mut self.import_units, u, tr(u.label()));
                    }
                });
                ui.end_row();
            });
        });
        self.win.prefs = open;

        if self.win.pieces {
            self.pieces_window(ctx);
        }

        let mut open = self.win.overlaps;
        let problems = self.marker.problems();
        let rules = self.marker.rule_problems();
        egui::Window::new(tr("Overlap check")).open(&mut open).collapsible(false).resizable(true).default_width(320.0).show(ctx, |ui| {
            let ruled: Vec<(usize, String)> = rules.iter().enumerate().filter_map(|(i, r)| r.clone().map(|r| (i, r))).collect();
            if !ruled.is_empty() {
                ui.colored_label(theme::WARN, tr(&format!("{} pieces break a fold or motif rule:", ruled.len())));
                for (i, why) in ruled {
                    ui.horizontal(|ui| {
                        ui.label(tr(&format!("{} — {why}", self.label(i))));
                        if ui.small_button(tr("Select")).clicked() {
                            self.selected = Some(i);
                            self.held = None;
                        }
                    });
                }
                ui.separator();
            }
            let bad: Vec<usize> = (0..problems.len()).filter(|&i| problems[i]).collect();
            if bad.is_empty() {
                ui.colored_label(theme::ACCENT, tr("✔ No piece overlaps another or leaves the fabric."));
            } else {
                ui.colored_label(PROBLEM, tr(&format!("{} pieces overlap or leave the fabric:", bad.len())));
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for i in bad {
                        ui.horizontal(|ui| {
                            ui.label(self.label(i));
                            if ui.small_button(tr("Select")).clicked() {
                                self.selected = Some(i);
                                self.held = None;
                            }
                            if ui.small_button(tr("Reject")).clicked() {
                                self.reject(i);
                            }
                        });
                    }
                });
            }
        });
        self.win.overlaps = open;

        let mut open = self.win.info;
        if let Some(i) = self.target() {
            egui::Window::new(tr("Piece information")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                let x = self.marker.instances[i].clone();
                let d = &self.marker.pieces[x.def];
                let bb = BBox::of(&self.marker.shape(i));
                egui::Grid::new("info").num_columns(2).striped(true).show(ui, |ui| {
                    for (k, v) in [
                        ("Piece", d.name.clone()),
                        ("Size", d.size.clone()),
                        ("Copy", format!("{} of {} ({} per garment)", x.copy + 1, d.quantity, d.per_garment.max(1))),
                        ("Area", format!("{:.1} cm²", d.area() / 100.0)),
                        ("Perimeter", format!("{:.1} cm", geom::perimeter(&d.outline) / 10.0)),
                        ("Size on marker", format!("{:.1} × {:.1} mm", bb.width(), bb.height())),
                        ("Rotation", format!("{}°", self.marker.angle_deg(i))),
                        ("Mirrored", if x.flipped { "yes".into() } else { "no".into() }),
                        ("Grain line", if d.grain.is_some() { "yes".into() } else { "none in file".into() }),
                        ("Position", x.pos.map(|p| format!("x {:.1} mm, y {:.1} mm", p.x, p.y)).unwrap_or("in the chart".into())),
                    ] {
                        ui.strong(tr(k));
                        // Names of the user's own stay as they are.
                        ui.label(if matches!(k, "Piece" | "Size") { v } else { tr(&v) });
                        ui.end_row();
                    }
                });
            });
        } else {
            open = false;
        }
        self.win.info = open;

        let mut open = self.win.print;
        egui::Window::new(tr("Print data")).open(&mut open).collapsible(false).resizable(true).default_width(420.0).show(ctx, |ui| {
            let text = tr_lines(&export::summary(&self.marker));
            ui.horizontal(|ui| {
                if ui.button(tr("Copy")).clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.status = "Marker data copied.".into();
                }
                if ui.button(tr("Save as text…")).clicked() {
                    self.export("txt");
                }
            });
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                ui.label(RichText::new(&text).monospace());
            });
        });
        self.win.print = open;
    }

    fn open_plx_dialog(&mut self) {
        if let Some(picked) = rfd::FileDialog::new().add_filter(tr("Diamino order or marker"), &["plx", "PLX"]).set_title(tr("Open Diamino order or marker")).pick_file() {
            self.open_plx(&picked, true);
        }
    }

    /// The DXF that Diamino's Edit > Export as DXF wrote for this marker, if it sits next to it
    /// (`NAME.dxf`, or `NAME-diamino.dxf`).
    fn diamino_dxf_for(path: &Path) -> Option<PathBuf> {
        let dir = path.parent()?;
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        [format!("{stem}.dxf"), format!("{stem}.DXF"), format!("{stem}-diamino.dxf")].into_iter().map(|n| dir.join(n)).find(|p| p.is_file())
    }

    /// Opens a Diamino marker or order: the `.PLX` gives positions and orientation; the piece
    /// shapes come from Diamino's model files next to it (`dxf_path` = None) or from the DXF that
    /// Diamino exported. Returns false (and leaves the current marker alone) if that fails, so the
    /// caller can try another way.
    fn open_diamino(&mut self, plx_path: &Path, dxf_path: Option<&Path>, report: bool) -> bool {
        let read = |p: &Path| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("{}: {e}", file_name(p)));
        let dir = plx_path.parent().map(Path::to_path_buf).unwrap_or_default();
        let result = read(plx_path).and_then(|plx| match dxf_path {
            Some(d) => read(d).and_then(|dxf| diamino::import(&plx, &dxf)),
            None => diamino::import_models(&plx, &diamino::models_in(&dir)),
        });
        match result {
            Ok(mut im) => {
                if let Some(link) = &mut im.marker.diamino {
                    link.folder = plx_path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                }
                self.set_marker(im.marker, None);
                self.status = format!(
                    "Opened Diamino marker {}: {} of {} copies placed, {:.3} m, {:.2} %. File > Save as Diamino marker writes your changes back. {}",
                    file_name(plx_path),
                    self.marker.placed_count(),
                    self.marker.instances.len(),
                    self.marker.length() / 1000.0,
                    self.marker.efficiency(),
                    im.warnings.join(" ")
                );
                // Pieces waiting in the chart are normal (an order); anything else is worth a look.
                let serious: Vec<&String> = im.warnings.iter().filter(|w| !w.ends_with("still in the chart")).collect();
                if !serious.is_empty() {
                    let text: Vec<&str> = serious.iter().map(|s| s.as_str()).collect();
                    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(tr("Diamino marker opened with warnings")).set_description(tr_lines(&text.join("\n"))).show();
                }
                true
            }
            Err(e) => {
                if report {
                    error_box("Diamino marker not opened", &e);
                }
                false
            }
        }
    }

    /// Writes the marker back into its Diamino `.PLX` (positions, turns, mirrors, length, efficiency).
    fn save_diamino(&mut self) {
        let Some(link) = &self.marker.diamino else { return };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let (text, notes) = match diamino::export(&self.marker, now) {
            Ok(r) => r,
            Err(e) => return error_box("Not saved for Diamino", &e),
        };
        let mut dialog = rfd::FileDialog::new()
            .add_filter(tr("Diamino marker"), &["PLX", "plx"])
            .set_file_name(format!("{}.PLX", safe_name(&self.marker.name)))
            .set_title(tr("Save as Diamino marker (keep it in the folder Diamino reads the models from)"));
        if !link.folder.is_empty() && Path::new(&link.folder).is_dir() {
            dialog = dialog.set_directory(&link.folder);
        }
        let Some(path) = dialog.save_file() else { return };
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.remember_saved();
                self.status = format!(
                    "Saved Diamino marker {}: length {:.3} m, efficiency {:.2} %. Open it in Diamino with File > Open. {}",
                    file_name(&path),
                    self.marker.length() / 1000.0,
                    self.marker.efficiency(),
                    notes.join(" ")
                );
                if !notes.is_empty() {
                    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(tr("Saved for Diamino, with notes")).set_description(tr_lines(&notes.join("\n"))).show();
                }
            }
            Err(e) => error_box("Not saved for Diamino", &e.to_string()),
        }
    }

    /// Opens a Diamino order: fabric width, spacing, the garments to cut and the background image.
    /// Piece shapes come from a DXF-AAMA export of each model, found next to the order
    /// (or, when `ask` is set, picked by the user).
    fn open_plx(&mut self, path: &Path, ask: bool) {
        // Diamino's model files next to the .PLX: the marker or order opens directly.
        if self.open_diamino(path, None, false) {
            return;
        }
        // Otherwise a placed marker with Diamino's DXF export next to it.
        if let Some(dxf) = Self::diamino_dxf_for(path) {
            if self.open_diamino(path, Some(&dxf), false) {
                return;
            }
        }
        let order = match plx::read(path) {
            Ok(o) => o,
            Err(e) => return error_box("Not opened", &e),
        };
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut m = Marker { name: order.name.clone(), fabric_width: order.fabric_width_mm.max(100.0), gap: order.spacing_mm, ..Default::default() };
        let mut notes: Vec<String> = Vec::new();
        for model in order.models() {
            // The model itself next to the order.
            let own = dir.join(format!("{}.MDL", model.trim()));
            if own.exists() {
                match modaros::import::open(&own) {
                    Ok(p) => {
                        for v in order.variants.iter().filter(|v| v.model == model) {
                            if let Err(e) = pattern::add_size(&mut m, &p, &v.size, v.quantity.max(1), &order.piece_names(v)) {
                                notes.push(format!("{model}: {e}"));
                            }
                        }
                    }
                    Err(e) => notes.push(e),
                }
                continue;
            }
            // DXF-AAMA export of the model: next to the order, or picked by the user.
            let guess = ["dxf", "DXF"].iter().map(|e| dir.join(format!("{model}.{e}"))).find(|p| p.exists());
            let file = guess.or_else(|| {
                if !ask {
                    return None;
                }
                rfd::FileDialog::new()
                    .add_filter(tr("DXF-AAMA"), &["dxf", "DXF"])
                    .set_directory(&dir)
                    .set_title(tr(&format!("DXF-AAMA export of model {model} (Cancel to skip)")))
                    .pick_file()
            });
            let Some(file) = file else {
                notes.push(format!("{model}: put {model}.MDL or its DXF-AAMA export next to the order"));
                continue;
            };
            match dxf::import_file(&file, self.import_units) {
                Ok(r) => {
                    for v in order.variants.iter().filter(|v| v.model == model) {
                        let sized: Vec<_> = r.pieces.iter().filter(|p| p.size.eq_ignore_ascii_case(&v.size)).cloned().collect();
                        let chosen = if sized.is_empty() && r.pieces.iter().all(|p| p.size.is_empty()) { r.pieces.clone() } else { sized };
                        if chosen.is_empty() {
                            notes.push(format!("{model}: size {} not found in {}", v.size, file_name(&file)));
                            continue;
                        }
                        let pieces: Vec<_> = chosen
                            .into_iter()
                            .map(|mut p| {
                                if p.size.is_empty() {
                                    p.size = v.size.clone();
                                }
                                p.quantity = p.quantity.max(1) * v.quantity;
                                p
                            })
                            .collect();
                        m.add_pieces(&pieces);
                        let n = m.pieces.len();
                        for p in &mut m.pieces[n - pieces.len()..] {
                            p.per_garment = (p.quantity / v.quantity.max(1)).max(1);
                        }
                    }
                }
                Err(e) => notes.push(format!("{model}: {e}")),
            }
        }
        if let Some(img) = &order.image {
            let original = PathBuf::from(&img.path);
            let local = original.file_name().map(|n| dir.join(n));
            let found = if original.exists() { Some(original) } else { local.filter(|p| p.exists()) };
            match found {
                Some(p) => {
                    m.background = Some(Background { path: p.display().to_string(), tile_w: img.width_mm, tile_h: img.height_mm, origin: Pt::new(img.x_mm, img.y_mm), opacity: 0.8 })
                }
                None => notes.push(format!("background image {} not found (copy it next to the order)", img.path)),
            }
        }
        self.set_marker(m, None);
        self.dirty = true;
        self.status = format!(
            "Order {}: {:.1} mm wide, spacing {:.1} mm, {} garments in {} sizes, {} pieces to place. {}",
            order.name,
            order.fabric_width_mm,
            order.spacing_mm,
            order.garments(),
            order.variants.len(),
            self.marker.instances.len(),
            notes.join("; ")
        );
        if ask && !notes.is_empty() {
            rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(tr("Order opened with gaps")).set_description(tr_lines(&notes.join("\n"))).show();
        }
    }

    fn add_marker_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter(tr("Markers (.dfm, AAMA .dxf)"), &["dfm", "dxf", "DXF"]).set_title(tr("Add marker at the end")).pick_file() else { return };
        let other = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")) {
            std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| dxf::parse(&dxf::decode(&b)).map_err(|e| e.to_string()))
                .and_then(|d| aama::import_marker(&d, self.import_units).map_err(|e| e.to_string()))
                .and_then(|r| r.map(|(m, _)| m).ok_or_else(|| "This DXF has pieces but no marker placements.".to_string()))
        } else {
            std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| Marker::from_json(&s))
        };
        match other {
            Ok(o) => {
                self.checkpoint();
                self.marker.append_marker(&o, self.dlg.add_marker_turn);
                self.tri_cache.clear();
                self.fit_pending = true;
                self.status = format!("Added {} ({} pieces) at the end. Length now {:.3} m.", file_name(&path), o.placed_count(), self.marker.length() / 1000.0);
            }
            Err(e) => error_box("Not added", &e),
        }
    }

    fn tool_dialogs(&mut self, ctx: &egui::Context) {
        self.setup_window(ctx);
        // Slicing.
        let mut open = self.dlg.slicing;
        egui::Window::new(tr("Slicing")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.dlg.slice_vertical, true, tr("Vertical (across the length)"));
                ui.selectable_value(&mut self.dlg.slice_vertical, false, tr("Horizontal"));
            });
            egui::Grid::new("slice").num_columns(2).show(ui, |ui| {
                ui.label(tr(if self.dlg.slice_vertical { "Line at x" } else { "Line at y" }));
                ui.add(egui::DragValue::new(&mut self.dlg.slice_at).speed(1.0).suffix(" mm"));
                ui.end_row();
                ui.label(tr("Gap (negative closes)"));
                ui.add(egui::DragValue::new(&mut self.dlg.slice_amount).speed(1.0).suffix(" mm"));
                ui.end_row();
            });
            if let Some(b) = self.bars.iter().rev().find(|b| b.horizontal != self.dlg.slice_vertical) {
                if ui.small_button(tr(&format!("Use the last work bar ({:.1} mm)", b.at))).clicked() {
                    self.dlg.slice_at = b.at;
                }
            }
            if ui.button(tr("Apply")).clicked() {
                self.checkpoint();
                let n = self.marker.insert_gap(self.dlg.slice_at, self.dlg.slice_amount, self.dlg.slice_vertical);
                self.status = format!("Slicing: {n} pieces moved by {:.1} mm.", self.dlg.slice_amount);
            }
        });
        self.dlg.slicing = open;

        // Cut piece.
        let mut open = self.dlg.cut;
        if let Some(i) = self.target().filter(|_| open) {
            egui::Window::new(tr("Cut piece")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(RichText::new(self.label(i)).strong());
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.dlg.cut_across, true, tr("Across the grain"));
                    ui.selectable_value(&mut self.dlg.cut_across, false, tr("Along the grain"));
                });
                egui::Grid::new("cut").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Cut position"));
                    ui.add(egui::Slider::new(&mut self.dlg.cut_at_pct, 5.0..=95.0).suffix(" %"));
                    ui.end_row();
                    ui.label(tr("Seam allowance added each side"));
                    ui.add(egui::DragValue::new(&mut self.dlg.cut_seam).range(0.0..=50.0).speed(0.5).suffix(" mm"));
                    ui.end_row();
                });
                if ui.button(tr("Cut")).clicked() {
                    let d = self.marker.instances[i].def;
                    let b = BBox::of(&self.marker.pieces[d].outline);
                    let at = if self.dlg.cut_across { b.width() } else { b.height() } * self.dlg.cut_at_pct / 100.0;
                    let before = self.marker.clone();
                    match self.marker.cut_piece(d, self.dlg.cut_across, at, self.dlg.cut_seam) {
                        Ok(_) => {
                            self.undo.push(before);
                            self.redo.clear();
                            self.dirty = true;
                            self.reset_interaction();
                            self.status = "Piece cut in two; every copy was replaced by its two parts.".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
        } else {
            open = false;
        }
        self.dlg.cut = open;

        // Fuse block.
        let mut open = self.dlg.fuse;
        if let Some(i) = self.target().filter(|_| open) {
            egui::Window::new(tr("Fuse block")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(RichText::new(self.label(i)).strong());
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.dlg.fuse_shape, BlockShape::Rectangle, tr("Rectangle"));
                    ui.selectable_value(&mut self.dlg.fuse_shape, BlockShape::Convex, tr("Convex"));
                    ui.selectable_value(&mut self.dlg.fuse_shape, BlockShape::Adjusted, tr("Adjusted"));
                });
                egui::Grid::new("fuse").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Margin around the piece"));
                    ui.add(egui::DragValue::new(&mut self.dlg.fuse_margin).range(0.0..=100.0).speed(0.5).suffix(" mm"));
                    ui.end_row();
                    ui.label(tr("Shrinkage along the grain"));
                    ui.add(egui::DragValue::new(&mut self.dlg.fuse_shrink_x).range(-10.0..=20.0).speed(0.1).suffix(" %"));
                    ui.end_row();
                    ui.label(tr("Shrinkage across the grain"));
                    ui.add(egui::DragValue::new(&mut self.dlg.fuse_shrink_y).range(-10.0..=20.0).speed(0.1).suffix(" %"));
                    ui.end_row();
                });
                ui.checkbox(&mut self.dlg.fuse_replace, tr("Replace the piece by its block in this marker"));
                if ui.button(tr("Make block")).clicked() {
                    let d = self.marker.instances[i].def;
                    let before = self.marker.clone();
                    let r = self.marker.fuse_block(d, self.dlg.fuse_shape, self.dlg.fuse_margin, self.dlg.fuse_shrink_x, self.dlg.fuse_shrink_y, self.dlg.fuse_replace);
                    match r {
                        Ok(_) => {
                            self.undo.push(before);
                            self.redo.clear();
                            self.dirty = true;
                            self.reset_interaction();
                            self.status = "Fuse block made. Check overlaps (Shift+F4): blocks are bigger than the pieces.".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
        } else {
            open = false;
        }
        self.dlg.fuse = open;

        // Analogies.
        let mut open = self.dlg.analogy;
        let mut run: Option<bool> = None; // Some(true) = size, Some(false) = width
        egui::Window::new(tr("Analogies")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.strong(tr("Size analogy"));
            ui.label(tr("Every piece in one size is replaced by the same piece in another size, in the same place."));
            let sizes = self.marker.sizes();
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("an_from").selected_text(self.dlg.analogy_from.clone()).show_ui(ui, |ui| {
                    for s in &sizes {
                        ui.selectable_value(&mut self.dlg.analogy_from, s.clone(), s);
                    }
                });
                ui.label(tr("to"));
                egui::ComboBox::from_id_salt("an_to").selected_text(self.dlg.analogy_to.clone()).show_ui(ui, |ui| {
                    for s in &sizes {
                        ui.selectable_value(&mut self.dlg.analogy_to, s.clone(), s);
                    }
                });
                if ui.button(tr("Apply")).clicked() {
                    run = Some(true);
                }
            });
            ui.separator();
            ui.strong(tr("Fabric analogy"));
            ui.label(tr("The same marker on a fabric of another width."));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.dlg.analogy_width).range(100.0..=6000.0).suffix(" mm"));
                if ui.button(tr("Apply")).clicked() {
                    run = Some(false);
                }
            });
            ui.label(RichText::new(tr("Pieces that no longer fit go back to the chart and are placed again automatically.")).small().color(theme::TEXT_DIM));
        });
        self.dlg.analogy = open;
        if let Some(size) = run {
            self.checkpoint();
            let msg = if size {
                let (n, missing) = self.marker.size_analogy(&self.dlg.analogy_from.clone(), &self.dlg.analogy_to.clone());
                let mut m = format!("Size analogy: {n} copies changed to size {}.", self.dlg.analogy_to);
                if !missing.is_empty() {
                    m.push_str(&format!(" Not in that size: {}.", missing.join(", ")));
                }
                m
            } else {
                self.marker.fabric_width = self.dlg.analogy_width;
                format!("Fabric analogy: width {:.1} mm.", self.dlg.analogy_width)
            };
            self.reset_interaction();
            nest::compact(&mut self.marker, 2);
            let back = self.marker.reject_problems();
            self.status = format!("{msg} {back} pieces did not fit and are placed again.");
            if back > 0 {
                self.start_job(Job::Finish);
            }
        }

        // Motif repeat.
        let mut open = self.dlg.motif;
        let mut apply = false;
        egui::Window::new(tr("Stripe / check repeat")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(tr("Pieces with a motif point (Motif tools menu) are placed so that point sits on the repeat."));
            let e = &mut self.dlg.motif_edit;
            egui::Grid::new("motif").num_columns(2).show(ui, |ui| {
                ui.label(tr("Repeat along the length (0 for none)"));
                ui.add(egui::DragValue::new(&mut e.repeat_x).range(0.0..=2000.0).speed(0.5).suffix(" mm"));
                ui.end_row();
                ui.label(tr("Repeat across the width (0 for none)"));
                ui.add(egui::DragValue::new(&mut e.repeat_y).range(0.0..=2000.0).speed(0.5).suffix(" mm"));
                ui.end_row();
                ui.label(tr("First stripe at x / y"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut e.origin.x).speed(0.5).suffix(" mm"));
                    ui.add(egui::DragValue::new(&mut e.origin.y).speed(0.5).suffix(" mm"));
                });
                ui.end_row();
                ui.label(tr("Tolerance"));
                ui.add(egui::DragValue::new(&mut e.tolerance).range(0.0..=20.0).speed(0.1).suffix(" mm"));
                ui.end_row();
            });
            if ui.button(tr("Apply")).clicked() {
                apply = true;
            }
        });
        self.dlg.motif = open;
        if apply {
            self.checkpoint();
            self.marker.motif = Some(self.dlg.motif_edit.clone());
            self.status = "Stripe / check repeat set. Misplaced motif pieces are outlined orange.".into();
        }

        // Background image.
        let mut open = self.dlg.background;
        let mut apply = None;
        egui::Window::new(tr("Background image")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            let b = &mut self.dlg.bg_edit;
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut b.path).desired_width(260.0).hint_text(tr("PNG, JPG or BMP of the fabric")));
                if ui.button(tr("Browse…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter(tr("Images"), &["png", "jpg", "jpeg", "bmp"]).pick_file() {
                        b.path = p.display().to_string();
                    }
                }
            });
            egui::Grid::new("bg").num_columns(2).show(ui, |ui| {
                ui.label(tr("One repeat of the image is"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut b.tile_w).range(1.0..=5000.0).suffix(tr(" mm long")));
                    ui.add(egui::DragValue::new(&mut b.tile_h).range(1.0..=5000.0).suffix(tr(" mm wide")));
                });
                ui.end_row();
                ui.label(tr("Start at x / y"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut b.origin.x).speed(0.5).suffix(" mm"));
                    ui.add(egui::DragValue::new(&mut b.origin.y).speed(0.5).suffix(" mm"));
                });
                ui.end_row();
                ui.label(tr("Strength"));
                ui.add(egui::Slider::new(&mut b.opacity, 0.1..=1.0));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Show")).clicked() {
                    apply = Some(true);
                }
                if ui.button(tr("Remove")).clicked() {
                    apply = Some(false);
                }
            });
        });
        self.dlg.background = open;
        match apply {
            Some(true) => {
                self.marker.background = Some(self.dlg.bg_edit.clone());
                self.bg_error = None;
                self.dirty = true;
            }
            Some(false) => {
                self.marker.background = None;
                self.dirty = true;
            }
            None => {}
        }
    }

    fn pieces_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let before = self.marker.clone();
        let mut changed = false;
        let mut pick = None;
        let mut remove = None;
        let plies = self.marker.fabric.plies();
        egui::Window::new(tr("Additions / deletions")).open(&mut open).resizable(true).default_width(640.0).show(ctx, |ui| {
            if self.marker.pieces.is_empty() {
                ui.label(tr("No pieces yet. Use File > Import pieces."));
                return;
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                egui::Grid::new("piece_grid").striped(true).num_columns(10).show(ui, |ui| {
                    for h in ["Piece", "Size", "Qty", "Per garment", "L/R pairs", "On fold", "Group", "Motif", "Cut", ""] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for d in 0..self.marker.pieces.len() {
                        let color = self.size_color(d);
                        let placed = self.marker.instances.iter().filter(|x| x.def == d && x.pos.is_some()).count();
                        let p = &mut self.marker.pieces[d];
                        ui.horizontal(|ui| {
                            let (r, painter) = ui.allocate_painter(Vec2::splat(10.0), Sense::hover());
                            painter.rect_filled(r.rect, 2.0, color);
                            ui.label(&p.name);
                        });
                        ui.label(&p.size);
                        let q = ui.add(egui::DragValue::new(&mut p.quantity).range(0..=999));
                        let g = ui.add(egui::DragValue::new(&mut p.per_garment).range(1..=99));
                        let pr = ui.checkbox(&mut p.pairs, tr("")).on_hover_text(tr("Every second copy is mirrored (left/right on a face-up spread)"));
                        let f = ui.checkbox(&mut p.on_fold, tr("")).on_hover_text(tr("Half piece cut on the fold: on folded or tubular fabric it must touch the fold"));
                        let gr = ui.add(egui::TextEdit::singleline(&mut p.group).desired_width(60.0)).on_hover_text(tr("Chart group name"));
                        ui.label(if p.motif_point.is_some() { "✔" } else { "" });
                        let total = p.quantity;
                        if q.changed() || pr.changed() || g.changed() || f.changed() || gr.changed() {
                            changed = true;
                            self.marker.sync_instances(d);
                        }
                        let cut = placed as u32 * plies;
                        let txt = format!("{cut}/{total}");
                        if cut >= total {
                            ui.label(txt);
                        } else {
                            ui.colored_label(theme::WARN, txt);
                        }
                        ui.horizontal(|ui| {
                            if ui.small_button(tr("Take")).on_hover_text(tr("Take the next copy to place by hand")).clicked() {
                                pick = Some(d);
                            }
                            if ui.small_button(tr("✖")).on_hover_text(tr("Delete this piece from the marker")).clicked() {
                                remove = Some(d);
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        });
        if changed {
            self.undo.push(before);
            self.redo.clear();
            self.dirty = true;
            self.held = None;
            self.history.clear();
            self.selected = self.selected.filter(|&i| i < self.marker.instances.len());
        }
        if let Some(d) = pick {
            self.pick_next_copy(d);
        }
        if let Some(d) = remove {
            self.checkpoint();
            self.marker.remove_piece(d);
            self.reset_interaction();
        }
        self.win.pieces = open;
    }

    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        if matches!(self.pending, Pending::None) {
            return;
        }
        if !self.dirty {
            self.run_pending(ctx);
            return;
        }
        let mut choice = None;
        egui::Window::new(tr("Unsaved changes")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(tr("This marker has changes that are not saved."));
            ui.horizontal(|ui| {
                if ui.button(tr("Save")).clicked() {
                    choice = Some(1);
                }
                if ui.button(tr("Don't save")).clicked() {
                    choice = Some(2);
                }
                if ui.button(tr("Cancel")).clicked() {
                    choice = Some(0);
                }
            });
        });
        match choice {
            Some(1) => {
                if self.save(false) {
                    self.run_pending(ctx);
                }
            }
            Some(2) => {
                self.dirty = false;
                self.run_pending(ctx);
            }
            Some(_) => self.pending = Pending::None,
            None => {}
        }
    }

    fn run_pending(&mut self, ctx: &egui::Context) {
        match std::mem::replace(&mut self.pending, Pending::None) {
            Pending::New => self.new_marker(),
            Pending::Open => self.open_dialog(),
            Pending::Import => self.import_dialog(false),
            Pending::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Pending::None => {}
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.05, 0.10, 0.17, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        theme::paint_backdrop(ctx);
        self.poll_job(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.dirty {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.pending = Pending::Close;
        }
        let shot = ctx.input(|i| i.raw.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(img) = shot {
            if std::mem::take(&mut self.shot_requested) {
                self.save_png(&img, ctx.pixels_per_point());
            }
        }

        let title = format!(
            "{}{} — Domino-Marker Making",
            if self.dirty { "• " } else { "" },
            self.file.as_ref().map(|p| file_name(p)).unwrap_or_else(|| self.marker.name.clone())
        );
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        self.keyboard(ctx);
        let problems = self.marker.problems();
        let rules = self.marker.rule_problems();
        let n_problems = problems.iter().filter(|b| **b).count() + rules.iter().filter(|r| r.is_some()).count();

        self.functions(ctx);
        self.menu(ctx);
        self.chart(ctx);
        self.data_zone(ctx);
        self.status_line(ctx, n_problems);
        egui::CentralPanel::default().frame(theme::marker_zone()).show(ctx, |ui| self.canvas(ui, &problems, &rules));
        self.windows(ctx);
        self.tool_dialogs(ctx);
        self.unsaved_dialog(ctx);
        self.updates.show(ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.updates.finish();
    }
}

/// A data-zone label, right-aligned. `boxed` draws Diamino-style framed captions (Length, Width, Effic.).
/// The outline of a piece as lines. Where it turns straight back on itself (an inner line drawn there
/// and back) the line is broken, because egui draws such a corner as a spike right across the screen.
fn outline_shapes(p: &[Pos2], stroke: Stroke) -> Vec<Shape> {
    let n = p.len();
    let turns_back = |k: usize| {
        let (a, b) = ((p[k] - p[(k + n - 1) % n]).normalized(), (p[(k + 1) % n] - p[k]).normalized());
        a.dot(b) < -0.999
    };
    let cuts: Vec<usize> = (0..n).filter(|&k| turns_back(k)).collect();
    if cuts.is_empty() {
        return vec![Shape::closed_line(p.to_vec(), stroke)];
    }
    (0..cuts.len())
        .map(|c| {
            let (from, to) = (cuts[c], if c + 1 < cuts.len() { cuts[c + 1] } else { cuts[0] + n });
            Shape::line((from..=to).map(|k| p[k % n]).collect(), stroke)
        })
        .collect()
}

fn tag(ui: &mut egui::Ui, text: &str, boxed: bool) {
    let text = &tr(text);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(54.0, 22.0), Sense::hover());
    let p = ui.painter();
    if boxed {
        p.rect(rect, CornerRadius::same(5), Color32::from_white_alpha(8), Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
        p.text(rect.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(12.5), theme::TEXT_DIM);
    } else {
        p.text(rect.right_center() - Vec2::new(2.0, 0.0), Align2::RIGHT_CENTER, text, FontId::proportional(12.5), theme::TEXT);
    }
}

fn unit(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(tr(text)).size(12.0).color(theme::TEXT_DIM));
}

/// A piece-line field: shows the value, or a faint hint of what goes there when empty.
fn piece_field(ui: &mut egui::Ui, size: Vec2, value: &str, hint: &str) {
    let resp = value_box(ui, size, value, Align2::LEFT_CENTER, Sense::hover());
    if value.is_empty() {
        ui.painter().text(resp.rect.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, hint, FontId::proportional(11.5), Color32::from_white_alpha(60));
    }
}

/// A centred caption in the function column.
fn caption(ui: &mut egui::Ui, text: &str) {
    ui.vertical_centered(|ui| ui.label(RichText::new(tr(text)).size(11.5).color(theme::TEXT_DIM)));
}

/// A read-only value box in the glass style (the data zone's fields and the spinner values).
fn value_box(ui: &mut egui::Ui, size: Vec2, text: &str, align: Align2, sense: Sense) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hover = sense.senses_click() && resp.hovered();
    let stroke = if hover { Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.8)) } else { Stroke::new(1.0, Color32::from_white_alpha(34)) };
    ui.painter().rect(rect, CornerRadius::same(5), theme::FIELD, stroke, StrokeKind::Inside);
    let pos = match align.x() {
        Align::Min => Pos2::new(rect.left() + 6.0, rect.center().y),
        Align::Max => Pos2::new(rect.right() - 6.0, rect.center().y),
        Align::Center => rect.center(),
    };
    let clip = ui.painter().with_clip_rect(rect.shrink(2.0));
    clip.text(pos, align, text, FontId::proportional(12.5), theme::TEXT);
    resp
}

/// ◀ [value] ▶. Returns -1 / +1 when an arrow was clicked, and the value box's response.
fn spinner(ui: &mut egui::Ui, w: f32, text: &str, tip_prev: &str, tip_next: &str, tip_value: &str) -> (i32, egui::Response) {
    let h = 28.0;
    let arrow = Vec2::new(26.0, h);
    let mut step = 0;
    let mid = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if tool_button(ui, arrow, Glyph::Left, tip_prev, true, false) {
                step = -1;
            }
            let mid = value_box(ui, Vec2::new(w - 2.0 * arrow.x - 8.0, h), text, Align2::CENTER_CENTER, Sense::click()).on_hover_text(tr(tip_value));
            if tool_button(ui, arrow, Glyph::Right, tip_next, true, false) {
                step = 1;
            }
            mid
        })
        .inner;
    (step, mid)
}

/// One row of equal tool buttons. `cell` is (width, height); returns the index clicked.
fn tool_row(ui: &mut egui::Ui, cell: (f32, f32), tools: &[(Glyph, &str, bool, bool)]) -> Option<usize> {
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = TOOL_GAP;
        for (k, &(g, tip, enabled, on)) in tools.iter().enumerate() {
            if tool_button(ui, Vec2::new(cell.0, cell.1), g, tip, enabled, on) {
                hit = Some(k);
            }
        }
    });
    hit
}

/// A square glass tool button with a drawn icon. `on` lights it up (a mode or option that is active).
fn tool_button(ui: &mut egui::Ui, size: Vec2, g: Glyph, tip: &str, enabled: bool, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let fill = if on {
        theme::ACCENT.gamma_multiply(0.26)
    } else if pressed {
        Color32::from_white_alpha(44)
    } else if hovered {
        Color32::from_white_alpha(30)
    } else {
        Color32::from_white_alpha(14)
    };
    let stroke = if on {
        Stroke::new(1.5, theme::ACCENT)
    } else if hovered {
        Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.8))
    } else {
        Stroke::new(1.0, Color32::from_white_alpha(34))
    };
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(6), fill, stroke, StrokeKind::Inside);
    theme::sheen(painter, rect.shrink(2.0));
    let mut icon = painter.clone();
    if !enabled {
        icon.multiply_opacity(0.45);
    }
    glyph::paint(&icon, rect.shrink(rect.width().min(rect.height()) * 0.07), g);
    let resp = resp.on_hover_text(tr(tip));
    enabled && resp.clicked()
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if t.trim().is_empty() { "marker".into() } else { t }
}

fn error_box(title: &str, msg: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(tr(title)).set_description(tr_lines(&tr(msg))).show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use domino::dxf::RawPiece;

    /// Two sizes, two 100 mm squares each, placed 200 mm apart.
    fn app() -> App {
        let sq = vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0), Pt::new(100.0, 100.0), Pt::new(0.0, 100.0)];
        let raw = |size: &str| RawPiece { name: "SQ".into(), size: size.into(), quantity: 2, outline: sq.clone(), grain: None };
        let mut m = Marker { fabric_width: 100.0, gap: 0.0, ..Default::default() };
        m.add_pieces(&[raw("S"), raw("L")]);
        for (k, x) in m.instances.iter_mut().enumerate() {
            x.pos = Some(Pt::new(50.0 + 200.0 * k as f64, 0.0));
        }
        let mut a = App::new(None);
        a.set_marker(m, None);
        a
    }

    fn xs(a: &App) -> Vec<Option<f64>> {
        a.marker.instances.iter().map(|x| x.pos.map(|p| p.x.round())).collect()
    }

    #[test]
    fn restore_saved_undoes_every_move_since_saving() {
        let mut a = app();
        let start = xs(&a);
        a.reject_all();
        assert_eq!(a.marker.placed_count(), 0);
        a.restore_saved();
        assert_eq!(xs(&a), start);
        // Another piece list: the saved positions no longer apply.
        a.marker.duplicate(0);
        assert!(!a.can_restore_saved());
    }

    #[test]
    fn reject_group_only_takes_the_shown_size() {
        let mut a = app();
        a.chart_group = Some("L".into());
        a.reject_group();
        for x in &a.marker.instances {
            assert_eq!(x.pos.is_some(), a.marker.pieces[x.def].size == "S");
        }
    }

    #[test]
    fn shaker_works_on_a_zone_or_the_selection() {
        let mut a = app();
        a.shaker_zone(); // no bar yet: only explains itself
        assert_eq!(xs(&a), [50.0, 250.0, 450.0, 650.0].map(Some));
        a.bars.push(Bar { horizontal: false, at: 400.0 });
        a.shaker_zone();
        assert_eq!(xs(&a), [50.0, 250.0, 350.0, 450.0].map(Some));
        a.selected = Some(0);
        a.shaker_selected();
        assert_eq!(xs(&a), [0.0, 250.0, 350.0, 450.0].map(Some));
    }

    #[test]
    fn bar_buttons_toggle_one_direction() {
        let mut a = app();
        a.toggle_bar(false);
        a.toggle_bar(true);
        assert_eq!(a.bars.len(), 2);
        a.toggle_bar(false);
        assert!(a.bars.len() == 1 && a.bars[0].horizontal);
    }

    #[test]
    fn chart_keeps_placed_pieces_with_count_zero() {
        let mut a = app();
        assert_eq!(a.chart_pieces(), [(0, 0), (1, 0)], "all placed: still listed");
        a.reject(0);
        assert_eq!(a.chart_pieces(), [(0, 1), (1, 0)]);
        a.chart_group = Some("L".into());
        assert_eq!(a.chart_pieces(), [(1, 0)]);
    }

    #[test]
    fn marker_fills_the_zone_and_follows_the_window() {
        let zone = |w: f32, h: f32| Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
        let filled = |a: &App, h: f32| a.view.scale * a.marker.fabric_width as f32 / h;
        let mut a = app();
        a.update_fit(zone(1200.0, 500.0));
        assert!(filled(&a, 500.0) > 0.8, "fabric width fills the zone on opening");
        // Window maximised.
        a.update_fit(zone(1800.0, 900.0));
        assert!(filled(&a, 900.0) > 0.8, "still fills it in a larger window");
        // The user's own zoom is kept.
        a.zoom_by(0.5);
        let own = a.view.scale;
        a.update_fit(zone(1200.0, 500.0));
        assert_eq!(a.view.scale, own);
        // Home: the whole marker, 750 mm shown as at least 1000 mm.
        a.show_whole_marker();
        a.update_fit(zone(1200.0, 500.0));
        assert!(a.view.scale * 1000.0 <= 1200.0);
    }

    #[test]
    fn outline_is_broken_where_it_turns_straight_back() {
        let line = Stroke::new(1.0, Color32::BLACK);
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| Pos2::new(x, y));
        assert_eq!(outline_shapes(&square, line).len(), 1);
        // The same square with an inner line from (5, 0) up to (5, 4) and back.
        let spur = [(0.0, 0.0), (5.0, 0.0), (5.0, 4.0), (5.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| Pos2::new(x, y));
        let shapes = outline_shapes(&spur, line);
        assert_eq!(shapes.len(), 1);
        let Shape::Path(path) = &shapes[0] else { panic!("expected a line") };
        assert!(!path.closed);
        assert_eq!((path.points.len(), path.points[0], path.points[7]), (8, spur[2], spur[2]));
    }
}
