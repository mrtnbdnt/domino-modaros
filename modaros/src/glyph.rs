//! Icons, drawn in code from `assets/icons.txt`. Each shows the same idea as Modaris's button in
//! that position, but the drawings are original: never copy Lectra's bitmaps.
//!
//! One icon per line: `NAME [WxH]: op; op; ...` on a 120 x 28 canvas unless a size is given.
//! Lines starting with `@` are shared shapes. Operations (points are `x,y`, y goes down):
//! `l c pts` line, `d c pts` dashed line, `b c w pts` line of width w, `s c pts` smooth curve,
//! `S c pts` dashed curve, `f c pts` filled shape, `p c pts` filled shape with an outline,
//! `G c c pts` filled shape that goes from the first colour at the top to the second at the bottom,
//! `o c x,y r` circle, `O c x,y r` disc, `q c x,y` small square, `x c x,y` cross,
//! `a c from to` thin arrow, `A c from to` block arrow, `t c x,y size text` text,
//! `@name x,y scale [turn]` a shared shape (a negative scale mirrors it left to right).
//! Colours are one letter (see `color`) or `#rrggbb`, with two more digits for how solid it is.
//! The page buttons are made by `tools/page_icons.py`.

use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::collections::HashMap;
use std::sync::OnceLock;

const SOURCE: &str = include_str!("../assets/icons.txt");

#[derive(Clone, Debug)]
enum Op {
    Line(Color32, f32, Vec<Pos2>, bool),
    Fill(Color32, bool, Vec<Pos2>, Vec<[usize; 3]>),
    Shade(Color32, Color32, Vec<Pos2>, Vec<[usize; 3]>),
    Circle(Color32, Pos2, f32, bool),
    Square(Color32, Pos2),
    Cross(Color32, Pos2),
    Arrow(Color32, Pos2, Pos2),
    Text(Color32, Pos2, f32, String),
    Use(String, Pos2, f32, f32),
}

struct Icon {
    size: (f32, f32),
    ops: Vec<Op>,
}

const INK: Color32 = Color32::from_rgb(20, 24, 32);

fn color(c: &str) -> Result<Color32, String> {
    if let Some(h) = c.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).map_err(|_| format!("unknown colour {c}"))?;
        let [r, g, b, a] = match h.len() {
            6 => (v << 8 | 0xff).to_be_bytes(),
            8 => v.to_be_bytes(),
            _ => return Err(format!("unknown colour {c}")),
        };
        return Ok(Color32::from_rgba_unmultiplied(r, g, b, a));
    }
    let (r, g, b) = match c {
        "k" => return Ok(INK),
        "w" => (250, 251, 253),
        "e" => (226, 230, 234),
        "n" => (128, 132, 140),
        "s" => (74, 80, 92),
        "r" => (232, 32, 32),
        "b" => (36, 60, 232),
        "c" => (72, 214, 240),
        "y" => (252, 226, 40),
        "o" => (240, 158, 40),
        "g" => (30, 170, 70),
        "m" => (214, 70, 232),
        "u" => (150, 132, 226),
        "p" => (240, 150, 124),
        "1" => (238, 203, 173),
        "3" => (255, 190, 203),
        "5" => (205, 181, 205),
        "6" => (110, 178, 206),
        "7" => (155, 205, 155),
        "8" => (238, 220, 130),
        _ => return Err(format!("unknown colour {c}")),
    };
    Ok(Color32::from_rgb(r, g, b))
}

fn point(s: &str) -> Result<Pos2, String> {
    let (x, y) = s.split_once(',').ok_or(format!("not a point: {s}"))?;
    Ok(pos2(num(x)?, num(y)?))
}

fn num(s: &str) -> Result<f32, String> {
    s.parse().map_err(|_| format!("not a number: {s}"))
}

