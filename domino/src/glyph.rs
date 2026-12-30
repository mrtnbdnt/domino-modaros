//! Function-column icons, drawn in code as small coloured pictures. Each shows the same idea as
//! Diamino's button in that position, but the drawings are original: never copy Lectra's bitmaps.
//! Every icon is laid out on a unit square and scaled into the button rect.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const CLOTH: Color32 = Color32::from_rgb(74, 142, 112);
const PIECE: Color32 = Color32::from_rgb(240, 190, 148);
const GREEN: Color32 = Color32::from_rgb(92, 214, 140);
const GREY: Color32 = Color32::from_rgb(150, 146, 152);
const STEEL: Color32 = Color32::from_rgb(222, 224, 232);
const RED: Color32 = Color32::from_rgb(240, 82, 78);
const YELLOW: Color32 = Color32::from_rgb(255, 224, 72);
const BLUE: Color32 = Color32::from_rgb(104, 116, 255);
const INK: Color32 = Color32::from_rgb(18, 24, 34);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    RejectGroup,
    RestoreSaved,
    Lowering,
    Fuse,
    Marriage,
    CutPiece,
    Zoom,
    Overlaps,
    BarV,
    BarH,
    EndBar,
    ZoomIn,
    Whole,
    ZoomOut,
    SliceV,
    SliceH,
    Finish,
    Optimize,
    ShakeAll,
    ShakeZone,
    ShakeSelected,
    Up,
    Down,
    Left,
    Right,
}

/// Maps unit-square coordinates into the drawing area.
struct Pen<'a> {
    p: &'a Painter,
    r: Rect,
    /// Outline width.
    w: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.r.min + Vec2::new(x * self.r.width(), y * self.r.height())
    }
    fn len(&self, v: f32) -> f32 {
        v * self.r.width().min(self.r.height())
    }
    /// A filled convex shape with a dark outline.
    fn poly(&self, pts: &[(f32, f32)], fill: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p.add(Shape::convex_polygon(v, fill, Stroke::new(self.w, INK)));
    }
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, fill: Color32) {
        self.poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], fill);
    }
    /// A garment-piece silhouette (slanted shoulder) in a box.
    fn piece(&self, x0: f32, y0: f32, x1: f32, y1: f32, fill: Color32) {
        let (w, h) = (x1 - x0, y1 - y0);
        self.poly(&[(x0, y0), (x0 + 0.72 * w, y0), (x1, y0 + 0.35 * h), (x1, y1), (x0, y1)], fill);
    }
    fn line(&self, pts: &[(f32, f32)], width: f32, col: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p.add(Shape::line(v, Stroke::new(self.w * width, col)));
    }
    /// A line with a dark edge, so it reads on any colour.
    fn bar(&self, pts: &[(f32, f32)], width: f32, col: Color32) {
        self.line(pts, width + 2.0, INK);
        self.line(pts, width, col);
    }
    /// A solid block arrow from `a` to `b`; `t` is the shaft's half thickness.
    fn arrow(&self, a: (f32, f32), b: (f32, f32), t: f32, col: Color32) {
        let (pa, pb) = (self.at(a.0, a.1), self.at(b.0, b.1));
        let d = (pb - pa).normalized();
        let n = d.rot90();
        let t = self.len(t);
        let neck = pb - d * (t * 2.4).min((pb - pa).length() * 0.7);
        let s = Stroke::new(self.w, INK);
        self.p.add(Shape::convex_polygon(vec![pa + n * t, neck + n * t, neck - n * t, pa - n * t], col, s));
        self.p.add(Shape::convex_polygon(vec![pb, neck + n * t * 2.2, neck - n * t * 2.2], col, s));
    }
    /// A thick curved arrow round `c`, from angle `a0` to `a1`.
    fn curved(&self, c: (f32, f32), rad: f32, a0: f32, a1: f32, col: Color32) {
        let c = self.at(c.0, c.1);
        let r = self.len(rad);
        let pts: Vec<Pos2> = (0..=20).map(|k| c + Vec2::angled(a0 + (a1 - a0) * k as f32 / 20.0) * r).collect();
        let end = pts[20];
        self.p.add(Shape::line(pts.clone(), Stroke::new(self.len(0.17), INK)));
        self.p.add(Shape::line(pts, Stroke::new(self.len(0.11), col)));
        let d = Vec2::angled(a1 + if a1 > a0 { FRAC_PI_2 } else { -FRAC_PI_2 });
        let h = self.len(0.20);
        self.p.add(Shape::convex_polygon(vec![end + d * h, end + d.rot90() * h * 0.9, end - d.rot90() * h * 0.9], col, Stroke::new(self.w, INK)));
    }
    /// A strip of marker: cloth with five pieces on it.
    fn marker(&self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.rect(x0, y0, x1, y1, CLOTH);
        let (w, h) = (x1 - x0, y1 - y0);
        for (a, b, c, d) in [(0.05, 0.08, 0.40, 0.46), (0.05, 0.56, 0.30, 0.92), (0.36, 0.56, 0.62, 0.92), (0.46, 0.08, 0.95, 0.40), (0.68, 0.50, 0.95, 0.92)] {
            self.piece(x0 + a * w, y0 + b * h, x0 + c * w, y0 + d * h, PIECE);
        }
    }
    fn gear(&self, c: (f32, f32), rad: f32) {
        let c = self.at(c.0, c.1);
        let r = self.len(rad);
        for (grow, col) in [(self.w, INK), (0.0, STEEL)] {
            for k in 0..8 {
                let d = Vec2::angled(k as f32 / 8.0 * TAU);
                self.p.line_segment([c, c + d * (r + grow)], Stroke::new(r * 0.36 + 2.0 * grow, col));
            }
            self.p.circle_filled(c, r * 0.76 + grow, col);
        }
        self.p.circle(c, r * 0.32, GREY, Stroke::new(self.w, INK));
    }
    /// The shaker: a plate pushing left with two arrows. The pieces go left of x = 0.44.
    fn press(&self) {
        self.rect(0.50, 0.06, 0.60, 0.94, STEEL);
        self.arrow((0.94, 0.28), (0.66, 0.28), 0.07, Color32::WHITE);
        self.arrow((0.94, 0.72), (0.66, 0.72), 0.07, Color32::WHITE);
    }
}

