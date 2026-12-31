//! The desk: sheets with their lines, and the mouse on them.

use crate::app::{App, Tool, View};
use crate::geom::Pt;
use crate::layout::Zones;
use crate::mdl_geom::smooth;
use crate::model::{Id, LinePt, Shape as Drawn, Sheet};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

/// How close to an object the cursor must be, in screen points.
const NEAR: f32 = 6.0;

fn on_screen(v: &View, r: Rect, s: &Sheet) -> Rect {
    let b = s.placed();
    Rect::from_two_pos(v.to_screen(r, b.min), v.to_screen(r, b.max))
}

/// The topmost sheet at a point; the current sheet lies on top.
fn sheet_at(app: &App, p: Pos2) -> Option<Id> {
    let mut all = app.shown();
    all.sort_by_key(|s| Some(s.id) == app.pattern().current);
    all.iter().rev().find(|s| on_screen(&app.view, app.desk, s).contains(p)).map(|s| s.id)
}

pub fn show(app: &mut App, ui: &mut Ui, z: &Zones) {
    app.refresh_nest();
    let d = z.desk;
    let resp = ui.interact(d, ui.id().with("desk"), Sense::click_and_drag());
    if resp.dragged_by(PointerButton::Middle) || (resp.dragged_by(PointerButton::Primary) && ui.input(|i| i.key_down(egui::Key::Space))) {
        let v = resp.drag_delta();
        app.view.center = app.view.center - Pt::new(v.x as f64 / app.view.scale, -v.y as f64 / app.view.scale);
    }
    let mouse = resp.hover_pos();
    if let Some(m) = mouse {
        let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let k = (wheel as f64 / 250.0).exp() * if wheel == 0.0 { pinch as f64 } else { 1.0 };
        if k != 1.0 {
            app.view.zoom_at(d, m, k);
        }
    }

    let p = ui.painter_at(d.expand(1.0));
    p.rect_filled(d, 4.0, theme::DESK);
    let moving = match (app.tool, mouse) {
        (Tool::Arrange(Some(from)), Some(m)) => Some(app.view.to_model(d, m) - from),
        _ => None,
    };
    let mut sheets = app.shown();
    sheets.sort_by_key(|s| Some(s.id) == app.pattern().current);
    for s in sheets {
        let r = on_screen(&app.view, d, s);
        if r.intersects(d) {
            draw_sheet(app, &p, s, r);
        }
        draw_sizes(app, &p, s);
        if let Some(v) = moving.filter(|_| app.selected.contains(&s.id)) {
            let by = vec2((v.x * app.view.scale) as f32, (-v.y * app.view.scale) as f32);
            p.rect_stroke(r.translate(by), 2.0, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
        }
    }
    p.rect_stroke(d, 4.0, Stroke::new(1.0, Color32::from_white_alpha(50)), StrokeKind::Outside);

    super::helper::marks(app, &p);
    if let Some((s, c)) = app.cutting.as_ref().and_then(|c| Some((app.pattern().sheet(c.sheet)?, c))) {
        let origin = s.to_desk(Pt::default());
        let at: Vec<Pos2> = c.outline.iter().map(|&q| app.view.to_screen(d, origin + q)).collect();
        let mut fill = egui::Mesh::default();
        at.iter().for_each(|&q| fill.colored_vertex(q, theme::ACCENT.gamma_multiply(0.30)));
        crate::geom::triangulate(&crate::geom::ccw_points(&c.outline)).iter().for_each(|t| fill.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32));
        p.add(Shape::mesh(fill));
        for (a, b) in at.iter().zip(at.iter().cycle().skip(1)) {
            p.line_segment([*a, *b], Stroke::new(2.0, theme::ACCENT));
        }
    }
    if matches!(app.tool, Tool::Grade | Tool::Equate(_) | Tool::Attach(Some(_))) {
        picked(app, &p, None);
    }
    if let (Tool::Straight(Some(from)) | Tool::Grain(Some(from)), Some(m)) = (app.tool, mouse) {
        if let Some(s) = app.pattern().sheet(from.sheet) {
            let a = app.view.to_screen(d, s.to_desk(from.at));
            p.line_segment([a, m], Stroke::new(1.0, theme::WARN));
            p.circle_stroke(a, if from.on.is_some() { 6.0 } else { 2.0 }, Stroke::new(2.0, theme::WARN));
        }
    }
    if let Some(s) = app.curve.first().and_then(|f| app.pattern().sheet(f.sheet)) {
        let mut pts: Vec<LinePt> = app.curve.iter().map(|c| LinePt { at: c.at, corner: false, rec: None }).collect();
        for q in &pts {
            p.rect_filled(Rect::from_center_size(app.view.to_screen(d, s.to_desk(q.at)), vec2(5.0, 5.0)), 0.0, theme::WARN);
        }
        // The line as it would be with a point where the mouse is.
        if let Some(m) = mouse {
            pts.push(LinePt { at: s.from_desk(app.view.to_model(d, m)), corner: false, rec: None });
        }
        if pts.len() > 1 {
            let origin = s.to_desk(Pt::default());
            p.add(Shape::line(smooth(&pts).0.iter().map(|&q| app.view.to_screen(d, origin + q)).collect(), Stroke::new(1.0, theme::WARN)));
        }
    }
    if app.tool == Tool::Reshape {
        picked(app, &p, mouse.or(ui.input(|i| i.pointer.latest_pos())));
        let panning = ui.input(|i| i.key_down(egui::Key::Space));
        if resp.drag_started_by(PointerButton::Primary) && !panning {
            if let Some(m) = ui.input(|i| i.pointer.press_origin()) {
                app.drag_start(app.view.to_model(d, m), sheet_at(app, m));
            }
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            if let Some(m) = resp.interact_pointer_pos() {
                app.drag_end(app.view.to_model(d, m));
            }
        }
    }
    if app.tool == Tool::ZoomBox {
        ui.ctx().set_cursor_icon(if resp.hovered() { egui::CursorIcon::ZoomIn } else { egui::CursorIcon::Default });
        if let (Some(a), Some(b)) = (ui.input(|i| i.pointer.press_origin()), ui.input(|i| i.pointer.latest_pos())) {
            let area = Rect::from_two_pos(a, b).intersect(d);
            if resp.dragged_by(PointerButton::Primary) {
                p.rect(area, 0.0, theme::ACCENT.gamma_multiply(0.12), Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
            }
        }
        if resp.drag_started_by(PointerButton::Primary) {
            let start = ui.input(|i| i.pointer.press_origin());
            ui.data_mut(|m| m.insert_temp(resp.id, start));
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            let from: Option<Pos2> = ui.data(|m| m.get_temp(resp.id)).flatten();
            if let (Some(a), Some(b)) = (from, resp.interact_pointer_pos()) {
                let area = Rect::from_two_pos(a, b).intersect(d);
                if area.width() > 4.0 && area.height() > 4.0 {
                    let v = app.view;
                    app.view.center = v.to_model(d, area.center());
                    app.view.scale = (v.scale * (d.width() / area.width()).min(d.height() / area.height()) as f64).min(1e3);
                    app.stop_tool();
                }
            }
        }
    } else if resp.clicked() {
        if let Some(m) = resp.interact_pointer_pos() {
            app.click(app.view.to_model(d, m), sheet_at(app, m));
        }
    }
}

/// The other sizes of a sheet, drawn over the base size.
fn draw_sizes(app: &App, p: &Painter, s: &Sheet) {
    let Some((n, from)) = app.nest.as_ref().zip(s.from) else { return };
    // Measured once: a sheet has thousands of places, and measuring it looks at all of them.
    let origin = s.to_desk(Pt::default());
    for (k, (z, sheets)) in n.axis.sizes.iter().zip(&n.sheets).enumerate() {
        if z.step == 0.0 || app.nest_one.as_ref().is_some_and(|o| *o != z.name) {
            continue;
        }
        let st = Stroke::new(1.0, super::bars::size_color(k, n.axis.sizes.len()));
        for o in sheets.get(&from).iter().flat_map(|q| &q.objects) {
            let Drawn::Line { pts, closed } = &o.shape else { continue };
            let mut pts = pts.clone();
            if *closed {
                pts.extend(pts.first().copied());
            }
            let dense = smooth(&pts).0;
            p.add(Shape::line(dense.iter().map(|&q| app.view.to_screen(app.desk, origin + q)).collect(), st));
        }
    }
}

/// The picked point, and where it is being dragged to.
fn picked(app: &App, p: &Painter, mouse: Option<Pos2>) {
    let Some(k) = app.picked else { return };
    let Some((s, q)) = app.pattern().sheet(k.sheet).zip(app.pattern().position(k)) else { return };
    let at = app.view.to_screen(app.desk, s.to_desk(q));
    p.circle_stroke(at, 6.0, Stroke::new(2.0, theme::WARN));
    if let (Some(from), Some(m)) = (app.drag, mouse) {
        let to = at + (m - app.view.to_screen(app.desk, from));
        p.line_segment([at, to], Stroke::new(1.0, theme::WARN));
        cross(p, to, theme::WARN);
        let by = app.view.to_model(app.desk, m) - from;
        p.text(to + vec2(10.0, -10.0), Align2::LEFT_BOTTOM, format!("X {}   Y {}", app.unit.show(by.x), app.unit.show(by.y)), FontId::proportional(12.0), theme::TEXT);
    }
}

fn draw_sheet(app: &App, p: &Painter, s: &Sheet, r: Rect) {
    let (v, d, show) = (&app.view, app.desk, app.show);
    let current = Some(s.id) == app.pattern().current;
    p.rect_filled(r, 2.0, theme::SHEET);
    let edge = if app.selected.contains(&s.id) {
        Stroke::new(2.0, theme::WARN)
    } else if current {
        Stroke::new(1.5, theme::ACCENT)
    } else {
        Stroke::new(1.0, Color32::from_white_alpha(70))
    };
    p.rect_stroke(r, 2.0, edge, StrokeKind::Inside);
    let inside = p.with_clip_rect(r.intersect(p.clip_rect()));
    let (low, b) = (s.bounds().min, s.placed());
    if show.grid {
        grid(v, d, &inside, r);
    }
    let at = |q: Pt| v.to_screen(d, q - low + s.at);
    for o in &s.objects {
        let Some(layer) = app.pattern().layers.iter().find(|l| l.id == o.layer).filter(|l| l.visible) else { continue };
        let c = if show.layer_colors { Color32::from_rgb(layer.color[0], layer.color[1], layer.color[2]) } else { theme::TEXT };
        match &o.shape {
            Drawn::Point(q) => cross(&inside, at(*q), theme::ACCENT),
            Drawn::Line { pts, closed } => {
                let mut pts = pts.clone();
                if *closed {
                    pts.extend(pts.first().copied());
                }
                let (path, _) = smooth(&pts);
                inside.add(Shape::line(path.iter().map(|&q| at(q)).collect(), Stroke::new(1.2, c)));
                let marks = marked(&pts.iter().map(|q| at(q.at)).collect::<Vec<_>>());
                for (q, mark) in pts.iter().zip(marks) {
                    let movable = app.tool.uses_points() && (q.rec.is_some() || s.from.is_none());
                    if movable {
                        inside.rect_filled(Rect::from_center_size(at(q.at), vec2(5.0, 5.0)), 0.0, if q.corner { theme::ACCENT } else { theme::RED });
                        continue;
                    }
                    if q.corner && !mark {
                        continue;
                    }
                    if q.corner {
                        inside.rect_stroke(Rect::from_center_size(at(q.at), vec2(4.0, 4.0)), 0.0, Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
                    } else if show.curve_points {
                        cross(&inside, at(q.at), theme::RED);
                    }
                }
            }
            Drawn::Notch { at: q, angle, depth } if show.notches => {
                let end = Pt::new(q.x + depth * angle.cos(), q.y + depth * angle.sin());
                inside.line_segment([at(*q), at(end)], Stroke::new(1.5, theme::WARN));
            }
            Drawn::Notch { .. } => {}
            Drawn::Text { at: q, text } => {
                inside.text(at(*q), Align2::LEFT_BOTTOM, text, FontId::proportional(12.0), theme::TEXT_DIM);
            }
            Drawn::Grain { a, b } => {
                let (a, b) = (at(*a), at(*b));
                let st = Stroke::new(1.0, Color32::from_rgb(120, 230, 160));
                inside.line_segment([a, b], st);
                let n = (b - a).normalized() * 7.0;
                for (e, n) in [(a, n), (b, -n)] {
                    inside.line_segment([e, e + n + n.rot90() * 0.5], st);
                    inside.line_segment([e, e + n - n.rot90() * 0.5], st);
                }
            }
        }
    }
    if let Some(q) = s.piece.as_ref().filter(|q| show.seams && !q.cut.is_empty()) {
        // Drawn piece by piece: where a line turns back on itself, as at a slit, one long line would shoot out.
        let l: Vec<Pos2> = q.cut.iter().flatten().map(|&q| at(q)).collect();
        for (a, b) in l.iter().zip(l.iter().cycle().skip(1)) {
            inside.line_segment([*a, *b], Stroke::new(1.2, theme::SEAM));
        }
    }
    if show.titles && r.width() > 40.0 {
        inside.text(r.left_top() + vec2(5.0, 3.0), Align2::LEFT_TOP, &s.name, FontId::proportional(12.0), theme::TEXT_DIM);
    }
    if show.ruler && current {
        ruler(app, &inside, r, b.width(), b.height());
    }
}

fn cross(p: &Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.0, color);
    p.line_segment([c - vec2(3.0, 3.0), c + vec2(3.0, 3.0)], s);
    p.line_segment([c + vec2(-3.0, 3.0), c + vec2(3.0, -3.0)], s);
}

/// A round step (1, 2, 5, 10 ...) in mm that covers at least `px` screen points.
fn step(scale: f64, px: f64) -> f64 {
    let least = px / scale;
    let ten = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|k| k * ten).find(|s| *s >= least).unwrap_or(ten * 10.0)
}