/// A smooth curve through the points (Catmull-Rom).
fn smooth(p: &[Pos2]) -> Vec<Pos2> {
    let mut out = Vec::new();
    for i in 0..p.len().saturating_sub(1) {
        let (a, b, c, d) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(p.len() - 1)]);
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            out.push(pos2(f(a.x, b.x, c.x, d.x), f(a.y, b.y, c.y, d.y)));
        }
    }
    out.extend(p.last());
    out
}

fn triangles(p: &[Pos2]) -> Option<Vec<[usize; 3]>> {
    let poly: Vec<crate::geom::Pt> = p.iter().map(|p| crate::geom::Pt::new(p.x as f64, p.y as f64)).collect();
    let mut t = crate::geom::triangulate(&poly);
    // `triangulate` counts the points anticlockwise.
    if crate::geom::ccw_points(&poly).first() != poly.first() {
        t.iter_mut().flatten().for_each(|k| *k = p.len() - 1 - *k);
    }
    Some(t).filter(|t| !t.is_empty())
}

fn op(s: &str) -> Result<Op, String> {
    let w: Vec<&str> = s.split_whitespace().collect();
    let arg = |k: usize| w.get(k).copied().ok_or(format!("too short: {s}"));
    let pts = |from: usize, least: usize| -> Result<Vec<Pos2>, String> {
        let p = w.iter().skip(from).map(|p| point(p)).collect::<Result<Vec<_>, _>>()?;
        if p.len() < least { Err(format!("too few points: {s}")) } else { Ok(p) }
    };
    if let Some(name) = arg(0)?.strip_prefix('@') {
        let turn = w.get(3).map_or(Ok(0.0), |t| num(t))?;
        return Ok(Op::Use(name.into(), point(arg(1)?)?, num(arg(2)?)?, turn.to_radians()));
    }
    let c = color(arg(1)?)?;
    Ok(match w[0] {
        "l" => Op::Line(c, 1.0, pts(2, 2)?, false),
        "d" => Op::Line(c, 1.0, pts(2, 2)?, true),
        "b" => Op::Line(c, num(arg(2)?)?, pts(3, 2)?, false),
        "s" => Op::Line(c, 1.0, smooth(&pts(2, 2)?), false),
        "S" => Op::Line(c, 1.0, smooth(&pts(2, 2)?), true),
        "f" | "p" => {
            let p = pts(2, 3)?;
            let tri = triangles(&p).ok_or(format!("cannot fill: {s}"))?;
            Op::Fill(c, w[0] == "p", p, tri)
        }
        "G" => {
            let p = pts(3, 3)?;
            let tri = triangles(&p).ok_or(format!("cannot fill: {s}"))?;
            Op::Shade(c, color(arg(2)?)?, p, tri)
        }
        "o" | "O" => Op::Circle(c, point(arg(2)?)?, num(arg(3)?)?, w[0] == "O"),
        "q" => Op::Square(c, point(arg(2)?)?),
        "x" => Op::Cross(c, point(arg(2)?)?),
        "a" => Op::Arrow(c, point(arg(2)?)?, point(arg(3)?)?),
        "A" => {
            let (a, b) = (point(arg(2)?)?, point(arg(3)?)?);
            let d = (b - a).normalized();
            let n = vec2(-d.y, d.x);
            let neck = b - d * 6.0;
            let p = vec![a + n * 1.7, neck + n * 1.7, neck + n * 4.5, b, neck - n * 4.5, neck - n * 1.7, a - n * 1.7];
            let tri = triangles(&p).unwrap_or_default();
            Op::Fill(c, false, p, tri)
        }
        "t" => Op::Text(c, point(arg(2)?)?, num(arg(3)?)?, w[4..].join(" ")),
        k => return Err(format!("unknown operation {k}")),
    })
}

