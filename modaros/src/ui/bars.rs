//! The bars around the desk, and the small windows.

use super::{button, describe, Chosen, FONT};
use crate::app::{App, Tool};
use crate::blank::{read_sizes, RANGES};
use crate::catalog::is_ready;
use crate::glyph;
use crate::lang::tr;
use crate::layout::{cells, Zones, STATE};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};

/// Name, shortcut, command, and whether the button opens a list.
type StateButton = (&'static str, &'static str, &'static str, bool);
const STATE_BUTTONS: [[StateButton; 5]; 2] = [
    [
        ("Notch Tools", "u", "list_notches", false),
        ("No Mark", "", "mark", true),
        ("Step", "", "sizes_grading", true),
        ("Other Axis", "", "other_axis", true),
        ("1- Grading", "", "default", true),
    ],
    [
        ("Curve Points", "P", "curve_points", false),
        ("Print", "~c", "print", false),
        ("Cut Piece", "~F9", "cut_piece", false),
        ("FPattern", "^P", "fpattern", false),
        ("User Arrangement", "", "user_arrangement", false),
    ],
];

pub fn show(app: &mut App, ui: &mut Ui, z: &Zones) -> Chosen {
    let mut chosen = None;
    let p = ui.painter().clone();
    theme::glass(&p, z.logo, Color32::from_white_alpha(22), 8);
    glyph::paint(&p, z.logo.shrink(3.0), "logo");
    p.text(z.mode.center() + vec2(0.0, -1.0), Align2::CENTER_CENTER, tr("EXPERT"), FontId::proportional(14.0), theme::RED);

    // What is under the cursor: object, sheet, size, position.
    let under = super::desk::under_cursor(app, ui);
    let first = if under[0].is_empty() { "1".to_string() } else { under[0].clone() };
    for (n, r) in z.fields.iter().enumerate() {
        theme::glass(&p, *r, if n == 0 { theme::FIELD } else { Color32::from_white_alpha(38) }, 3);
        let text = if n == 0 { &first } else { &under[n] };
        ui.painter_at(*r).text(r.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, tr(text), FONT, theme::TEXT);
    }
    theme::glass(&p, z.info, theme::FIELD, 3);

    scroll_bars(app, ui, z);
    if button(ui, z.all_sheets, "Z", "", true, false).clicked() {
        app.fit_all();
    }

    if app.bars.state {
        theme::glass(&p, z.active, theme::ACCENT.gamma_multiply(0.75), 8);
        let icon = match app.tool {
            Tool::ZoomBox => "zoom_box",
            Tool::Reshape => "reshape",
            Tool::Grade => "control",
            Tool::Equate(_) => "equate",
            Tool::Insert => "insert_point",
            Tool::Delete => "deletion",
            Tool::Notch => "notches_notch",
            Tool::Straight(_) => "straight",
            Tool::Curve => "semi_circular",
            Tool::Seam => "line_seam",
            Tool::Attach(_) => "attach",
            Tool::Detach => "detach",
            Tool::CutOut => "piece_seam",
            Tool::Grain(_) => "industrialisation_axis",
            Tool::Compare => "assistant",
            _ => "hand",
        };
        glyph::paint(&p, z.active.shrink(6.0), icon);
        for (n, row) in STATE_BUTTONS.iter().enumerate() {
            for (r, (name, key, id, list)) in cells(z.state[n], STATE[n]).into_iter().zip(row) {
                let resp = button(ui, r, name, key, is_ready(id), app.is_on(id) == Some(true));
                if *list {
                    let b = Rect::from_center_size(pos2(r.right() - 12.0, r.center().y), vec2(10.0, 4.0));
                    p.rect_stroke(b, 1.0, egui::Stroke::new(1.0, theme::TEXT_DIM), egui::StrokeKind::Inside);
                }
                if resp.hovered() {
                    app.help = describe(name, key, id);
                }
                if resp.clicked() {
                    chosen = Some(id.to_string());
                }
            }
        }
    }
    if app.bars.help {
        theme::glass(&p, z.help, Color32::from_white_alpha(30), 3);
        let text = if !app.help.is_empty() {
            &app.help
        } else if app.pattern().sheets.is_empty() {
            "Open a model or make a new sheet."
        } else {
            ""
        };
        ui.painter_at(z.help).text(z.help.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, tr(text), FONT, theme::TEXT);
    }
    chosen
}

/// The bars cover everything on the desk plus what is on view.
fn scroll_bars(app: &mut App, ui: &mut Ui, z: &Zones) {
    let d = app.desk;
    let (lo, hi) = (app.view.to_model(d, d.left_bottom()), app.view.to_model(d, d.right_top()));
    let (mut min, mut max) = (lo, hi);
    for s in app.shown() {
        let b = s.placed();
        min = crate::geom::Pt::new(min.x.min(b.min.x), min.y.min(b.min.y));
        max = crate::geom::Pt::new(max.x.max(b.max.x), max.y.max(b.max.y));
    }
    for (across, bar) in [(true, z.scroll_h), (false, z.scroll_v)] {
        theme::glass(ui.painter(), bar, theme::FIELD, 4);
        let len = if across { bar.width() } else { bar.height() };
        let arrow = 13.0;
        let track = len - 2.0 * arrow;
        let (total, start, size) = if across { (max.x - min.x, lo.x - min.x, hi.x - lo.x) } else { (max.y - min.y, max.y - hi.y, hi.y - lo.y) };
        let part = |from: f32, to: f32| {
            if across {
                Rect::from_min_max(bar.min + vec2(from, 1.0), pos2(bar.left() + to, bar.bottom() - 1.0))
            } else {
                Rect::from_min_max(bar.min + vec2(1.0, from), pos2(bar.right() - 1.0, bar.top() + to))
            }
        };
        let k = track as f64 / total.max(1e-9);
        let a = arrow + (start * k) as f32;
        let thumb = part(a, (a + (size * k) as f32).max(a + 12.0).min(len - arrow));
        let r = ui.interact(thumb, ui.id().with(("thumb", across)), Sense::drag());
        theme::glass(ui.painter(), thumb, Color32::from_white_alpha(if r.hovered() || r.dragged() { 90 } else { 60 }), 4);
        let mut go = 0.0;
        if r.dragged() {
            let move_by = if across { r.drag_delta().x } else { r.drag_delta().y };
            go = move_by as f64 / k;
        }
        for (end, sign) in [(part(0.0, arrow), -1.0), (part(len - arrow, len), 1.0)] {
            let r = ui.interact(end, ui.id().with(("arrow", across, sign > 0.0)), Sense::click());
            let c = end.center();
            let dir = if across { vec2(sign, 0.0) } else { vec2(0.0, sign) } * 3.5;
            let side = vec2(dir.y, dir.x);
            ui.painter().add(egui::Shape::closed_line(vec![c + dir, c - dir + side, c - dir - side], egui::Stroke::new(1.0, theme::TEXT)));
            if r.clicked() {
                go = sign as f64 * size * 0.1;
            }
        }
        if across {
            app.view.center.x += go;
        } else {
            app.view.center.y -= go;
        }
    }
}

/// The window for how many of each piece a garment needs.
fn quantities(app: &mut App, ctx: &egui::Context) {
    let Some(w) = &mut app.quantities else { return };
    let (mut ok, mut no) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
    egui::Window::new(tr("Variant")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.label(tr("How many of each piece one garment needs"));
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            egui::Grid::new("quantities").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                for t in ["Piece", "Single", "Pairs", "Cloth"] {
                    ui.label(tr(t));
                }
                ui.end_row();
                for r in &mut w.rows {
                    ui.label(&r.of.name);
                    for (n, wide) in [50.0, 50.0, 90.0].into_iter().enumerate() {
                        ui.add(egui::TextEdit::singleline(&mut r.cells[n]).desired_width(wide));
                    }
                    ui.end_row();
                }
            });
        });
        ui.label(tr("Pairs are cut left and right. One pair is two pieces"));
        if !w.wrong.is_empty() {
            ui.colored_label(WRONG, tr(&w.wrong));
        }
        ui.horizontal(|ui| {
            ok |= ui.button(tr("OK")).clicked();
            no |= ui.button(tr("Cancel")).clicked();
        });
    });
    if no {
        app.quantities = None;
    } else if ok {
        app.finish_quantities();
    }
}