/// Dots every 10 mm, or further apart when the sheet is small on screen.
fn grid(v: &View, d: Rect, p: &Painter, r: Rect) {
    let g = step(v.scale, 9.0).max(10.0) * v.scale;
    let seen = r.intersect(d);
    let first = |from: f32, start: f32| from as f64 + (((start - from) as f64) / g).ceil() * g;
    let mut x = first(r.left(), seen.left());
    while x < seen.right() as f64 {
        // Counted from the lower left corner of the sheet.
        let mut y = r.bottom() as f64 - (((r.bottom() - seen.bottom()) as f64) / g).ceil() * g;
        while y > seen.top() as f64 {
            p.rect_filled(Rect::from_center_size(pos2(x as f32, y as f32), vec2(1.0, 1.0)), 0.0, Color32::from_white_alpha(70));
            y -= g;
        }
        x += g;
    }
}

fn ruler(app: &App, p: &Painter, r: Rect, w: f64, h: f64) {
    let g = step(app.view.scale, 60.0);
    let (st, f) = (Stroke::new(1.0, theme::TEXT_DIM), FontId::proportional(10.0));
    let k = app.view.scale;
    // Only the marks on view: a stray point far away can make a sheet kilometres wide.
    let seen = r.intersect(p.clip_rect());
    let marks = |from: f32, to: f32, all: f64| {
        let (a, b) = ((from as f64 / (g * k)).floor().max(0.0), (to as f64 / (g * k)).ceil().min(all / g));
        (a as i64)..=(b.min(a + 400.0) as i64)
    };
    for n in marks(seen.left() - r.left(), seen.right() - r.left(), w) {
        let x = r.left() + (n as f64 * g * k) as f32;
        p.line_segment([pos2(x, r.bottom()), pos2(x, r.bottom() - 8.0)], st);
        p.text(pos2(x + 2.0, r.bottom() - 2.0), Align2::LEFT_BOTTOM, app.unit.show(n as f64 * g), f.clone(), theme::TEXT_DIM);
    }
    for n in marks(r.bottom() - seen.bottom(), r.bottom() - seen.top(), h).filter(|n| *n > 0) {
        let y = r.bottom() - (n as f64 * g * k) as f32;
        p.line_segment([pos2(r.left(), y), pos2(r.left() + 8.0, y)], st);
        p.text(pos2(r.left() + 10.0, y), Align2::LEFT_CENTER, app.unit.show(n as f64 * g), f.clone(), theme::TEXT_DIM);
    }
}

fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let t = if d.length_sq() > 0.0 { ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + d * t)
}

/// Texts for the five fields: object, sheet, size of the sheet, position, nothing.
pub fn under_cursor(app: &App, ui: &Ui) -> [String; 5] {
    let mut out: [String; 5] = Default::default();
    let Some(m) = ui.input(|i| i.pointer.hover_pos()).filter(|m| app.desk.contains(*m)) else { return out };
    let Some(s) = sheet_at(app, m).and_then(|id| app.pattern().sheet(id)) else { return out };
    let b = s.bounds();
    let here = app.view.to_model(app.desk, m) - s.at + b.min;
    out[1] = s.name.clone();
    out[2] = format!("{} × {}", app.unit.show(b.width() - 2.0 * crate::model::MARGIN), app.unit.show(b.height() - 2.0 * crate::model::MARGIN));
    out[3] = format!("X {}   Y {}", app.unit.show(here.x), app.unit.show(here.y));
    let at = |q: Pt| app.view.to_screen(app.desk, q - b.min + s.at);
    let mut near: Vec<(f32, String)> = Vec::new();
    let mut count = [0usize; 5];
    for o in &s.objects {
        let (kind, name, dist) = match &o.shape {
            Drawn::Point(q) => (0, "Point", m.distance(at(*q))),
            Drawn::Line { pts, closed } => {
                let mut pts = pts.clone();
                if *closed {
                    pts.extend(pts.first().copied());
                }
                let (path, _) = smooth(&pts);
                (1, "Line", path.windows(2).map(|w| distance(m, at(w[0]), at(w[1]))).fold(f32::INFINITY, f32::min))
            }
            Drawn::Notch { at: q, .. } => (2, "Notch", m.distance(at(*q))),
            Drawn::Text { at: q, .. } => (3, "Text", m.distance(at(*q))),
            Drawn::Grain { a, b } => (4, "Axis", distance(m, at(*a), at(*b))),
        };
        count[kind] += 1;
        if dist <= NEAR {
            near.push((dist, format!("{name} {}", count[kind])));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, name)) = near.first() {
        out[0] = if near.len() > 1 { format!("{}#{name}", near.len()) } else { name.clone() };
    }
    out
}

/// Which points of a line get a square: those where it turns, and those that stand well apart.
/// Imported outlines hold every small step of their curves, which would run into a thick band.
fn marked(p: &[Pos2]) -> Vec<bool> {
    let n = p.len();
    (0..n)
        .map(|i| {
            if i == 0 || i + 1 == n {
                return true;
            }
            let (a, b) = (p[i] - p[i - 1], p[i + 1] - p[i]);
            let turn = a.angle() - b.angle();
            turn.cos() < 0.97 || a.length().min(b.length()) >= 12.0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_steps_of_a_curve_get_no_square() {
        // A quarter circle in 90 steps of about 2 points, then a corner and a long straight side.
        let mut p: Vec<Pos2> = (0..=90).map(|a| pos2(100.0 * (a as f32).to_radians().cos(), 100.0 * (a as f32).to_radians().sin())).collect();
        p.extend([pos2(0.0, 0.0), pos2(50.0, 0.0), pos2(100.0, 0.0)]);
        let m = marked(&p);
        assert!(m[0] && m[90] && m[91] && m[92], "ends, corner and the point on the straight side");
        assert_eq!(m.iter().filter(|m| **m).count(), 5);
    }
}
