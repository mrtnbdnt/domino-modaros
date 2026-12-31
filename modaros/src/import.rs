//! Opens `.mdro`, `.MDL` and DXF files. The kind is told from the contents, not from the name.

use crate::dxf;
use crate::file;
use crate::geom::{BBox, Pt};
use crate::mdl::Model;
use crate::mdl_geom::{Resolver, Step};
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

pub fn open(path: &Path) -> Result<Pattern, String> {
    let b = std::fs::read(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    read(b, &name).map_err(|e| format!("Could not open {}: {e}", path.display()))
}

pub fn read(b: Vec<u8>, name: &str) -> Result<Pattern, String> {
    let start = b.iter().copied().find(|c| !c.is_ascii_whitespace());
    if b.get(2..11) == Some(b"INCALEFID") {
        // Linked points are followed from one to the next, so a long chain needs a deep stack.
        let name = name.to_string();
        let work = std::thread::Builder::new().stack_size(256 << 20).spawn(move || from_mdl(b, &name, None));
        return work.map_err(|e| e.to_string())?.join().unwrap_or_else(|_| Err("the model is damaged.".into()));
    }
    if start == Some(b'{') {
        return file::parse(&b);
    }
    let head = String::from_utf8_lossy(&b[..b.len().min(400_000)]).to_uppercase();
    if head.contains("SECTION") && (head.contains("ENTITIES") || head.contains("BLOCKS")) {
        return from_dxf(&b, name);
    }
    Err("this is not a Modaros, Modaris (.MDL) or DXF file.".into())
}

/// Colours given to layers in turn.
const COLORS: [[u8; 3]; 8] = [[235, 240, 248], [120, 210, 255], [255, 190, 120], [160, 235, 160], [240, 160, 220], [250, 230, 120], [170, 170, 255], [255, 150, 140]];

fn layer(p: &mut Pattern, name: &str) -> Id {
    if let Some(l) = p.layers.iter().find(|l| l.name.eq_ignore_ascii_case(name)) {
        return l.id;
    }
    let id = p.new_id();
    let color = COLORS[p.layers.len() % COLORS.len()];
    p.layers.push(Layer { id, name: name.into(), color, visible: true });
    id
}

struct Import<'a> {
    m: &'a Model,
    r: Resolver<'a>,
    p: Pattern,
    failed: BTreeMap<String, usize>,
}

