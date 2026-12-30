//! The menu bar, the guided functions, and menus torn off into small windows.

use super::{describe, Chosen, FONT};
use crate::app::App;
use crate::catalog::{is_ready, Entry};
use crate::lang::tr;
use crate::layout::{cells, Zones, GUIDED, MENU};
use crate::theme;
use eframe::egui::{self, containers::menu::MenuButton, vec2, Button, Color32, RichText, Ui, UiBuilder};

pub fn show(app: &mut App, ui: &mut Ui, z: &Zones) -> Chosen {
    let mut chosen = None;
    let rects = cells(z.menu, &MENU).into_iter().chain(cells(z.guided, &GUIDED));
    for (n, r) in rects.enumerate() {
        theme::glass(ui.painter(), r, Color32::from_white_alpha(18), 4);
        let label = title(app, n);
        ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(("menu", n)), |ui| {
            ui.spacing_mut().button_padding = vec2(2.0, 0.0);
            MenuButton::from_button(Button::new("").min_size(r.size()).frame_when_inactive(false)).ui(ui, |ui| {
                ui.set_width(270.0);
                let most = ui.ctx().content_rect().height() - 90.0;
                let strip = ui.add(Button::new(RichText::new("- - - - - - - - - - - - -").color(theme::TEXT_DIM).size(9.0)).frame(false).min_size(vec2(ui.available_width(), 8.0)));
                if strip.on_hover_text(tr("Keep this menu open in its own window")).clicked() {
                    if !app.torn.contains(&n) {
                        app.torn.push(n);
                    }
                    app.torn_shown = true;
                    ui.close();
                }
                egui::ScrollArea::vertical().max_height(most).min_scrolled_height(most).show(ui, |ui| {
                    chosen = body(app, ui, n).or(chosen.take());
                });
            });
        });
        let label_shown = tr(&label);
        let (text, font, color) = if label == "Online Help" { ("?", egui::FontId::proportional(17.0), theme::RED) } else { (label_shown.as_str(), super::fitting(ui, &label_shown, 13.0, r.width() - 6.0), theme::TEXT) };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, font, color);
    }
    chosen
}

/// Menus come first, then the guided functions.
fn title(app: &App, n: usize) -> String {
    app.catalog.menus.iter().chain(&app.catalog.guided).nth(n).map(|m| m.label.clone()).unwrap_or_default()
}

fn body(app: &mut App, ui: &mut Ui, n: usize) -> Chosen {
    let m = app.catalog.menus.iter().chain(&app.catalog.guided).nth(n)?;
    let (label, items) = (m.label.clone(), m.items.clone());
    let chosen = entries(app, ui, &items);
    if label == "Layers" {
        layers(app, ui);
    }
    chosen
}

fn entries(app: &mut App, ui: &mut Ui, items: &[Entry]) -> Chosen {
    let mut chosen = None;
    for e in items {
        match e {
            Entry::Separator => {
                ui.separator();
            }
            Entry::Submenu { label, items } => {
                ui.menu_button(RichText::new(tr(label)).font(FONT), |ui| {
                    ui.set_width(200.0);
                    chosen = entries(app, ui, items).or(chosen.take());
                });
            }
            Entry::Command(k) => {
                let ready = is_ready(&k.id);
                let mark = if app.is_on(&k.id) == Some(true) { "✔ " } else { "" };
                let color = if ready { theme::TEXT } else { theme::TEXT_DIM.gamma_multiply(0.7) };
                let b = Button::new(RichText::new(format!("{mark}{}", tr(&k.label))).font(FONT).color(color))
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .shortcut_text(RichText::new(&k.shown).font(FONT).color(color))
                    .min_size(vec2(ui.available_width(), 0.0));
                let r = ui.add(b);
                if r.hovered() {
                    app.help = describe(&k.label, &k.shown, &k.id);
                }
                if r.clicked() {
                    chosen = Some(k.id.clone());
                    ui.close();
                }
            }
            Entry::Title(t) => {
                ui.label(RichText::new(tr(t)).font(FONT).color(theme::TEXT_DIM));
            }
            Entry::Panel(_) => {}
        }
    }
    chosen
}

/// The layers of the pattern, at the end of the Layers menu. Clicking the square hides one.
fn layers(app: &mut App, ui: &mut Ui) {
    ui.separator();
    for l in app.pattern().layers.clone() {
        let c = Color32::from_rgb(l.color[0], l.color[1], l.color[2]);
        let text = format!("{} {}", if l.visible { "■" } else { "□" }, l.name);
        if ui.add(Button::new(RichText::new(text).font(FONT).color(c)).min_size(vec2(ui.available_width(), 0.0))).clicked() {
            app.history.look(|p| {
                if let Some(m) = p.layers.iter_mut().find(|m| m.id == l.id) {
                    m.visible = !m.visible;
                }
            });
        }
    }
}

pub fn torn_off(app: &mut App, ctx: &egui::Context) -> Chosen {
    if !app.torn_shown {
        return None;
    }
    let mut chosen = None;
    for n in app.torn.clone() {
        let mut open = true;
        egui::Window::new(tr(&title(app, n))).id(egui::Id::new(("torn", n))).open(&mut open).resizable(false).collapsible(false).default_pos([80.0 + 30.0 * n as f32, 140.0]).show(ctx, |ui| {
            ui.set_width(270.0);
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 220.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                chosen = body(app, ui, n).or(chosen.take());
            });
        });
        if !open {
            app.torn.retain(|&k| k != n);
        }
    }
    chosen
}
