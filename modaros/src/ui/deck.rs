//! The right-hand column: tool pages, the page buttons and the zoom buttons.

use super::{button, describe, flash, pushed, Chosen, FONT};
use crate::app::{App, Tool};
use crate::catalog::{is_ready, Command, Entry, Panel};
use crate::glyph;
use crate::lang::tr;
use crate::layout::{cells, page_color, page_name, row_height, tool_rows, Zones, HEADING_H, PAGE_BUTTON_H};
use crate::theme;
use eframe::egui::{self, pos2, scroll_area::{ScrollBarVisibility, ScrollSource}, vec2, Align2, Color32, FontId, Rect, Sense, Ui};

/// The tool that is in use.
const CHOSEN: Color32 = Color32::from_rgb(120, 205, 245);
const INK: Color32 = Color32::from_rgb(20, 24, 32);

pub fn show(app: &mut App, ui: &mut Ui, z: &Zones) -> Chosen {
    let mut chosen = None;
    let r = button(ui, z.tool, "", "s", "selection", true, app.tool == Tool::Select);
    glyph::paint(ui.painter(), z.tool.shrink(1.0), "hand");
    if r.hovered() {
        app.help = describe("Selection", "s", "selection");
    }
    if pushed(ui, &r) {
        chosen = Some("selection".into());
    }
    button(ui, z.sheet_mode, "Current Sheet", "", "", true, false);

    let page = app.page;
    ui.scope_builder(egui::UiBuilder::new().max_rect(z.column).id_salt(("column", page)), |ui| {
        ui.set_clip_rect(z.column);
        egui::ScrollArea::vertical().id_salt(page).auto_shrink(false).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).scroll_source(ScrollSource::MOUSE_WHEEL).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            chosen = if page == 0 { pictures(app, ui) } else { tools(app, ui, page, z.column.height()) }.or(chosen.take());
        });
    });

    let grid = [&[1u8, 2, 3, 4][..], &[5, 6, 7, 8], &[9, 0]];
    let h = z.pages.height() / 3.0;
    for (n, row) in grid.iter().enumerate() {
        let w = z.pages.width() / row.len() as f32;
        for (k, &pg) in row.iter().enumerate() {
            let r = Rect::from_min_size(z.pages.min + vec2(k as f32 * w, n as f32 * h), vec2(w, h)).shrink(0.75);
            let resp = ui.interact(r, ui.id().with(("page", pg)), Sense::click());
            theme::glass(ui.painter(), r, page_color(pg).gamma_multiply(if resp.hovered() || page == pg { 1.0 } else { 0.82 }), 3);
            ui.painter().text(r.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, page_name(pg), FontId::proportional(10.0), INK);
            if pushed(ui, &resp) {
                chosen = Some(format!("page {pg}"));
            }
        }
    }

    let zoom = [("enlarge", "zoom_in", ">", "Enlarge"), ("zoom", "zoom_box", "<Ret>", "Zoom"), ("reduce", "zoom_out", "<", "Reduce")];
    for (r, (id, icon, key, name)) in cells(z.zoom, &[1750., 1807., 1869., 1923.]).into_iter().zip(zoom) {
        let resp = button(ui, r, "", "", id, true, id == "zoom" && app.tool == Tool::ZoomBox);
        glyph::paint(ui.painter(), r.with_max_x(r.right() - if id == "zoom" { 22.0 } else { 8.0 }).shrink(1.0), icon);
        ui.painter().text(r.right_bottom() - vec2(3.0, 2.0), Align2::RIGHT_BOTTOM, key, FontId::proportional(9.0), theme::TEXT);
        if resp.hovered() {
            app.help = describe(name, key, id);
        }
        if pushed(ui, &resp) {
            chosen = Some(id.into());
        }
    }
    chosen
}

/// The start page: one large picture for each page of tools.
fn pictures(app: &mut App, ui: &mut Ui) -> Chosen {
    let mut chosen = None;
    for p in app.catalog.page(0) {
        let picks = p.items.iter().filter_map(|e| if let Entry::Command(k) = e { Some(k) } else { None });
        for (n, k) in picks.enumerate() {
            let page = n as u8 + 1;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), PAGE_BUTTON_H), Sense::click());
            let r = r.shrink(0.75);
            theme::glass(ui.painter(), r, Color32::from_white_alpha(if resp.hovered() { 120 } else { 92 }), 6);
            glyph::paint(ui.painter(), r.shrink2(vec2(4.0, 8.0)).translate(vec2(-6.0, -2.0)), &k.id);
            ui.painter().text(r.right_bottom() - vec2(5.0, 2.0), Align2::RIGHT_BOTTOM, page_name(page), FONT, page_color(page));
            if resp.hovered() {
                let names: Vec<String> = app.catalog.page(page).into_iter().map(|p| tr(&p.label)).filter(|l| !l.is_empty()).collect();
                app.help = format!("{}   ({})", names.join(", "), page_name(page));
            }
            if pushed(ui, &resp) {
                chosen = Some(k.id.clone());
            }
        }
    }
    chosen
}

