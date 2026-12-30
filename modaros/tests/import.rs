use modaros::import::*;
use modaros::model::*;

/// Writes records in the `.MDL` format.
#[derive(Default)]
struct Mdl {
    b: Vec<u8>,
    syms: Vec<String>,
    layouts: Vec<String>,
    objs: i32,
}

enum V<'a> {
    S(&'a str),
    I(i32),
    F(f32),
    L(&'a [i32]),
    G(&'a [f32]),
}
use V::*;

impl Mdl {
    fn new() -> Self {
        let mut m = Mdl::default();
        m.sym("INCALEFID");
        m
    }
    /// The record every complete model ends with.
    fn end(&mut self) {
        self.rec("NId", &[("id", L(&[1]))]);
    }
    fn sym(&mut self, s: &str) -> u16 {
        if let Some(k) = self.syms.iter().position(|x| x == s) {
            return k as u16 + 1;
        }
        self.b.extend((-(s.len() as i16)).to_le_bytes());
        self.b.extend(s.as_bytes());
        self.syms.push(s.into());
        self.syms.len() as u16
    }
    fn rec(&mut self, kind: &str, f: &[(&str, V)]) -> i32 {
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
                    self.b.extend(match x.1 { S(_) => [2, 2], I(_) => [3, 4], F(_) => [1, 4], L(_) => [0xFD, 4], G(_) => [0xFF, 4] });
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
                L(l) => self.b.extend((l.len() as u32 * 4).to_le_bytes()),
                G(l) => self.b.extend((l.len() as u32 * 4).to_le_bytes()),
            }
        }
        for x in f {
            match x.1 {
                L(l) => l.iter().for_each(|v| self.b.extend(v.to_le_bytes())),
                G(l) => l.iter().for_each(|v| self.b.extend(v.to_le_bytes())),
                _ => {}
            }
        }
        self.objs += 1;
        self.objs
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
fn square() -> Mdl {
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

#[test]
fn mdl_piece_becomes_a_sheet_with_its_lines_and_notch() {
    let p = read(square().b, "t").unwrap();
    assert_eq!(p.sheets.len(), 1);
    let s = &p.sheets[0];
    assert_eq!(s.name, "SQ");
    let b = s.bounds();
    assert!((b.width() - 100. - 2. * MARGIN).abs() < 1e-6 && (b.height() - 50. - 2. * MARGIN).abs() < 1e-6);
    assert_eq!(s.objects.iter().filter(|o| matches!(o.shape, Shape::Line { .. })).count(), 5);
    let n = s.objects.iter().find_map(|o| if let Shape::Notch { at, angle, depth } = o.shape { Some((at, angle, depth)) } else { None }).unwrap();
    assert!((n.0.x - 50.).abs() < 1e-6 && n.0.y.abs() < 1e-6 && (n.1 - std::f64::consts::FRAC_PI_2).abs() < 1e-6 && n.2 == 10.);
}

#[test]
fn mdl_source_is_kept_and_unknown_records_are_listed() {
    let b = square().b;
    let p = read(b.clone(), "t").unwrap();
    let s = p.source.unwrap();
    assert_eq!(*s.bytes, b);
    assert!(s.not_understood.iter().any(|n| n.contains("Zzz")), "{:?}", s.not_understood);
}

#[test]
fn a_cut_short_model_is_refused_or_reported() {
    let mut m = square();
    m.end();
    let b = m.b;
    let warned = |p: &Pattern| p.source.as_ref().unwrap().not_understood[0].contains("cut short");
    assert!(!warned(&read(b.clone(), "t").unwrap()));
    let mut opened = 0;
    for n in 0..b.len() {
        if let Ok(p) = read(b[..n].to_vec(), "t") {
            assert!(warned(&p), "cut at {n} of {}", b.len());
            opened += 1;
        }
    }
    assert!(opened > 0, "some cuts fall between two records");
}

#[test]
fn damaged_bytes_do_not_crash_it() {
    let b = square().b;
    for n in 0..b.len() {
        let mut c = b.clone();
        c[n] ^= 0x55;
        let _ = read(c, "t");
    }
}

#[test]
fn moves_that_depend_on_each_other_are_reported() {
    let mut m = square();
    let next = m.objs + 1;
    m.rec("Transpo", &[("from", I(next + 1)), ("to", I(next + 1)), ("f", I(0))]);
    m.rec("Transpo", &[("from", I(next)), ("to", I(next)), ("f", I(0))]);
    m.rec("Lieu", &[("Geom", I(2)), ("Transpo", I(next)), ("Lieu", I(1)), ("m", S("Base"))]);
    m.end();
    let p = read(m.b, "t").unwrap();
    assert!(p.source.unwrap().not_understood.iter().any(|n| n.contains("points could not")));
}

#[test]
fn a_very_long_chain_of_linked_points_does_not_crash_it() {
    let mut m = square();
    let end = m.pt(2, 7., 3.);
    let v = m.rec("Vect", &[("Geom", I(2)), ("Lieu", I(end)), ("a", F(0.))]);
    let t = m.rec("Transpo", &[("from", I(v)), ("to", I(v)), ("f", I(0))]);
    let first = t + 1;
    for k in 0..20_000 {
        let next = if k == 19_999 { end } else { first + k + 1 };
        m.rec("Lieu", &[("Geom", I(2)), ("Transpo", I(t)), ("Lieu", I(next)), ("m", S("Base"))]);
    }
    m.end();
    let p = read(m.b, "t").unwrap();
    assert!(p.source.unwrap().not_understood.iter().any(|n| n.contains("points could not")));
}

fn dxf(entities: &str) -> Vec<u8> {
    let square = "0\nPOLYLINE\n8\n1\n66\n1\n70\n1\n0\nVERTEX\n8\n1\n10\n0\n20\n0\n0\nVERTEX\n8\n1\n10\n200\n20\n0\n42\n1.0\n0\nVERTEX\n8\n1\n10\n200\n20\n100\n0\nVERTEX\n8\n1\n10\n0\n20\n100\n0\nSEQEND\n";
    format!("0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nFRONT\n{square}{entities}0\nENDBLK\n0\nENDSEC\n0\nEOF\n").into_bytes()
}

#[test]
fn dxf_curved_edges_keep_their_shape() {
    let p = read(dxf(""), "t").unwrap();
    // A bulge of 1 is a half circle of radius 50 on the right-hand side.
    assert!((p.sheets[0].bounds().width() - 2.0 * MARGIN - 250.0).abs() < 0.1);
}

#[test]
fn dxf_says_what_it_leaves_out() {
    let p = read(dxf("0\nLINE\n8\n8\n10\n10\n20\n10\n11\n50\n21\n10\n0\nPOINT\n8\n13\n10\n10\n20\n10\n0\nARC\n8\n8\n10\n10\n20\n10\n40\n5\n"), "t").unwrap();
    let n = p.source.unwrap().not_understood.join("\n");
    for w in ["1 line on layer 8", "1 POINT on layer 13", "1 ARC on layer 8"] {
        assert!(n.contains(w), "{w} in {n}");
    }
}

#[test]
fn impossible_positions_are_left_out_and_reported() {
    let p = read(dxf("0\nLINE\n8\n7\n10\n1e999\n20\n10\n11\n50\n21\n10\n"), "t").unwrap();
    assert_eq!(p.sheets[0].objects.len(), 1);
    assert!(p.source.as_ref().unwrap().not_understood.iter().any(|n| n.contains("impossible position")));
    let f = std::env::temp_dir().join(format!("modaros-inf-{}.mdro", std::process::id()));
    modaros::file::save(&p, &f).unwrap();
    assert_eq!(modaros::file::load(&f).unwrap(), p);
    std::fs::remove_file(f).unwrap();
}

#[test]
fn linked_points_and_lines_are_worked_out() {
    let mut m = square();
    let g = 2;
    let (a, b, c) = (m.pt(g, 0., 100.), m.pt(g, 100., 100.), m.pt(g, 30., 120.));
    let l = m.line(g, &[a, b]);
    let v = m.rec("VCurv", &[("val", F(25.))]);
    m.rec("Lieu", &[("Crb", I(l)), ("Geom", I(g)), ("Lieu", I(b)), ("VCurv", I(v)), ("inv", I(1)), ("m", S("base"))]);
    let axis = m.rec("Vect", &[("Geom", I(g)), ("Lieu", I(a)), ("c", I(b)), ("a", F(0.))]);
    let mirror = m.rec("Transpo", &[("f", I(axis))]);
    m.rec("Lieu", &[("Geom", I(g)), ("Lieu", I(c)), ("Transpo", I(mirror)), ("m", S("base"))]);
    let w = m.rec("VCout", &[("d", F(5.)), ("f", F(5.))]);
    let ps = m.rec("PsP", &[("Crb", I(l)), ("VCout", I(w))]);
    m.rec("Crb", &[("Geom", I(g)), ("PsP", I(ps)), ("m", S("base"))]);
    let p = read(m.b, "t").unwrap();
    let has = |x: f64, y: f64| p.sheets[0].objects.iter().any(|o| matches!(o.shape, Shape::Point(q) if (q.x - x).abs() < 1e-4 && (q.y - y).abs() < 1e-4));
    assert!(has(75., 100.), "25 mm back from b");
    assert!(has(30., 80.), "mirrored over the line");
    assert!(p.sheets[0].objects.iter().any(|o| matches!(&o.shape, Shape::Line { pts, .. } if pts.iter().all(|q| (q.at.y - 105.).abs() < 1e-4))), "parallel on the left");
}

#[test]
fn a_point_linked_to_itself_is_reported() {
    let mut m = square();
    let me = m.objs + 2;
    let axis = m.rec("Vect", &[("Geom", I(2)), ("Lieu", I(me + 1)), ("a", F(0.))]);
    let t = m.rec("Transpo", &[("f", I(axis))]);
    m.rec("Lieu", &[("Geom", I(2)), ("Lieu", I(t + 1)), ("Transpo", I(t)), ("m", S("base"))]);
    let p = read(m.b, "t").unwrap();
    assert!(p.source.unwrap().not_understood.iter().any(|n| n.contains("points could not")));
}

const DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n8\n1\n90\n4\n70\n1\n10\n0\n20\n0\n10\n20\n20\n0\n10\n20\n20\n10\n10\n0\n20\n10\n0\nENDSEC\n0\nEOF\n";

#[test]
fn kind_is_told_from_the_contents() {
    let d = std::env::temp_dir().join(format!("modaros-imp-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("wrong.mdl");
    std::fs::write(&f, DXF).unwrap();
    assert_eq!(open(&f).unwrap().sheets.len(), 1);
    std::fs::write(&f, "hello, this is a shopping list").unwrap();
    assert!(open(&f).unwrap_err().contains("not a Modaros"));
    std::fs::write(&f, "").unwrap();
    assert!(open(&f).is_err());
    assert!(open(&d.join("missing.mdl")).is_err());
}