fn parse(src: &str) -> Result<HashMap<String, Icon>, String> {
    let mut out = HashMap::new();
    for l in src.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (head, body) = l.split_once(':').ok_or(format!("no name: {l}"))?;
        let mut h = head.split_whitespace();
        let name = h.next().unwrap_or_default().to_string();
        let size = match h.next().and_then(|s| s.split_once('x')) {
            Some((w, h)) => (num(w)?, num(h)?),
            None => (120.0, 28.0),
        };
        let ops = body.split(';').map(str::trim).filter(|o| !o.is_empty()).map(|o| op(o).map_err(|e| format!("{name}: {e}"))).collect::<Result<Vec<_>, _>>()?;
        if ops.is_empty() || out.insert(name.clone(), Icon { size, ops }).is_some() {
            return Err(format!("{name}: empty or defined twice"));
        }
    }
    for (n, i) in &out {
        for o in &i.ops {
            if let Op::Use(u, ..) = o {
                let shared = out.get(&format!("@{u}")).ok_or(format!("{n}: no shape @{u}"))?;
                // One level of nesting is enough, and it rules out endless loops.
                if n.starts_with('@') && shared.ops.iter().any(|o| matches!(o, Op::Use(..))) {
                    return Err(format!("{n}: @{u} is nested too deeply"));
                }
            }
        }
    }
    Ok(out)
}

/// A set of icons read from text. Domino has its own set in the same format.
pub struct Icons(HashMap<String, Icon>);

impl Icons {
    pub fn read(src: &str) -> Result<Icons, String> {
        parse(src).map(Icons)
    }

    pub fn has(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }

    /// Draws the icon centred in `rect`. False when there is none.
    pub fn paint(&self, p: &Painter, rect: Rect, id: &str) -> bool {
        let Some(i) = self.0.get(id) else { return false };
        let k = (rect.width() / i.size.0).min(rect.height() / i.size.1);
        let place = Place { at: rect.center() - vec2(i.size.0, i.size.1) * k / 2.0, k, mirror: 1.0, turn: 0.0 };
        self.draw(p, i, place, k);
        true
    }
}

fn icons() -> &'static Icons {
    static ICONS: OnceLock<Icons> = OnceLock::new();
    ICONS.get_or_init(|| Icons(parse(SOURCE).unwrap_or_default()))
}

/// Checks that every drawing can be read.
pub fn check() -> Result<(), String> {
    parse(SOURCE).map(|_| ())
}

pub fn has(id: &str) -> bool {
    icons().has(id)
}

/// Draws the icon centred in `rect`. False when there is none.
pub fn paint(p: &Painter, rect: Rect, id: &str) -> bool {
    icons().paint(p, rect, id)
}

#[derive(Clone, Copy)]
struct Place {
    at: Pos2,
    k: f32,
    mirror: f32,
    turn: f32,
}

impl Place {
    fn put(&self, p: Pos2) -> Pos2 {
        let (s, c) = self.turn.sin_cos();
        let (x, y) = (p.x * self.k * self.mirror, p.y * self.k);
        self.at + vec2(x * c - y * s, x * s + y * c)
    }
}