const WRONG: Color32 = Color32::from_rgb(255, 170, 120);

/// The window for the sizes of a model.
fn sizing(app: &mut App, ctx: &egui::Context) {
    let Some(z) = &mut app.sizing else { return };
    let (mut ok, mut no) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
    let title = if z.name.is_some() { "New model" } else { "Sizes" };
    egui::Window::new(tr(title)).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        egui::Grid::new("sizing").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            if let Some(name) = &mut z.name {
                ui.label(tr("Name"));
                ui.add(egui::TextEdit::singleline(name).desired_width(280.0));
                ui.end_row();
            }
            ui.label(tr("Sizes"));
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    for (label, sizes, base) in RANGES {
                        if ui.selectable_label(z.sizes == sizes, label).clicked() {
                            (z.sizes, z.base) = (sizes.into(), base.into());
                        }
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut z.sizes).desired_width(280.0));
            });
            ui.end_row();
            ui.label(tr("Base size"));
            ui.horizontal_wrapped(|ui| {
                for s in read_sizes(&z.sizes).unwrap_or_default() {
                    if ui.selectable_label(s.eq_ignore_ascii_case(z.base.trim()), &s).clicked() {
                        z.base = s;
                    }
                }
            });
            ui.end_row();
        });
        if !z.wrong.is_empty() {
            ui.colored_label(WRONG, tr(&z.wrong));
        }
        ui.horizontal(|ui| {
            ok |= ui.button(tr("OK")).clicked();
            no |= ui.button(tr("Cancel")).clicked();
        });
    });
    if no {
        app.sizing = None;
    } else if ok {
        app.finish_sizing();
    }
}

