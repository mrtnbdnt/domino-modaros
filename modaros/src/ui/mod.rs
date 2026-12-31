//! The window. Each part draws its zone and reports the command that was chosen.

mod bars;
mod deck;
mod desk;
pub mod helper;
mod menus;

use crate::app::{shortcut_hit, App};
use crate::catalog::is_ready;
use crate::lang::tr;
use crate::layout::zones;
use crate::theme;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, Response, Sense, Ui, ViewportCommand};

/// A chosen command.
type Chosen = Option<String>;

const FONT: FontId = FontId::proportional(13.0);

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        theme::paint_backdrop(ctx);
        let (events, now, closing, dropped) = ctx.input(|i| (i.events.clone(), i.time, i.viewport().close_requested(), i.raw.dropped_files.iter().find_map(|f| f.path.clone())));
        self.tick(now);
        // Wakes up for the next recovery copy even when nobody touches the program.
        ctx.request_repaint_after(std::time::Duration::from_secs(20));

        let mut chosen: Chosen = None;
        let blocked = self.rename.is_some() || self.sizing.is_some() || self.quantities.is_some() || self.about;
        if !blocked && !egui::Popup::is_any_open(ctx) {
            // Enter ends a curve that is being drawn, and otherwise belongs to the zoom box.
            // The list of notes only needs Enter and Esc; all other keys go on working beside it.
            let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
            if !self.notes.is_empty() && enter {
            } else if !self.curve.is_empty() && enter {
                self.finish_curve();
            } else if self.cutting.is_some() && enter {
                if !ctx.wants_keyboard_input() {
                    self.finish_cutting();
                }
            } else {
                chosen = shortcut_hit(&self.catalog, self.page, &events, ctx.wants_keyboard_input());
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.stop_tool();
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            let z = zones(ui.max_rect(), self.bars);
            let first = self.desk.size() != z.desk.size();
            self.desk = z.desk;
            if first {
                self.fit_all();
            }
            desk::show(self, ui, &z);
            for c in [menus::show(self, ui, &z), deck::show(self, ui, &z), bars::show(self, ui, &z)] {
                chosen = c.or(chosen.take());
            }
        });
        if let Some(c) = menus::torn_off(self, ctx) {
            chosen = Some(c);
        }
        bars::windows(self, ctx);
        helper::show(self, ctx);
        self.updates.show(ctx);
        // What a click or a key did is only seen in the next picture; without this it waits for the mouse to move.
        if chosen.is_some() || events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::Key { .. })) {
            ctx.request_repaint();
        }
        if let Some(id) = chosen {
            self.run(&id);
        } else if let Some(p) = dropped {
            self.open_dropped(&p);
        }

        if closing && !self.quitting {
            self.run("quit");
            if !self.quitting {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        } else if self.quitting && !closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let star = if self.history.dirty() { "*" } else { "" };
        let title = format!("Modaros - {}{star}", self.title());
        if ctx.input(|i| i.viewport().title.as_ref() != Some(&title)) {
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.leave();
        self.updates.finish();
    }
}

/// A glass button with its name in the middle and the shortcut on the right.
fn button(ui: &mut Ui, r: Rect, name: &str, key: &str, ready: bool, on: bool) -> Response {
    let resp = ui.interact(r, ui.id().with((name, r.left() as i32, r.top() as i32)), Sense::click());
    let tint = match (on, resp.is_pointer_button_down_on(), resp.hovered()) {
        (_, true, _) => theme::ACCENT.gamma_multiply(0.45),
        (true, ..) => theme::ACCENT.gamma_multiply(0.32),
        (_, _, true) => Color32::from_white_alpha(40),
        _ => Color32::from_white_alpha(18),
    };
    let p = ui.painter_at(r);
    theme::glass(&p, r, tint, 4);
    let color = if ready { theme::TEXT } else { theme::TEXT_DIM.gamma_multiply(0.75) };
    if !name.is_empty() {
        let name = tr(name);
        // Long names get smaller letters instead of running over the shortcut.
        let free = r.width() - if key.is_empty() { 8.0 } else { 44.0 };
        p.text(r.center(), Align2::CENTER_CENTER, &name, fitting(ui, &name, 13.0, free), color);
    }
    if !key.is_empty() {
        p.text(r.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, key, FONT, color);
    }
    resp
}

/// The font of `size`, or a smaller one when the text is wider than `width`.
fn fitting(ui: &Ui, text: &str, size: f32, width: f32) -> FontId {
    let wide = ui.fonts_mut(|f| f.layout_no_wrap(text.into(), FontId::proportional(size), Color32::WHITE).size().x);
    FontId::proportional(if wide > width { (size * width / wide).max(8.0) } else { size })
}

/// What the help line says about a command.
fn describe(label: &str, key: &str, id: &str) -> String {
    let key = if key.is_empty() { String::new() } else { format!("   ({key})") };
    let later = if is_ready(id) || id.starts_with("deck_page_") { "" } else { "later" };
    format!("{}{key}{}", tr(label), if later.is_empty() { String::new() } else { format!("   - {}", tr("not ready yet")) })
}
