//! The round button of the assistant and its window.

use super::FONT;
use crate::app::{App, Tool};
use crate::assistant::{shape_of, Kind, FITS};
use crate::geom::Pt;
use crate::lang::tr;
use crate::{glyph, theme};
use eframe::egui::{self, pos2, vec2, Align2, Area, Color32, FontId, Order, Painter, Rect, RichText, Sense, Shape, Stroke};

const SIZE: f32 = 58.0;

/// Places it speaks of, drawn on the desk.
pub fn marks(app: &App, p: &Painter) {
    let a = &app.assistant;
    let sides = a.fit.as_ref().map_or(vec![], |f| f.sides.to_vec());
    for (n, s) in sides.iter().chain(&a.first).enumerate() {
        let Some((sheet, l)) = app.pattern().sheet(s.sheet).and_then(|q| Some((q, shape_of(q, s.what)?))) else { continue };
        let c = if n == 0 { theme::ACCENT } else { theme::WARN };
        let origin = sheet.to_desk(Pt::default());
        p.add(Shape::line(l.iter().map(|&q| app.view.to_screen(app.desk, origin + q)).collect(), Stroke::new(4.0, c)));
    }
    if let Some((s, at)) = a.mark.and_then(|(id, at)| Some((app.pattern().sheet(id)?, at))) {
        let c = app.view.to_screen(app.desk, s.to_desk(at));
        p.circle_stroke(c, 14.0, Stroke::new(2.5, theme::RED));
        p.circle_stroke(c, 20.0, Stroke::new(1.0, theme::RED));
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    if app.assistant.open {
        let now = app.history.shared();
        app.assistant.refresh(&now);
        if app.assistant.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    let corner = app.desk.right_bottom() - vec2(14.0, 14.0);
    Area::new("assistant".into()).order(Order::Middle).fixed_pos(corner - vec2(SIZE, SIZE)).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::click());
        let p = ui.painter();
        let grow = if resp.hovered() { 3.0 } else { 0.0 };
        p.circle_filled(r.center() + vec2(0.0, 3.0), SIZE / 2.0 + 1.0, Color32::from_black_alpha(90));
        p.circle(r.center(), SIZE / 2.0, theme::FIELD, Stroke::new(1.5, if app.assistant.open { theme::ACCENT } else { Color32::from_white_alpha(90) }));
        glyph::paint(p, r.shrink(6.0 - grow), "assistant");
        let bad = app.assistant.advice.iter().filter(|a| a.kind == Kind::Problem).count();
        if bad > 0 {
            let c = pos2(r.right() - 8.0, r.top() + 8.0);
            p.circle_filled(c, 9.0, theme::RED);
            p.text(c, Align2::CENTER_CENTER, bad.min(99), FontId::proportional(11.0), Color32::WHITE);
        }
        if resp.on_hover_text(tr("Assistant: checks your pattern")).clicked() {
            app.assistant.open ^= true;
            if !app.assistant.open {
                app.assistant.mark = None;
            }
        }
    });
    if app.assistant.open {
        window(app, ctx, corner - vec2(0.0, SIZE + 10.0));
    }
}