/// Rename, version, and the list of things an opened file held that are not shown.
pub fn windows(app: &mut App, ctx: &egui::Context) {
    let small = |t: &str| egui::Window::new(tr(t)).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]);
    let (enter, esc) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
    if let Some(r) = &mut app.rename {
        let (mut ok, mut no) = (enter, esc);
        small("Rename").show(ctx, |ui| {
            let t = ui.add(egui::TextEdit::singleline(&mut r.text).desired_width(260.0));
            if !t.has_focus() && !ok {
                t.request_focus();
            }
            ui.horizontal(|ui| {
                ok |= ui.button(tr("OK")).clicked();
                no |= ui.button(tr("Cancel")).clicked();
            });
        });
        if no {
            app.rename = None;
        } else if ok {
            app.finish_rename();
        }
    }
    sizing(app, ctx);
    quantities(app, ctx);
    sizes(app, ctx);
    let drawing = matches!(app.tool, Tool::Straight(Some(_)));
    if drawing || app.tool == Tool::Reshape && app.picked.is_some() && app.drag.is_none() {
        let (mut ok, unit) = (false, app.unit.name());
        let (title, go) = if drawing { ("Line", "Draw") } else { ("Move point", "Move") };
        egui::Window::new(tr(title)).collapsible(false).resizable(false).anchor(Align2::LEFT_TOP, app.desk.left_top().to_vec2() + egui::vec2(8.0, 8.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (n, name) in ["X", "Y"].into_iter().enumerate() {
                    ui.label(tr(name));
                    let t = ui.add(egui::TextEdit::singleline(&mut app.by[n]).desired_width(60.0));
                    ok |= t.lost_focus() && enter;
                }
                ui.label(unit);
                ok |= ui.button(tr(go)).clicked();
            });
        });
        if ok && drawing {
            app.draw_typed();
        } else if ok {
            app.move_typed();
        }
    }
    if let Some(mut s) = app.seam.take() {
        let (mut ok, unit) = (false, app.unit.name());
        egui::Window::new(tr("Line Seam")).collapsible(false).resizable(false).anchor(Align2::LEFT_TOP, app.desk.left_top().to_vec2() + egui::vec2(8.0, 8.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (n, name) in ["Start", "End"].into_iter().enumerate() {
                    ui.label(tr(name));
                    let t = ui.add(egui::TextEdit::singleline(&mut s.wide[n]).desired_width(60.0));
                    ok |= t.lost_focus() && enter;
                }
                ui.label(unit);
                ok |= ui.button(tr("Apply")).clicked();
            });
        });
        app.seam = Some(s);
        if ok {
            app.apply_seam();
        }
    }
    if let Some(mut c) = app.cutting.take() {
        let mut ok = false;
        egui::Window::new(tr("New piece")).collapsible(false).resizable(false).anchor(Align2::LEFT_TOP, app.desk.left_top().to_vec2() + egui::vec2(8.0, 8.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                let t = ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(160.0));
                ok = (t.lost_focus() && enter) || ui.button(tr("Make piece")).clicked();
            });
        });
        app.cutting = Some(c);
        if ok {
            app.finish_cutting();
        }
    }
    if app.about {
        let mut close = enter || esc;
        small("Version").show(ctx, |ui| {
            ui.label(concat!("Modaros ", env!("CARGO_PKG_VERSION")));
            ui.label(tr("Garment pattern making."));
            app.updates.settings(ui);
            close |= ui.button(tr("Close")).clicked();
        });
        app.about = !close;
    }
    if !app.notes.is_empty() {
        let mut close = enter || esc;
        small("Not everything in this file is shown").show(ctx, |ui| {
            ui.label(tr("The original file is kept inside the model."));
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                ui.set_width(520.0);
                for n in &app.notes {
                    ui.label(format!("• {}", tr(n)));
                }
            });
            close |= ui.button(tr("Close")).clicked();
        });
        if close {
            app.notes.clear();
        }
    }
}