/// Paints `g` inside `rect`. `col` colours the plain arrow-pad triangles.
pub fn paint(p: &Painter, rect: Rect, g: Glyph, col: Color32) {
    let w = (rect.width().min(rect.height()) / 34.0).clamp(0.7, 1.6);
    let pen = Pen { p, r: rect, w };
    let tri = |pts: &[(f32, f32)]| pen.poly(pts, col.gamma_multiply(0.75));
    match g {
        Glyph::RejectGroup => {
            pen.marker(0.04, 0.44, 0.96, 0.96);
            pen.arrow((0.5, 0.62), (0.5, 0.02), 0.10, RED);
        }
        Glyph::RestoreSaved => {
            pen.marker(0.04, 0.44, 0.96, 0.96);
            pen.curved((0.34, 0.52), 0.38, -PI * 0.72, -PI * 0.08, RED);
        }
        Glyph::Lowering => {
            pen.piece(0.04, 0.04, 0.58, 0.24, GREEN);
            pen.piece(0.04, 0.40, 0.58, 0.60, GREEN);
            pen.piece(0.04, 0.76, 0.58, 0.96, GREEN);
            pen.piece(0.70, 0.14, 0.96, 0.56, GREEN);
            for (x, y) in [(0.30, 0.16), (0.30, 0.52), (0.83, 0.50)] {
                pen.arrow((x, y), (x, y + 0.27), 0.05, Color32::WHITE);
            }
        }
        Glyph::Fuse => {
            pen.poly(&[(0.50, 0.40), (0.72, 0.36), (0.96, 0.06), (0.96, 0.94), (0.50, 0.94)], GREEN);
            pen.poly(&[(0.04, 0.12), (0.34, 0.12), (0.56, 0.42), (0.56, 0.94), (0.04, 0.94)], PIECE);
            pen.line(&[(0.17, 0.52), (0.35, 0.74)], 1.8, INK);
            pen.line(&[(0.35, 0.52), (0.17, 0.74)], 1.8, INK);
            for x in [0.45, 0.67] {
                p.extend(Shape::dashed_line(&[pen.at(x, 0.42), pen.at(x, 0.92)], Stroke::new(w * 1.2, INK), pen.len(0.08), pen.len(0.06)));
            }
        }
        Glyph::Marriage => {
            pen.piece(0.26, 0.04, 0.78, 0.26, GREEN);
            pen.piece(0.04, 0.36, 0.50, 0.64, GREEN);
            pen.piece(0.70, 0.30, 0.96, 0.72, GREEN);
            pen.piece(0.12, 0.76, 0.72, 0.96, GREEN);
            pen.bar(&[(0.50, 0.14), (0.84, 0.50), (0.42, 0.86), (0.27, 0.50), (0.50, 0.14)], 1.8, BLUE);
        }
        Glyph::CutPiece => {
            pen.poly(&[(0.04, 0.50), (0.40, 0.26), (0.96, 0.22), (0.96, 0.50)], GREEN);
            pen.rect(0.04, 0.60, 0.96, 0.92, GREEN);
            pen.poly(&[(0.64, 0.04), (0.90, 0.04), (0.90, 0.62), (0.64, 0.88)], STEEL);
            pen.line(&[(0.73, 0.08), (0.73, 0.76)], 1.0, GREY);
            pen.curved((0.32, 0.52), 0.22, PI * 0.5, PI * 1.5, BLUE);
        }
        Glyph::Zoom => {
            pen.bar(&[(0.40, 0.62), (0.12, 0.90)], 5.0, STEEL);
            p.circle(pen.at(0.58, 0.40), pen.len(0.33), Color32::from_rgb(250, 160, 60), Stroke::new(w, INK));
            p.circle(pen.at(0.58, 0.40), pen.len(0.25), Color32::from_rgb(60, 190, 250), Stroke::new(w, INK));
            p.circle_filled(pen.at(0.50, 0.31), pen.len(0.06), Color32::from_white_alpha(220));
        }
        Glyph::Overlaps => {
            pen.poly(&[(0.05, 0.14), (0.58, 0.14), (0.72, 0.28), (0.72, 0.58), (0.05, 0.58)], GREY);
            pen.poly(&[(0.36, 0.38), (0.95, 0.38), (0.95, 0.72), (0.80, 0.90), (0.36, 0.90)], GREEN);
            pen.rect(0.36, 0.38, 0.72, 0.58, RED);
        }
        Glyph::BarV => {
            pen.marker(0.02, 0.08, 0.98, 0.92);
            pen.bar(&[(0.5, 0.02), (0.5, 0.98)], 3.0, Color32::WHITE);
        }
        Glyph::BarH => {
            pen.marker(0.02, 0.08, 0.98, 0.92);
            pen.bar(&[(0.0, 0.52), (1.0, 0.52)], 3.0, Color32::WHITE);
        }
        Glyph::EndBar => {
            pen.rect(0.02, 0.08, 0.98, 0.92, CLOTH.gamma_multiply(0.65));
            pen.piece(0.06, 0.16, 0.44, 0.46, PIECE);
            pen.piece(0.06, 0.54, 0.38, 0.84, PIECE);
            pen.bar(&[(0.60, 0.02), (0.60, 0.98)], 3.0, YELLOW);
        }
        Glyph::ZoomIn => {
            pen.rect(0.08, 0.04, 0.92, 0.96, CLOTH);
            pen.piece(0.08, 0.12, 0.80, 0.46, PIECE);
            pen.piece(0.08, 0.56, 0.42, 0.96, PIECE);
            pen.piece(0.52, 0.56, 0.84, 0.96, PIECE);
        }
        Glyph::Whole => {
            pen.arrow((0.50, 0.5), (0.02, 0.5), 0.12, RED);
            pen.arrow((0.50, 0.5), (0.98, 0.5), 0.12, RED);
            let (a, b) = (pen.at(0.42, 0.5), pen.at(0.58, 0.5));
            p.line_segment([a, b], Stroke::new(pen.len(0.24) - w, RED));
        }
        Glyph::ZoomOut => pen.marker(0.20, 0.28, 0.80, 0.72),
        Glyph::SliceV => {
            pen.rect(0.02, 0.06, 0.30, 0.94, CLOTH);
            pen.piece(0.05, 0.12, 0.27, 0.46, GREY);
            pen.piece(0.05, 0.56, 0.25, 0.88, GREY);
            pen.rect(0.70, 0.06, 0.98, 0.94, CLOTH);
            pen.piece(0.74, 0.12, 0.95, 0.46, PIECE);
            pen.piece(0.74, 0.56, 0.95, 0.88, PIECE);
            pen.line(&[(0.30, 0.06), (0.26, 0.30), (0.33, 0.50), (0.27, 0.72), (0.31, 0.94)], 1.8, YELLOW);
            pen.line(&[(0.70, 0.06), (0.66, 0.30), (0.73, 0.50), (0.67, 0.72), (0.71, 0.94)], 1.8, YELLOW);
            pen.arrow((0.36, 0.5), (0.66, 0.5), 0.08, Color32::WHITE);
        }
        Glyph::SliceH => {
            pen.rect(0.04, 0.02, 0.96, 0.30, CLOTH);
            pen.piece(0.10, 0.05, 0.46, 0.26, PIECE);
            pen.piece(0.54, 0.05, 0.90, 0.26, PIECE);
            pen.rect(0.04, 0.70, 0.96, 0.98, CLOTH);
            pen.piece(0.10, 0.75, 0.46, 0.95, GREY);
            pen.piece(0.54, 0.75, 0.90, 0.95, GREY);
            pen.line(&[(0.04, 0.30), (0.28, 0.33), (0.50, 0.28), (0.74, 0.33), (0.96, 0.30)], 1.8, YELLOW);
            pen.line(&[(0.04, 0.70), (0.28, 0.67), (0.50, 0.72), (0.74, 0.67), (0.96, 0.70)], 1.8, YELLOW);
            pen.arrow((0.5, 0.64), (0.5, 0.35), 0.08, Color32::WHITE);
        }
        Glyph::Finish => {
            pen.marker(0.02, 0.06, 0.98, 0.94);
            for (dx, col) in [(0.03, RED), (0.0, YELLOW)] {
                let q = |pts: [(f32, f32); 3]| {
                    let v = pts.iter().map(|&(x, y)| pen.at(x + dx, y + dx)).collect();
                    p.add(Shape::convex_polygon(v, col, Stroke::NONE));
                };
                q([(0.72, 0.02), (0.26, 0.56), (0.52, 0.54)]);
                q([(0.46, 0.46), (0.74, 0.42), (0.24, 0.96)]);
            }
        }
        Glyph::Optimize => {
            pen.marker(0.02, 0.06, 0.98, 0.94);
            pen.gear((0.34, 0.60), 0.29);
            pen.gear((0.72, 0.36), 0.24);
        }
        Glyph::ShakeAll | Glyph::ShakeZone | Glyph::ShakeSelected => {
            pen.rect(0.02, 0.02, 0.98, 0.98, CLOTH);
            let sel = if g == Glyph::ShakeSelected { YELLOW } else { PIECE };
            pen.piece(0.08, 0.08, 0.40, 0.34, PIECE);
            pen.piece(0.08, 0.40, 0.42, 0.64, sel);
            pen.piece(0.08, 0.70, 0.36, 0.92, PIECE);
            if g == Glyph::ShakeZone {
                p.rect_filled(Rect::from_min_max(pen.at(0.05, 0.05), pen.at(0.46, 0.95)), 0.0, YELLOW.gamma_multiply(0.45));
                for k in 0..6 {
                    let y = 0.12 + k as f32 * 0.15;
                    pen.line(&[(0.05, y + 0.08), (0.46, y - 0.06)], 0.9, YELLOW);
                }
            }
            pen.press();
        }
        Glyph::Up => tri(&[(0.20, 0.68), (0.80, 0.68), (0.50, 0.30)]),
        Glyph::Down => tri(&[(0.20, 0.32), (0.80, 0.32), (0.50, 0.70)]),
        Glyph::Left => tri(&[(0.68, 0.20), (0.68, 0.80), (0.30, 0.50)]),
        Glyph::Right => tri(&[(0.32, 0.20), (0.32, 0.80), (0.70, 0.50)]),
    }
}