fn window(app: &mut App, ctx: &egui::Context, corner: egui::Pos2) {
    let mut go = None;
    egui::Window::new(tr("Assistant")).collapsible(false).resizable(false).movable(false).pivot(Align2::RIGHT_BOTTOM).fixed_pos(corner).show(ctx, |ui| {
        ui.set_width(340.0);
        let comparing = matches!(app.tool, Tool::Compare);
        ui.horizontal(|ui| {
            if ui.selectable_label(!comparing, tr("Check my pattern")).clicked() && comparing {
                app.stop_tool();
            }
            if ui.selectable_label(comparing, tr("Do two sides fit?")).clicked() && !comparing {
                app.compare_sides();
            }
        });
        ui.separator();
        if comparing {
            fit(app, ui);
            return;
        }
        if let Some(f) = &app.assistant.facts {
            let u = app.unit;
            ui.label(RichText::new(&f.name).color(theme::ACCENT).strong());
            let mut l = vec![tr(&format!("{} × {}, {} around", u.show(f.width), u.show(f.height), u.show(f.around)))];
            l.push(match f.seam {
                None => tr("No seam allowance"),
                Some((a, b)) if (a - b).abs() < 0.05 => tr(&format!("Seam allowance {}", u.show(b))),
                Some((a, b)) => tr(&format!("Seam allowance {} to {}", u.show(a), u.show(b))),
            });
            if f.notches > 0 {
                l.push(tr(&format!("{} notches", f.notches)));
            }
            if let (Some(a), Some(b)) = (f.sizes.first(), f.sizes.last()) {
                l.push(tr(&format!("{} sizes: {a} to {b}", f.sizes.len())));
            }
            ui.label(RichText::new(l.join("\n")).color(theme::TEXT_DIM));
            ui.separator();
        }
        let list = &app.assistant.advice;
        if list.iter().all(|a| a.kind == Kind::Tip) && !app.pattern().sheets.is_empty() {
            ui.label(tr(if app.assistant.busy() { "Nothing found so far." } else { "I found nothing wrong. Still look at every size before you cut." }));
        }
        egui::ScrollArea::vertical().max_height((app.desk.height() * 0.55).max(120.0)).show(ui, |ui| {
            for a in list {
                let (sign, c) = match a.kind {
                    Kind::Problem => ("!", theme::RED),
                    Kind::Look => ("?", theme::WARN),
                    Kind::Tip => ("i", theme::ACCENT),
                };
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 9.0, c.gamma_multiply(0.85));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, sign, FONT, Color32::BLACK);
                    let l = ui.add(egui::Label::new(RichText::new(tr(&a.text))).wrap().sense(if !a.at.is_empty() { Sense::click() } else { Sense::hover() }));
                    if !a.at.is_empty() && l.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr(if a.at.len() > 1 { "Show me the next one" } else { "Show me" })).clicked() {
                        // The one after the sheet on view, so clicking again goes on to the next.
                        let now = a.at.iter().position(|q| Some(q.0) == app.pattern().current);
                        go = a.at.get(now.map_or(0, |n| (n + 1) % a.at.len())).copied();
                    }
                });
            }
        });
        if app.assistant.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Checking every size…"));
            });
        }
    });
    if let Some((sheet, at)) = go {
        app.show_place(sheet, at);
    }
}

fn fit(app: &App, ui: &mut egui::Ui) {
    let a = &app.assistant;
    let Some(f) = &a.fit else {
        ui.label(tr(if a.first.is_some() { "Now click the side it is sewn to." } else { "Click a side, then the side it is sewn to." }));
        return;
    };
    let unit = app.unit;
    if let Some(w) = f.worst() {
        let by = (w.a - w.b).abs();
        if by <= FITS {
            ui.colored_label(Color32::from_rgb(120, 230, 160), tr("They fit in every size shown."));
        } else {
            ui.colored_label(theme::WARN, tr(&format!("They do not fit: up to {} apart (size {}).", unit.show(by), tr(&w.size))));
            ui.label(tr("That is right only if one side is eased or gathered, as at a sleeve head."));
        }
    }
    egui::ScrollArea::vertical().max_height((app.desk.height() * 0.45).max(120.0)).show(ui, |ui| {
        egui::Grid::new("fit").num_columns(4).striped(true).spacing(vec2(18.0, 4.0)).show(ui, |ui| {
            for (t, c) in [("Size", theme::TEXT), ("Blue", theme::ACCENT), ("Yellow", theme::WARN), ("Difference", theme::TEXT)] {
                ui.colored_label(c, tr(t));
            }
            ui.end_row();
            for r in &f.rows {
                ui.label(tr(&r.size));
                ui.label(unit.show(r.a));
                ui.label(unit.show(r.b));
                let c = if (r.a - r.b).abs() <= FITS { theme::TEXT } else { theme::WARN };
                ui.colored_label(c, unit.show(r.b - r.a));
                ui.end_row();
            }
        });
    });
    if a.busy() {
        ui.label(tr("Measuring the other sizes…"));
    }
    ui.label(RichText::new(tr("Click another side to compare again.")).color(theme::TEXT_DIM));
}

/// Where the button is, for tests and pictures.
pub fn place(desk: Rect) -> Rect {
    Rect::from_min_max(desk.right_bottom() - vec2(14.0 + SIZE, 14.0 + SIZE), desk.right_bottom() - vec2(14.0, 14.0))
}