impl Import<'_> {
    fn put(&mut self, sheet: Id, layers: &str, shape: Shape, rec: Option<i64>) {
        let l = layers.split(',').next().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Base");
        let layer = layer(&mut self.p, l);
        let id = self.p.new_id();
        if let Some(s) = self.p.sheet_mut(sheet) {
            s.objects.push(Object { id, layer, shape, rec });
        }
    }

    fn link(&mut self, sheet: Id, rec: i64) {
        if let Some(s) = self.p.sheet_mut(sheet) {
            s.from = Some(rec);
        }
    }

    fn miss(&mut self, what: &str) {
        *self.failed.entry(what.into()).or_default() += 1;
    }

    fn layers_of(&self, k: i64) -> String {
        self.m.obj(k).map(|o| self.m.sym(o.int("m")).trim().replace('\n', ",")).unwrap_or_default()
    }

    fn line(&mut self, sheet: Id, k: i64) {
        let l = self.layers_of(k);
        match self.r.shape_of_curve(k) {
            Ok(s) => self.put(sheet, &l, s, Some(k)),
            Err(_) => self.miss("lines"),
        }
    }

    fn notch(&mut self, sheet: Id, k: i64) {
        let Some(o) = self.m.obj(k) else { return };
        match self.r.vector(o.int("Vect")) {
            Ok((at, angle)) => self.put(sheet, &self.layers_of(k), Shape::Notch { at, angle, depth: o.float("p").unwrap_or(5.0) }, Some(k)),
            Err(_) => self.miss("notches"),
        }
    }

    fn grain(&mut self, sheet: Id, k: i64) {
        let Some(o) = self.m.obj(k) else { return };
        let v = o.int("Vect");
        let to = self.m.obj(v).map_or(0, |v| v.int("c"));
        match self.r.vector(v) {
            Ok((a, t)) => {
                let b = if to > 0 { self.r.point(to).ok() } else { None };
                let b = b.unwrap_or(Pt::new(a.x + 100.0 * t.cos(), a.y + 100.0 * t.sin()));
                self.put(sheet, &self.layers_of(k), Shape::Grain { a, b }, Some(k))
            }
            Err(_) => self.miss("grain lines"),
        }
    }

    /// Along its grain line, or turned by the angle that is kept with a piece without one.
    fn lies(&self, piece: i64, geom: i64) -> Lies {
        let Some(p) = self.m.obj(piece) else { return Lies::default() };
        let of = |own: bool| {
            let fits = |o: &crate::mdl::Obj| {
                let here = if own { o.int("Piec") == piece } else { o.int("Piec") == 0 && self.m.obj(o.int("Vect")).is_some_and(|v| v.int("Geom") == geom) };
                here && self.m.sym(o.int("n")).trim() == "DF"
            };
            self.m.of_kind("Rep").find(|(_, o)| fits(o)).map(|(_, o)| o.int("Vect"))
        };
        let line = of(true).or_else(|| of(false)).and_then(|v| {
            let (a, along) = self.r.vector(v).ok()?;
            let to = self.m.obj(v).map_or(0, |v| v.int("c"));
            let b = if to > 0 { self.r.point(to).ok() } else { None };
            Some(b.filter(|b| b.dist(a) > 1e-6).map_or(along, |b| (b.y - a.y).atan2(b.x - a.x)))
        });
        Lies { grain: line.unwrap_or_else(|| -p.float("a").unwrap_or(0.0)), over: p.int("sy") == 1 }
    }

    fn point(&mut self, sheet: Id, k: i64) {
        match self.r.point(k) {
            Ok(p) => self.put(sheet, &self.layers_of(k), Shape::Point(p), Some(k)),
            Err(_) => self.miss("points"),
        }
    }
}

/// The sheets of a model in another size.
pub fn read_size(b: Arc<Vec<u8>>, step: Step) -> Result<Pattern, String> {
    let work = std::thread::Builder::new().stack_size(256 << 20).spawn(move || from_mdl(b.to_vec(), "", Some(step)));
    work.map_err(|e| e.to_string())?.join().unwrap_or_else(|_| Err("the model is damaged.".into()))
}