fn rows(p: &Panel) -> Vec<Vec<Command>> {
    let mut left = p.items.iter().filter_map(|e| if let Entry::Command(k) = e { Some(k.clone()) } else { None });
    let mut out = Vec::new();
    for &n in tool_rows(&p.name).unwrap_or_default() {
        out.push(left.by_ref().take(n as usize).collect());
    }
    out.extend(left.map(|k| vec![k]));
    out
}

fn tools(app: &mut App, ui: &mut Ui, page: u8, height: f32) -> Chosen {
    let mut chosen = None;
    let panels = app.catalog.page(page);
    let count: usize = panels.iter().map(|p| rows(p).len()).sum();
    let headings = panels.iter().filter(|p| !p.label.is_empty()).count();
    let (h, spare) = row_height(height, headings, count);
    let color = page_color(page);
    let whole = Rect::from_min_size(ui.min_rect().min, vec2(ui.available_width(), (headings as f32 * HEADING_H + count as f32 * (h + spare)).max(height)));
    theme::glass(ui.painter(), whole, color.gamma_multiply(0.94), 6);
    for p in &panels {
        if !p.label.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADING_H), Sense::hover());
            let b = Rect::from_center_size(pos2(r.left() + 11.0, r.center().y), vec2(11.0, 11.0));
            ui.painter().rect(b, 3.0, Color32::from_white_alpha(110), egui::Stroke::new(1.0, INK.gamma_multiply(0.6)), egui::StrokeKind::Inside);
            ui.painter().text(pos2(r.left() + 21.0, r.center().y), Align2::LEFT_CENTER, tr(&p.label), FONT, INK);
        }
        for row in rows(p) {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
            let w = line.width() / row.len().max(1) as f32;
            for (n, k) in row.iter().enumerate() {
                let r = Rect::from_min_size(line.min + vec2(n as f32 * w, 0.0), vec2(w, h)).shrink(0.75);
                let resp = ui.interact(r, ui.id().with(("tool", &p.name, &k.id)), Sense::click());
                if resp.hovered() {
                    app.help = describe(&k.label, &k.shown, &k.id);
                }
                let (ready, down) = (is_ready(&k.id), resp.is_pointer_button_down_on());
                let on = app.tool.id() == k.id || app.is_on(&k.id) == Some(true);
                theme::glass(ui.painter(), r, Color32::from_white_alpha(if resp.hovered() { 90 } else { 22 }), 4);
                if on {
                    ui.painter().rect(r, 4.0, CHOSEN, egui::Stroke::new(1.5, INK), egui::StrokeKind::Inside);
                }
                // Dark while it is held, and for a moment after a click or its shortcut.
                let dark = if down { 1.0 } else { flash(ui.ctx(), &k.id) };
                ui.painter().rect_filled(r, 4.0, Color32::from_black_alpha((90.0 * dark) as u8));
                let mut paint = ui.painter_at(r);
                if !ready {
                    paint.multiply_opacity(0.35);
                }
                let r = if down { r.translate(vec2(0.0, 1.0)) } else { r };
                if app.names_not_icons || !glyph::paint(&paint, r.shrink2(vec2(2.0, 1.5)), &k.id) {
                    let size = if row.len() > 1 { 10.0 } else { 12.0 };
                    let name = tr(&k.label);
                    let font = super::fitting(ui, &name, size, r.width() - 10.0 - 6.5 * k.shown.chars().count() as f32);
                    paint.text(r.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, name, font, INK);
                }
                paint.text(r.right_bottom() - vec2(3.0, 1.0), Align2::RIGHT_BOTTOM, &k.shown, FontId::proportional(12.0), INK);
                if pushed(ui, &resp) {
                    chosen = Some(k.id.clone());
                }
            }
        }
        ui.add_space(rows(p).len() as f32 * spare);
    }
    chosen
}
