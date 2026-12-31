//! New models, written by Modaros itself. They hold the sizes, and one hidden sheet with a sample of every kind of
//! record, because all tools make new records like the ones that are there.

use crate::import;
use crate::model::*;
use crate::store::Store;

/// Writes records in the `.MDL` format, which is described in `mdl.rs`.
#[derive(Default)]
pub struct Writer {
    pub b: Vec<u8>,
    syms: Vec<String>,
    layouts: Vec<String>,
    pub objs: i32,
}

/// A value of a record.
pub enum V<'a> {
    S(&'a str),
    /// A link to a record.
    I(i32),
    /// A plain whole number.
    N1(i32),
    F(f32),
    /// Links to records.
    L(&'a [i32]),
    G(&'a [f32]),
    /// Plain whole numbers, not links.
    N(&'a [i32]),
}
use V::*;

impl Writer {
    pub fn new() -> Self {
        let mut m = Writer::default();
        m.sym("INCALEFID");
        m
    }

    pub fn sym(&mut self, s: &str) -> u16 {
        if let Some(k) = self.syms.iter().position(|x| x == s) {
            return k as u16 + 1;
        }
        let b: Vec<u8> = s.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect();
        self.b.extend((-(b.len() as i16)).to_le_bytes());
        self.b.extend(b);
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
                    self.b.extend(match x.1 { S(_) => [2, 2], I(_) => [3, 4], N1(_) => [4, 4], F(_) => [1, 4], L(_) => [0xFD, 4], G(_) => [0xFF, 4], N(_) => [0xFC, 4] });
                }
                self.layouts.push(key);
                self.layouts.len()
            }
        };
        self.b.extend((tag as u16).to_le_bytes());
        for x in f {
            match x.1 {
                S(s) => { let k = self.sym(s); self.b.extend(k.to_le_bytes()) }
                I(i) | N1(i) => self.b.extend(i.to_le_bytes()),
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
}

/// Layer name of the hidden sheet. No other sheet has it.
pub const SAMPLES: &str = "MODAROS SAMPLES";

/// Sizes to choose from.
pub const RANGES: [(&str, &str, &str); 6] = [
    ("S - XL", "S, M, L, XL", "M"),
    ("XS - XXL", "XS, S, M, L, XL, XXL", "M"),
    ("34 - 48", "34, 36, 38, 40, 42, 44, 46, 48", "38"),
    ("38 - 46", "38, 39, 40, 41, 42, 43, 44, 45, 46", "40"),
    ("28 - 38", "28, 29, 30, 31, 32, 33, 34, 36, 38", "32"),
    ("2 - 14", "2, 4, 6, 8, 10, 12, 14", "8"),
];

/// Reads sizes typed with commas between them, or spaces when there are no commas.
pub fn read_sizes(text: &str) -> Result<Vec<String>, String> {
    let split = if text.contains(',') { ',' } else { ' ' };
    let l: Vec<String> = text.split(split).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if l.len() < 2 || l.len() > 40 {
        return Err("Type between 2 and 40 sizes, with commas between them".into());
    }
    if l.iter().any(|s| s.chars().count() > 12 || s.chars().any(|c| c.is_control() || c as u32 > 255)) {
        return Err("A size can have at most 12 letters".into());
    }
    if let Some(s) = l.iter().enumerate().find(|(n, s)| l[..*n].iter().any(|o| o.eq_ignore_ascii_case(s))) {
        return Err(format!("Size {} is there twice", s.1));
    }
    Ok(l)
}

/// The bytes of a model without anything drawn in it.
fn bytes(sizes: &[String], base: usize) -> Vec<u8> {
    let mut m = Writer::new();
    let t = m.rec("TEvol", &[("nt", S("Grading"))]);
    for (n, name) in sizes.iter().enumerate() {
        m.rec("Ech", &[("TEvol", I(t)), ("d", N1(1)), ("n", N1(n as i32 - base as i32)), ("nm", S(name))]);
    }
    let sy = m.rec("SyEv", &[("TEvol", L(&[t]))]);
    let md = m.rec("Mod", &[("SyEv", I(sy)), ("cur", N1(1))]);
    let g = m.rec("Geom", &[("Mod", I(md)), ("SyEv", I(sy)), ("m", S(SAMPLES))]);
    // Marks for a step down, the base and a step up, with a rule that moves nothing.
    let marks: Vec<i32> = [-1, 0, 1]
        .iter()
        .map(|&n| {
            let s = m.rec("TlS", &[("TEvol", I(t)), ("d", N1(1)), ("n", N1(n))]);
            m.rec("Tail", &[("TlS", L(&[s]))])
        })
        .collect();
    let rule = |m: &mut Writer| {
        let r = m.rec("Reg", &[("y", G(&[0., 0., 0.])), ("x", G(&[0., 0., 0.])), ("Tail", L(&marks))]);
        m.rec("Loi", &[("Reg", I(r)), ("m", S("base"))])
    };
    let mut p = Vec::new();
    for (x, y) in [(0., 0.), (100., 0.), (100., 100.), (0., 100.), (100., -20.), (100., 120.)] {
        let r = rule(&mut m);
        p.push(m.rec("Lieu", &[("Loi", L(&[r])), ("Geom", I(g)), ("m", S("base")), ("x", F(x)), ("y", F(y))]));
    }
    let wide = m.rec("VCout", &[("d", F(10.)), ("f", F(10.))]);
    let mut line = |a: usize, b: usize| {
        let sc = m.rec("Sc", &[("Lieu", L(&[p[a], p[b]])), ("car", N(&[1, 1])), ("ev", N(&[]))]);
        m.rec("Crb", &[("Geom", I(g)), ("Sc", I(sc)), ("VCout", I(wide)), ("ferme", N1(0)), ("m", S("base"))])
    };
    let l = [line(0, 1), line(4, 5), line(2, 3), line(3, 0)];
    // Where two lines cross, and a place along a line with a notch on it.
    m.rec("Lieu", &[("Crb", I(l[0])), ("ci", I(l[1])), ("Lieu", I(p[1])), ("Geom", I(g)), ("m", S("base"))]);
    let r = m.rec("Reg", &[("x", G(&[0.5]))]);
    let half = m.rec("Lieu", &[("Crb", I(l[0])), ("Reg", I(r)), ("Geom", I(g)), ("m", S("base"))]);
    let v = m.rec("Vect", &[("Crb", I(l[0])), ("Geom", I(g)), ("Lieu", I(half)), ("c", I(0)), ("a", F(std::f32::consts::FRAC_PI_2))]);
    let notch = m.rec("Cran", &[("Crb", I(l[0])), ("Vect", I(v)), ("m", S("base")), ("p", F(5.))]);
    let pc = m.rec("Piec", &[("Geom", I(g)), ("VCout", I(0)), ("a", F(0.)), ("sy", N1(0)), ("m", S("base"))]);
    let c = m.rec("Cont", &[("Piec", I(pc)), ("VCout", I(0)), ("ferme", N1(1)), ("m", S("base"))]);
    const USUAL: &str = "COIN_DEFAUT";
    for i in 0..4 {
        m.rec("Mrg", &[("Cont", I(c)), ("VCout", I(0)), ("Vther", I(0)), ("d", I(0)), ("f", I(l[i])), ("ld", I(p[i])), ("lf", I(p[(i + 1) % 4])), ("od", S(USUAL)), ("of", S(USUAL))]);
    }
    m.rec("IntPiec", &[("Ci", L(&[])), ("Cri", L(&[notch])), ("Pi", L(&[])), ("Pli", L(&[])), ("sens", N(&[0])), ("Piec", I(pc))]);
    // Its grain line, and its place in the variant with no copies.
    let v = m.rec("Vect", &[("Geom", I(g)), ("Lieu", I(p[0])), ("Vect", I(0)), ("c", I(p[1])), ("a", F(0.))]);
    m.rec("Rep", &[("Piec", I(pc)), ("Vect", I(v)), ("m", S("base")), ("n", S("DF"))]);
    let var = m.rec("Var", &[("Mod", I(md)), ("SyEv", I(sy))]);
    let part = m.rec("Cmp", &[("Piec", I(pc))]);
    let article = m.rec("ArtP", &[("Cmp", I(part)), ("Var", I(var))]);
    for f in ["#nb_p_s", "#nb_p_d", "#nb_p_dy"] {
        m.rec("Chp", &[("ent", N1(0)), ("nom", S(f)), ("ref", I(article))]);
    }
    m.rec("Chp", &[("ch", S(" ")), ("nom", S("#ttiss")), ("ref", I(article))]);
    m.rec("Chp", &[("ch", S("SAMPLE")), ("nom", S("#nom")), ("ref", I(pc))]);
    m.rec("NId", &[("id", N(&[])), ("ref", L(&[]))]);
    m.b
}

/// A new model with these sizes and no sheets.
pub fn model(name: &str, sizes: &[String], base: usize) -> Result<Pattern, String> {
    if base >= sizes.len() {
        return Err("Choose the base size".into());
    }
    let mut p = import::read(bytes(sizes, base), name)?;
    p.name = name.into();
    Ok(p)
}

/// What the program starts with.
pub fn usual() -> Pattern {
    let (_, sizes, base) = RANGES[0];
    let l = read_sizes(sizes).unwrap_or_default();
    let base = l.iter().position(|s| s == base).unwrap_or(0);
    model("New model", &l, base).unwrap_or_else(|_| Pattern::new("New model"))
}

/// The sizes of a model that began in Modaros, and which is the base.
pub fn sizes_of(p: &Pattern) -> Result<(Vec<String>, usize), String> {
    if !p.is_own_model() {
        return Err(NOT_OWN.into());
    }
    Ok(crate::cloth::sizes(p))
}

const NOT_OWN: &str = "Only the sizes of a pattern that was started in Modaros can be changed for now";

/// The same for a file that is only read.
pub(crate) fn is_own_file(m: &crate::mdl::Model) -> bool {
    m.of_kind("Geom").next().is_some_and(|(_, g)| m.sym(g.int("m")) == SAMPLES)
}

/// Whether these are the records of a model that began in Modaros.
pub(crate) fn is_own(s: &Store) -> bool {
    s.of_kind("Geom").first().is_some_and(|&g| s.text(g, "m") == SAMPLES)
}

impl Pattern {
    /// Whether this pattern began in Modaros and not in an opened model.
    pub fn is_own_model(&self) -> bool {
        self.source.as_ref().filter(|_| self.is_model()).and_then(|s| Store::parse(&s.bytes).ok()).is_some_and(|s| is_own(&s))
    }

    /// Adds an empty sheet to draw on. In a model that began in Modaros it has the sizes of the model.
    pub fn new_sheet(&mut self) -> Result<(), String> {
        let name = (1..).map(|n| format!("Sheet {n}")).find(|n| self.sheets.iter().all(|s| s.name != *n)).unwrap_or_default();
        if !self.is_own_model() {
            self.add_sheet(&name);
            return Ok(());
        }
        self.edit_model(|s| {
            let like = *s.of_kind("Geom").first().ok_or("This model has no sheet that a new one can be made like")?;
            let g = s.add_like(like, s.last() as i64)?;
            s.set_int(g, "m", 0)?;
            name_it(s, g, &name)
        })
    }

    /// Changes the sizes of a model that began in Modaros.
    pub fn set_sizes(&mut self, sizes: &[String], base: usize) -> Result<(), String> {
        if !self.is_own_model() {
            return Err(NOT_OWN.into());
        }
        if base >= sizes.len() {
            return Err("Choose the base size".into());
        }
        self.edit_model(|s| {
            let old = s.of_kind("Ech");
            let was = old.iter().position(|&k| s.int(k, "n") == 0).ok_or("This model has no base size")?;
            // Grading counts from the base, so that must stay the same size; it may get another name.
            let word = s.text(old[was], "nm");
            let stays = sizes.iter().position(|z| z.eq_ignore_ascii_case(word)).map_or(was == base, |n| n == base);
            let samples = s.of_kind("Geom")[0];
            let graded = s.of_kind("Lieu").into_iter().any(|k| s.int(k, "Geom") != samples && !s.ints(k, "Loi").is_empty());
            if graded && !stays {
                return Err("The base size cannot change once points are graded".into());
            }
            for k in old.iter().skip(sizes.len()).rev() {
                s.remove(*k)?;
            }
            for (n, name) in sizes.iter().enumerate() {
                let k = match old.get(n) {
                    Some(&k) => k,
                    None => s.add_like(old[0], old[0] + n as i64)?,
                };
                s.set_int(k, "n", n as i64 - base as i64)?;
                if s.text(k, "nm") != name {
                    // Names stand in front of the closing list, behind the sizes; that is fine for our own reader.
                    let word = s.add_text(name)?;
                    s.set_int(k, "nm", word)?;
                }
            }
            Ok(())
        })
    }
}

/// Gives a record a name.
pub(crate) fn name_it(s: &mut Store, k: i64, name: &str) -> Result<(), String> {
    let title = s.of_kind("Chp").into_iter().find(|&c| s.text(c, "nom") == "#nom" && s.has(c, "ch")).ok_or("This model cannot take a new name")?;
    let word = s.add_text(name)?;
    let c = s.add_like(title, s.last() as i64)?;
    s.set_int(c, "ref", k)?;
    s.set_int(c, "ch", word)
}