fn from_mdl(b: Vec<u8>, name: &str, size: Option<Step>) -> Result<Pattern, String> {
    let m = Model::parse(&b)?;
    let mut i = Import { m: &m, r: size.map_or_else(|| Resolver::new(&m), |s| Resolver::at(&m, s)), p: Pattern::new(name), failed: BTreeMap::new() };
    let (mut moved, mut gaps) = (0.0f64, Vec::new());

    let model = m.of_kind("Mod").next().map(|(k, _)| k);
    if let Some(n) = model.and_then(|k| m.name_of(k)) {
        i.p.name = n;
    }
    let mut geoms: Vec<i64> = m.of_kind("Geom").map(|(k, _)| k).collect();
    // The first sheet of a model that began in Modaros is not for the user.
    let own = crate::blank::is_own_file(&m);
    if own {
        geoms.remove(0);
    }
    for (gi, &g) in geoms.iter().enumerate() {
        let pieces: Vec<i64> = m.of_kind("Piec").filter(|(_, o)| o.int("Geom") == g).map(|(k, _)| k).collect();
        let piece_name = |k: i64, n: usize| m.name_of(k).unwrap_or_else(|| format!("piece {}", n + 1));
        // In a model of our own a piece always has a sheet of its own, beside the drawing.
        let one = pieces.len() == 1 && !own;
        let title = if one { piece_name(pieces[0], gi) } else { m.name_of(g).unwrap_or_else(|| format!("sheet {}", gi + 1)) };
        let sheet = i.p.add_sheet(&title);
        i.link(sheet, g);

        let mut used: HashSet<i64> = HashSet::new();
        for (_, s) in m.of_kind("Sc").chain(m.of_kind("Bz")) {
            used.extend(s.ints("Lieu"));
        }
        for (k, o) in m.of_kind("Crb").filter(|(_, o)| o.int("Geom") == g) {
            // Seam and cut contours are worked out from the piece; that comes with seam allowances.
            if o.int("Fini") > 0 || o.int("Dec") > 0 {
                continue;
            }
            i.line(sheet, k);
        }
        for (k, o) in m.of_kind("Lieu").filter(|(_, o)| o.int("Geom") == g) {
            if !used.contains(&k) && !m.sym(o.int("m")).trim().is_empty() {
                i.point(sheet, k);
            }
        }
        let on = |v: i64| m.obj(v).is_some_and(|v| v.int("Geom") == g);
        for (k, _) in m.of_kind("Cran").filter(|(_, o)| on(o.int("Vect"))) {
            i.notch(sheet, k);
        }
        for (k, _) in m.of_kind("Rep").filter(|(_, o)| on(o.int("Vect")) && (one || o.int("Piec") == 0)) {
            i.grain(sheet, k);
        }
        for (pi, &pc) in pieces.iter().enumerate() {
            let title = piece_name(pc, pi);
            match i.r.outline(pc) {
                Ok(o) => {
                    moved = moved.max(o.moved);
                    if o.gap > 0.0 {
                        gaps.push(format!("{title} ({:.1} mm)", o.gap));
                    }
                    let cut = if o.has_seam() || !o.pleats.is_empty() { o.cloth() } else { Vec::new() };
                    let piece = Some(PieceLine {
                        sides: o.sides.clone(),
                        cut,
                        seams: o.seams.clone(),
                        pleats: !o.pleats.is_empty(),
                        rec: pc,
                        lies: i.lies(pc, g),
                    });
                    if one {
                        if let Some(s) = i.p.sheet_mut(sheet) {
                            s.piece = piece;
                        }
                        continue;
                    }
                    let s = i.p.add_sheet(&title);
                    if let Some(s) = i.p.sheet_mut(s) {
                        s.piece = piece;
                    }
                    i.link(s, pc);
                    let layers = i.layers_of(pc);
                    i.put(s, &layers, Shape::Line { pts: o.points(), closed: true }, None);
                    let inner = m.of_kind("IntPiec").find(|(_, o)| o.int("Piec") == pc).map(|(_, o)| o);
                    if let Some(o) = inner {
                        o.ints("Ci").iter().for_each(|&k| i.line(s, k));
                        o.ints("Pi").iter().for_each(|&k| i.point(s, k));
                        o.ints("Cri").iter().for_each(|&k| i.notch(s, k));
                    }
                    for (k, _) in m.of_kind("Rep").filter(|(_, o)| o.int("Piec") == pc) {
                        i.grain(s, k);
                    }
                }
                Err(e) => gaps.push(format!("{title}: {e}")),
            }
        }
    }
    if i.p.sheets.is_empty() && !own {
        return Err("the model has no sheets.".into());
    }

    // What the user should know was not turned into something they can edit.
    let has = |k: &str| m.of_kind(k).next().is_some();
    let mut notes = Vec::new();
    // Every complete model ends with this record.
    if m.objs.last().is_none_or(|o| o.kind != "NId") {
        notes.push("WARNING: this file looks cut short. Sheets and lines may be missing. Get a complete copy before you work on it.".into());
    }
    for (kinds, text) in [
        (&["Loi"][..], "Grading: press F9 to see all sizes"),
        (&["Mes", "Cit", "Bar", "Ligne", "Ev"], "Measurements: kept, not shown yet"),
        (&["Pli", "Deplie"], "Pleats and folds: kept, not shown yet"),
        (&["Phse", "Cout", "PaC"], "3D assembly: kept, not shown yet"),
    ] {
        if !own && kinds.iter().any(|k| has(k)) {
            notes.push(text.to_string());
        }
    }
    if !own && m.of_kind("Var").count() > 1 {
        notes.push("Variants: only the first one is shown, under Variant (F8)".into());
    }
    const KNOWN: &str = " Mod Geom Piec Cont Mrg Lieu Crb Sc CrTr PsP Bz PgA PgC Vect Transpo Cran OCran Rep IntPiec Chp Reg Loi VCout Fini Dec ArtP Var Mes Cit Bar Ligne Ev Pli Deplie Phse Cout PaC Tail TlS Ech TEvol SyEv VCurv Cmp NId CompatMod Rep_Mes CorT TevMod OMrq Correctif ";
    let other: BTreeSet<&str> = m.objs.iter().map(|o| o.kind.as_str()).filter(|k| !k.is_empty() && !KNOWN.contains(&format!(" {k} "))).collect();
    if !other.is_empty() {
        notes.push(format!("Unknown records: {}", other.into_iter().collect::<Vec<_>>().join(", ")));
    }
    for (what, n) in &i.failed {
        notes.push(format!("{n} {what} could not be worked out and are missing from the sheets"));
    }
    if moved > 0.5 {
        notes.push(format!("Some piece corners were set where their lines cross (up to {moved:.1} mm from the stored position)"));
    }
    if !gaps.is_empty() {
        notes.push(format!("Outlines to check: {}", gaps.join("; ")));
    }
    let mut p = i.p;
    drop(i.r);
    p.source = Some(Source { name: format!("{name}.mdl"), bytes: Arc::new(b), not_understood: notes });
    finish(p)
}