/// The colour of size `n` of `all`: blue for the smallest, through green, to red for the largest.
pub fn size_color(n: usize, all: usize) -> Color32 {
    let t = n as f32 / all.saturating_sub(1).max(1) as f32;
    egui::ecolor::Hsva::new(0.6 * (1.0 - t), 0.65, 1.0, 1.0).into()
}

/// The list of sizes beside the Nest, and the grading table.
fn sizes(app: &mut App, ctx: &egui::Context) {
    if !app.nest_on && app.table.is_none() {
        return;
    }
    let all = app.sizes();
    if let Some(axis) = all.get(app.axis).or(all.first()).filter(|_| app.nest_on) {
        egui::Window::new(tr("Sizes")).resizable(false).pivot(Align2::RIGHT_TOP).default_pos(app.desk.right_top() + egui::vec2(-8.0, 8.0)).show(ctx, |ui| {
            axis_choice(app, ui, &all);
            egui::ScrollArea::vertical().max_height((app.desk.height() - 120.0).max(80.0)).show(ui, |ui| {
                if ui.selectable_label(app.nest_one.is_none(), tr("All sizes")).clicked() {
                    app.nest_one = None;
                }
                for (n, z) in axis.sizes.iter().enumerate() {
                    let base = z.step == 0.0;
                    let name = if base { tr(&format!("{} (base)", z.name)) } else { z.name.clone() };
                    let c = if base { theme::TEXT } else { size_color(n, axis.sizes.len()) };
                    let on = app.nest_one.as_ref() == Some(&z.name);
                    if ui.selectable_label(on, egui::RichText::new(name).color(c)).clicked() {
                        app.nest_one = (!on).then(|| z.name.clone());
                    }
                }
            });
        });
    }
    let Some(mut t) = app.table.take() else { return };
    let (mut apply, unit, before) = (false, app.unit.name(), app.axis);
    egui::Window::new(tr("Grading of the point")).collapsible(false).resizable(false).default_pos(app.desk.left_top() + egui::vec2(8.0, 8.0)).show(ctx, |ui| {
        axis_choice(app, ui, &all);
        if t.follows {
            ui.label(tr("This point has no grading of its own:\nit follows its neighbours."));
        }
        egui::ScrollArea::vertical().max_height((app.desk.height() - 160.0).max(80.0)).show(ui, |ui| {
            egui::Grid::new("grading").num_columns(3).show(ui, |ui| {
                ui.label(tr("Size"));
                ui.label(format!("X ({unit})"));
                ui.label(format!("Y ({unit})"));
                ui.end_row();
                for (z, c) in t.axis.sizes.iter().zip(&mut t.cells) {
                    let base = z.step == 0.0;
                    ui.label(if base { tr(&format!("{} (base)", z.name)) } else { z.name.clone() });
                    for v in c {
                        ui.add_enabled(!base, egui::TextEdit::singleline(v).desired_width(70.0));
                    }
                    ui.end_row();
                }
            });
        });
        apply = ui.button(tr("Apply")).clicked();
    });
    app.table = Some(t);
    if app.axis != before {
        app.read_table();
    } else if apply {
        app.apply_table();
    }
}

fn axis_choice(app: &mut App, ui: &mut Ui, all: &[crate::grade::Axis]) {
    if all.len() > 1 {
        ui.horizontal(|ui| {
            for (n, a) in all.iter().enumerate() {
                if ui.selectable_label(n == app.axis.min(all.len() - 1), &a.name).clicked() {
                    app.axis = n;
                    app.nest_one = None;
                }
            }
        });
    }
}
