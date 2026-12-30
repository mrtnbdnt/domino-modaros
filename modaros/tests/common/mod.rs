//! Builds small made-up `.MDL` models.
#![allow(dead_code)]

/// Writes records in the `.MDL` format.
#[derive(Default)]
pub struct Mdl {
    pub b: Vec<u8>,
    syms: Vec<String>,
    layouts: Vec<String>,
    pub objs: i32,
}

pub enum V<'a> {
    S(&'a str),
    I(i32),
    F(f32),
    L(&'a [i32]),
    G(&'a [f32]),
    /// Plain whole numbers, not links.
    N(&'a [i32]),
}
pub use V::*;

impl Mdl {
    pub fn new() -> Self {
        let mut m = Mdl::default();
        m.sym("INCALEFID");
        m
    }
    /// The record every complete model ends with.
    pub fn end(&mut self) {
        self.rec("NId", &[("id", L(&[1]))]);
    }
    pub fn sym(&mut self, s: &str) -> u16 {
        if let Some(k) = self.syms.iter().position(|x| x == s) {
            return k as u16 + 1;
        }
        self.b.extend((-(s.len() as i16)).to_le_bytes());
        self.b.extend(s.as_bytes());
        self.syms.push(s.into());
        self.syms.len() as u16
    }
    pub fn rec(&mut self, kind: &str, f: &[(&str, V)]) -> i32 {
        let key = format!("{kind}:{}", f.iter().map(|x| x.0).collect::<Vec<_>>().join(","));
        let names: Vec<u16> = f.iter().map(|x| self.sym(x.0)).collect();
        for x in f {
            if let S(s) = x.1 {
                self.sym(s);
            }
        }
        let tag = match self.layouts.iter().position(|x| *x == key) {
            Some(k) => k + 1,
            None => {
                let n = self.sym(kind);
                self.b.extend([0, 0]);
                self.b.extend((2 + 4 * f.len() as u16).to_le_bytes());
                self.b.extend(n.to_le_bytes());
                for (x, n) in f.iter().zip(&names) {
                    self.b.extend(n.to_le_bytes());
                    self.b.extend(match x.1 { S(_) => [2, 2], I(_) => [3, 4], F(_) => [1, 4], L(_) => [0xFD, 4], G(_) => [0xFF, 4], N(_) => [0xFC, 4] });
                }
                self.layouts.push(key);
                self.layouts.len()
            }
        };
        self.b.extend((tag as u16).to_le_bytes());
        for x in f {
            match x.1 {
                S(s) => { let k = self.sym(s); self.b.extend(k.to_le_bytes()) }
                I(i) => self.b.extend(i.to_le_bytes()),
                F(v) => self.b.extend(v.to_le_bytes()),
                L(l) | N(l) => self.b.extend((l.len() as u32 * 4).to_le_bytes()),
                G(l) => self.b.extend((l.len() as u32 * 4).to_le_bytes()),
            }
        }
        for x in f {
            match x.1 {
                L(l) | N(l) => l.iter().for_each(|v| self.b.extend(v.to_le_bytes())),
                G(l) => l.iter().for_each(|v| self.b.extend(v.to_le_bytes())),
                _ => {}
            }
        }
        self.objs += 1;
        self.objs
    }
    pub fn pt(&mut self, g: i32, x: f32, y: f32) -> i32 {
        self.rec("Lieu", &[("Geom", I(g)), ("m", S("base")), ("x", F(x)), ("y", F(y))])
    }
    pub fn line(&mut self, g: i32, p: &[i32]) -> i32 {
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
