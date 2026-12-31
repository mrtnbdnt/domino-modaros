//! Builds small made-up `.MDL` models.
#![allow(dead_code)]

pub use modaros::blank::V::*;
pub use modaros::blank::Writer as Mdl;

pub trait Shapes {
    /// The record every complete model ends with.
    fn end(&mut self);
    fn pt(&mut self, g: i32, x: f32, y: f32) -> i32;
    fn line(&mut self, g: i32, p: &[i32]) -> i32;
}

impl Shapes for Mdl {
    fn end(&mut self) {
        self.rec("NId", &[("id", L(&[1]))]);
    }
    fn pt(&mut self, g: i32, x: f32, y: f32) -> i32 {
        self.rec("Lieu", &[("Geom", I(g)), ("m", S("base")), ("x", F(x)), ("y", F(y))])
    }
    fn line(&mut self, g: i32, p: &[i32]) -> i32 {
        let car = vec![1; p.len()];
        let sc = self.rec("Sc", &[("Lieu", L(p)), ("car", L(&car))]);
        self.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("m", S("base"))])
    }
}

/// One 100 x 50 piece "SQ" with an internal line and a notch.
pub fn square() -> Mdl {
    let mut m = Mdl::new();
    let md = m.rec("Mod", &[("cur", I(1))]);
    let g = m.rec("Geom", &[("Mod", I(md))]);
    let pc = m.rec("Piec", &[("Geom", I(g)), ("m", S("base"))]);
    let c = m.rec("Cont", &[("Piec", I(pc)), ("ferme", I(1))]);
    let p = [(0., 0.), (100., 0.), (100., 50.), (0., 50.)].map(|(x, y)| m.pt(g, x, y));
    let mut first = 0;
    for i in 0..4 {
        let l = m.line(g, &[p[i], p[(i + 1) % 4]]);
        if i == 0 { first = l; }
        m.rec("Mrg", &[("Cont", I(c)), ("d", I(0)), ("f", I(l)), ("ld", I(p[i])), ("lf", I(p[(i + 1) % 4]))]);
    }
    let (a, b) = (m.pt(g, 20., 10.), m.pt(g, 20., 40.));
    m.line(g, &[a, b]);
    // A point halfway along the bottom side, and one 10 mm from the first corner.
    let half = m.rec("Reg", &[("x", G(&[0.5]))]);
    let mid = m.rec("Lieu", &[("Crb", I(first)), ("Geom", I(g)), ("Reg", I(half)), ("m", S("base"))]);
    let v = m.rec("Vect", &[("Crb", I(first)), ("Geom", I(g)), ("Lieu", I(mid)), ("a", F(std::f32::consts::FRAC_PI_2))]);
    m.rec("Cran", &[("Crb", I(first)), ("Vect", I(v)), ("m", S("base")), ("p", F(10.))]);
    m.rec("Zzz", &[("cur", I(1))]);
    m.rec("Chp", &[("ch", S("SQ")), ("nom", S("#nom")), ("ref", I(pc))]);
    m
}

/// A 100 x 50 piece in sizes S, M (base), L and XL. The right side moves 10 mm per size in x; the top
/// is a curve through a point without a rule. Returns the corners and the curve point.
pub fn graded() -> (Mdl, [i32; 4], i32) {
    let mut m = Mdl::new();
    let t = m.rec("TEvol", &[("nt", S("Grading"))]);
    for (name, n) in [("S", -1), ("M", 0), ("L", 1), ("XL", 2)] {
        m.rec("Ech", &[("TEvol", I(t)), ("d", N1(1)), ("n", N1(n)), ("nm", S(name))]);
    }
    let sy = m.rec("SyEv", &[("TEvol", L(&[t]))]);
    let md = m.rec("Mod", &[("SyEv", I(sy)), ("cur", N1(1))]);
    let g = m.rec("Geom", &[("Mod", I(md)), ("SyEv", I(sy))]);
    let ends = [-1, 2].map(|n| {
        let s = m.rec("TlS", &[("TEvol", I(t)), ("d", N1(1)), ("n", N1(n))]);
        m.rec("Tail", &[("TlS", L(&[s]))])
    });
    let pt = |m: &mut Mdl, x: f32, y: f32, by: Option<f32>| {
        let rule = by.map(|b| {
            let r = m.rec("Reg", &[("y", G(&[0., 0.])), ("x", G(&[-b, 2. * b])), ("Tail", L(&ends))]);
            m.rec("Loi", &[("Reg", I(r)), ("m", S("rule"))])
        });
        let rules: Vec<i32> = rule.into_iter().collect();
        m.rec("Lieu", &[("Loi", L(&rules)), ("Geom", I(g)), ("m", S("base")), ("x", F(x)), ("y", F(y))])
    };
    let p = [(0., 0., 0.), (100., 0., 10.), (100., 50., 10.), (0., 50., 0.)].map(|(x, y, b)| pt(&mut m, x, y, Some(b)));
    let mid = pt(&mut m, 50., 60., None);
    let pc = m.rec("Piec", &[("Geom", I(g)), ("m", S("base"))]);
    let c = m.rec("Cont", &[("Piec", I(pc)), ("ferme", N1(1))]);
    for i in 0..4 {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        let sc = if i == 2 { m.rec("Sc", &[("Lieu", L(&[a, mid, b])), ("car", N(&[1, 0, 1]))]) } else { m.rec("Sc", &[("Lieu", L(&[a, b])), ("car", N(&[1, 1]))]) };
        let l = m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("m", S("base"))]);
        m.rec("Mrg", &[("Cont", I(c)), ("d", I(0)), ("f", I(l)), ("ld", I(a)), ("lf", I(b))]);
    }
    m.rec("Chp", &[("ch", S("SQ")), ("nom", S("#nom")), ("ref", I(pc))]);
    let all: Vec<i32> = p.into_iter().chain([mid]).collect();
    m.rec("NId", &[("id", N(&[1, 2, 3, 4, 5])), ("ref", L(&all))]);
    (m, p, mid)
}