impl Icons {
    /// `px` is the size of one canvas unit, which keeps line widths equal inside shared shapes.
    fn draw(&self, p: &Painter, i: &Icon, at: Place, px: f32) {
        let pen = |c: Color32, w: f32| Stroke::new((w * px).max(1.0), c);
        for o in &i.ops {
            match o {
                Op::Line(c, w, pts, dashed) => {
                    let pts: Vec<Pos2> = pts.iter().map(|&q| at.put(q)).collect();
                    let width = if *w > 1.0 { w * at.k / px } else { 1.0 };
                    if *dashed {
                        p.extend(Shape::dashed_line(&pts, pen(*c, width), 3.0 * px, 2.0 * px));
                    } else {
                        p.add(Shape::line(pts, pen(*c, width)));
                    }
                }
                Op::Fill(c, outline, pts, tri) => {
                    let pts: Vec<Pos2> = pts.iter().map(|&q| at.put(q)).collect();
                    let mut m = Mesh::default();
                    for &q in &pts {
                        m.colored_vertex(q, *c);
                    }
                    for t in tri {
                        m.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
                    }
                    p.add(Shape::mesh(m));
                    p.add(Shape::closed_line(pts, if *outline { pen(INK, 1.0) } else { Stroke::new(0.6, *c) }));
                }
                Op::Shade(top, bottom, pts, tri) => {
                    let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
                    let mut m = Mesh::default();
                    for q in pts {
                        m.colored_vertex(at.put(*q), top.lerp_to_gamma(*bottom, (q.y - y0) / (y1 - y0).max(0.01)));
                    }
                    for t in tri {
                        m.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
                    }
                    p.add(Shape::mesh(m));
                    // A thin line in the same colour softens the edge. On see-through shapes it would show.
                    if top.is_opaque() {
                        p.add(Shape::closed_line(pts.iter().map(|&q| at.put(q)).collect(), Stroke::new(0.6, top.lerp_to_gamma(*bottom, 0.5))));
                    }
                }
                Op::Circle(c, q, r, full) => {
                    let (q, r) = (at.put(*q), r * at.k);
                    if *full {
                        p.circle_filled(q, r, *c);
                    } else {
                        p.circle_stroke(q, r, pen(*c, 1.0));
                    }
                }
                Op::Square(c, q) => {
                    p.rect_stroke(Rect::from_center_size(at.put(*q), vec2(5.0, 5.0) * px), 0.0, pen(*c, 1.0), StrokeKind::Middle);
                }
                Op::Cross(c, q) => {
                    let (q, d) = (at.put(*q), 2.5 * px);
                    p.line_segment([q + vec2(-d, -d), q + vec2(d, d)], pen(*c, 1.0));
                    p.line_segment([q + vec2(-d, d), q + vec2(d, -d)], pen(*c, 1.0));
                }
                Op::Arrow(c, a, b) => {
                    let (a, b) = (at.put(*a), at.put(*b));
                    let d = (b - a).normalized() * 5.0 * px;
                    let n = vec2(-d.y, d.x) * 0.5;
                    p.line_segment([a, b - d * 0.6], pen(*c, 1.0));
                    p.add(Shape::convex_polygon(vec![b, b - d + n, b - d - n], *c, Stroke::NONE));
                }
                Op::Text(c, q, size, t) => {
                    p.text(at.put(*q), Align2::CENTER_CENTER, t, FontId::proportional(size * at.k), *c);
                }
                Op::Use(name, q, scale, turn) => {
                    if let Some(s) = self.0.get(&format!("@{name}")) {
                        let inner = Place { at: at.put(*q), k: at.k * scale.abs(), mirror: at.mirror * scale.signum(), turn: at.turn + turn * at.mirror };
                        self.draw(p, s, inner, px);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_hollow_shape_is_filled_inside_only_in_either_direction() {
        use eframe::egui::pos2;
        let mut l = vec![pos2(0., 0.), pos2(30., 0.), pos2(30., 10.), pos2(10., 10.), pos2(10., 40.), pos2(0., 40.)];
        for _ in 0..2 {
            let area = |t: &[usize; 3]| ((l[t[1]] - l[t[0]]).rot90().dot(l[t[2]] - l[t[0]])).abs() / 2.;
            let t = super::triangles(&l).unwrap();
            assert!((t.iter().map(area).sum::<f32>() - 600.).abs() < 1e-3);
            // The middle of every triangle lies in one of the two arms.
            assert!(t.iter().map(|t| (l[t[0]].to_vec2() + l[t[1]].to_vec2() + l[t[2]].to_vec2()) / 3.).all(|m| m.x < 10. || m.y < 10.));
            l.reverse();
        }
    }

    #[test]
    fn every_drawing_can_be_read() {
        super::check().unwrap();
    }
}
