//! "Glass" look: a deep blue-teal gradient backdrop with soft light blobs, and translucent,
//! rounded, floating panels on top of it. Original styling for Domino-Marker Making.

use eframe::egui::{self, epaint::Shadow, Color32, CornerRadius, Frame, LayerId, Margin, Mesh, Pos2, Rect, Shape, Stroke, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(96, 210, 255);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(150, 120, 255);
pub const TEXT: Color32 = Color32::from_rgb(232, 240, 248);
pub const TEXT_DIM: Color32 = Color32::from_rgb(160, 180, 200);
pub const WARN: Color32 = Color32::from_rgb(255, 196, 92);
/// Value boxes in the data zone and function column (dark glass).
pub const FIELD: Color32 = Color32::from_rgba_premultiplied(5, 9, 16, 150);

const BG_TOP: Color32 = Color32::from_rgb(14, 26, 44);
const BG_BOTTOM: Color32 = Color32::from_rgb(22, 52, 70);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = Color32::from_rgba_unmultiplied(22, 36, 56, 238);
    v.window_stroke = Stroke::new(1.0, Color32::from_white_alpha(46));
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(100) };
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = Color32::from_rgba_unmultiplied(8, 16, 28, 150);
    v.faint_bg_color = Color32::from_white_alpha(10);
    v.code_bg_color = Color32::from_white_alpha(14);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WARN;

    let glass = |a: u8| Color32::from_white_alpha(a);
    let r = CornerRadius::same(8);
    v.widgets.noninteractive.bg_fill = glass(8);
    v.widgets.noninteractive.weak_bg_fill = glass(8);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, glass(28));
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.bg_fill = glass(22);
    v.widgets.inactive.weak_bg_fill = glass(18);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, glass(36));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_fill = glass(44);
    v.widgets.hovered.weak_bg_fill = glass(40);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.8));
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_fill = ACCENT.gamma_multiply(0.35);
    v.widgets.active.weak_bg_fill = ACCENT.gamma_multiply(0.35);
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    v.widgets.active.corner_radius = r;
    v.widgets.open = v.widgets.hovered;
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.window_margin = Margin::same(14);
    });
}

/// A floating translucent panel.
pub fn panel() -> Frame {
    Frame::new()
        .fill(Color32::from_white_alpha(16))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(40)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(12, 8))
        .outer_margin(Margin::same(6))
        .shadow(Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(60) })
}

/// The marker zone: darker glass so pieces stand out.
pub fn marker_zone() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(6, 14, 26, 150))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(36)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(4))
        .outer_margin(Margin::same(6))
}

/// Paints the gradient backdrop with soft glows behind every panel.
pub fn paint_backdrop(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(LayerId::background());
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), BG_TOP);
    mesh.colored_vertex(rect.right_top(), BG_TOP);
    mesh.colored_vertex(rect.right_bottom(), BG_BOTTOM);
    mesh.colored_vertex(rect.left_bottom(), BG_BOTTOM);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    glow(&painter, rect.left_top() + rect.size() * Vec2::new(0.18, 0.15), rect.width() * 0.32, ACCENT.gamma_multiply(0.20));
    glow(&painter, rect.left_top() + rect.size() * Vec2::new(0.85, 0.85), rect.width() * 0.38, ACCENT_SOFT.gamma_multiply(0.20));
    glow(&painter, rect.left_top() + rect.size() * Vec2::new(0.60, 0.05), rect.width() * 0.22, Color32::from_rgb(80, 255, 200).gamma_multiply(0.10));
}

fn glow(painter: &egui::Painter, c: Pos2, radius: f32, color: Color32) {
    let n = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color);
    for k in 0..=n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(c + Vec2::angled(a) * radius, Color32::TRANSPARENT);
    }
    for k in 1..=n as u32 {
        mesh.add_triangle(0, k, k + 1);
    }
    painter.add(Shape::mesh(mesh));
}

/// Frosted highlight along the top edge of a rect (gives panels a glassy sheen).
pub fn sheen(painter: &egui::Painter, rect: Rect) {
    let h = (rect.height() * 0.45).min(40.0);
    let mut mesh = Mesh::default();
    let top = Color32::from_white_alpha(18);
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_top() + Vec2::new(0.0, h), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.left_top() + Vec2::new(0.0, h), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}