/// A line whose first point has one rule for the size and one for the length of leg.
pub fn graded_two() -> (Mdl, i32, i32) {
    let mut m = Mdl::new();
    let t = ["Size", "Leg"].map(|n| m.rec("TEvol", &[("nt", S(n))]));
    for t in t {
        for (name, n) in [("a", 0), ("b", 1)] {
            m.rec("Ech", &[("TEvol", I(t)), ("d", N1(1)), ("n", N1(n)), ("nm", S(name))]);
        }
    }
    let sy = m.rec("SyEv", &[("TEvol", L(&t))]);
    let md = m.rec("Mod", &[("SyEv", I(sy)), ("cur", N1(1))]);
    let g = m.rec("Geom", &[("Mod", I(md)), ("SyEv", I(sy))]);
    let s = t.map(|t| [0, 1].map(|n| m.rec("TlS", &[("TEvol", I(t)), ("d", N1(1)), ("n", N1(n))])));
    let rule = |m: &mut Mdl, marks: [[i32; 2]; 2], x: f32, y: f32| {
        let tails = marks.map(|k| m.rec("Tail", &[("TlS", L(&k))]));
        let r = m.rec("Reg", &[("y", G(&[0., y])), ("x", G(&[0., x])), ("Tail", L(&tails))]);
        m.rec("Loi", &[("Reg", I(r)), ("m", S("rule"))])
    };
    let a = rule(&mut m, [[s[0][0], s[1][0]], [s[0][1], s[1][0]]], 4., 0.);
    let b = rule(&mut m, [[s[0][0], s[1][0]], [s[0][0], s[1][1]]], 0., 9.);
    let p = [(0., vec![a, b]), (50., vec![])].map(|(x, l)| m.rec("Lieu", &[("Loi", L(&l)), ("Geom", I(g)), ("m", S("base")), ("x", F(x)), ("y", F(0.))]));
    let sc = m.rec("Sc", &[("Lieu", L(&p)), ("car", N(&[1, 1]))]);
    m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("m", S("base"))]);
    m.rec("NId", &[("id", N(&[1, 2])), ("ref", L(&p))]);
    (m, p[0], p[1])
}

/// A 100 x 50 piece with the lists a real model has. The bottom is a curve through (50, -10); points on it
/// at a quarter (section 0.5) and three quarters (1.5), the last with a notch.
pub fn listed() -> Mdl {
    let mut m = Mdl::new();
    let md = m.rec("Mod", &[("cur", N1(1))]);
    let g = m.rec("Geom", &[("Mod", I(md))]);
    let pc = m.rec("Piec", &[("Geom", I(g)), ("m", S("base"))]);
    let c = m.rec("Cont", &[("Piec", I(pc)), ("ferme", N1(1))]);
    let p = [(0., 0.), (50., -10.), (100., 0.), (100., 50.), (0., 50.)].map(|(x, y)| m.pt(g, x, y));
    let mut lines = Vec::new();
    for l in [&[p[0], p[1], p[2]][..], &[p[2], p[3]], &[p[3], p[4]], &[p[4], p[0]]] {
        let car = if l.len() == 3 { vec![1, 0, 1] } else { vec![1, 1] };
        let own: Vec<i32> = (0..l.len() as i32).collect();
        let sc = m.rec("Sc", &[("ev", N(&own)), ("Lieu", L(l)), ("car", N(&car))]);
        let k = m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("m", S("base"))]);
        m.rec("Mrg", &[("Cont", I(c)), ("d", I(0)), ("f", I(k)), ("ld", I(l[0])), ("lf", I(*l.last().unwrap()))]);
        lines.push(k);
    }
    let on = [0.5, 1.5].map(|u| {
        let r = m.rec("Reg", &[("x", G(&[u]))]);
        m.rec("Lieu", &[("Crb", I(lines[0])), ("Geom", I(g)), ("Reg", I(r)), ("m", S("base"))])
    });
    let v = m.rec("Vect", &[("Crb", I(lines[0])), ("Geom", I(g)), ("Lieu", I(on[1])), ("a", F(std::f32::consts::FRAC_PI_2))]);
    let n = m.rec("Cran", &[("Crb", I(lines[0])), ("Vect", I(v)), ("m", S("base")), ("p", F(8.))]);
    m.rec("IntPiec", &[("Cri", L(&[n])), ("Ci", L(&[])), ("Pi", L(&[on[0]])), ("sens", N(&[1])), ("Piec", I(pc))]);
    m.rec("Chp", &[("ch", S("SQ")), ("nom", S("#nom")), ("ref", I(pc))]);
    let all: Vec<i32> = p.into_iter().chain(lines).chain(on).chain([v, n]).collect();
    m.rec("NId", &[("id", N(&(1..=all.len() as i32).collect::<Vec<_>>())), ("ref", L(&all))]);
    m
}