fn from_dxf(b: &[u8], name: &str) -> Result<Pattern, String> {
    let doc = dxf::parse(&dxf::decode(b)).map_err(|e| e.0)?;
    let r = dxf::extract_pieces(&doc, dxf::Units::Auto).map_err(|e| e.0)?;
    let mut p = Pattern::new(name);
    for q in &r.pieces {
        let title = if q.size.is_empty() { q.name.clone() } else { format!("{} {}", q.name, q.size) };
        let s = p.add_sheet(&title);
        let pts = q.outline.iter().map(|&at| LinePt { at, corner: true, rec: None }).collect();
        p.add_object(s, Shape::Line { pts, closed: true });
        if let Some([a, b]) = q.grain {
            p.add_object(s, Shape::Grain { a, b });
        }
    }
    p.source = Some(Source { name: format!("{name}.dxf"), bytes: Arc::new(b.to_vec()), not_understood: r.warnings });
    finish(p)
}

/// Further out than this (10 km, in mm) a position is a damaged number.
const FAR: f64 = 1e7;

fn finish(mut p: Pattern) -> Result<Pattern, String> {
    let mut bad = 0;
    for s in &mut p.sheets {
        let n = s.objects.len();
        s.objects.retain(|o| o.shape.is_finite() && o.shape.points().iter().all(|q| q.x.abs() < FAR && q.y.abs() < FAR));
        bad += n - s.objects.len();
    }
    if let (1.., Some(s)) = (bad, &mut p.source) {
        s.not_understood.push(format!("{bad} objects have an impossible position and are left out"));
    }
    p.current = p.sheets.first().map(|s| s.id);
    let area: f64 = p.sheets.iter().map(|s| { let b: BBox = s.bounds(); b.width() * b.height() }).sum();
    let widest = p.sheets.iter().map(|s| s.bounds().width()).fold(0.0, f64::max);
    p.arrange((area * 2.0).sqrt().max(widest));
    Ok(p)
}
