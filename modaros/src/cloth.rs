//! What a pattern gives to the cutting room: each piece as it lies on the cloth, in one size, with how many
//! of it a garment needs. Domino makes its markers from this.

use crate::geom::{self, BBox, Pt};
use crate::grade;
use crate::import;
use crate::mdl::Model;
use crate::mdl_geom::{smooth, Step};
use crate::model::*;
use std::collections::HashMap;

/// A piece on the cloth. The grain runs along x, and the lower left corner of its box is at 0,0.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    /// Code of the cloth it is cut from; empty when the pattern has none.
    pub fabric: String,
    /// Copies for one garment that all lie the same way.
    pub single: u32,
    /// Left and right pairs for one garment.
    pub pairs: u32,
    pub outline: Vec<Pt>,
}

/// The sizes of a pattern from small to large, and which of them is the base. Empty when it has only one.
pub fn sizes(p: &Pattern) -> (Vec<String>, usize) {
    let axis = p.source.as_ref().filter(|_| p.is_model()).and_then(|s| grade::axes(&s.bytes, None).into_iter().next());
    let all = axis.map_or_else(Vec::new, |a| a.sizes);
    let base = all.iter().position(|z| z.step == 0.0).unwrap_or(0);
    (all.into_iter().map(|z| z.name).collect(), base)
}

/// Lays a sheet's outline on the cloth.
fn lay(outline: &[Pt], lies: Lies) -> Vec<Pt> {
    let mut l = geom::rotate(outline, -lies.grain);
    if lies.over {
        l.iter_mut().for_each(|p| p.y = -p.y);
        // Outlines keep running the same way round.
        l.reverse();
    }
    l.dedup_by(|a, b| a.dist(*b) < 1e-6);
    if l.len() > 1 && l[0].dist(l[l.len() - 1]) < 1e-6 {
        l.pop();
    }
    let low = BBox::of(&l).min;
    geom::translate(&l, Pt::new(-low.x, -low.y))
}

fn closed(pts: &[LinePt]) -> Vec<Pt> {
    let mut q = pts.to_vec();
    q.extend(pts.first().copied());
    smooth(&q).0
}

/// The outline that is cut, and how it lies. `None` for a sheet that holds no piece.
fn cut_of(s: &Sheet) -> Option<(Vec<Pt>, Lies)> {
    if let Some(q) = &s.piece {
        return Some((if q.cut.is_empty() { q.sides.concat() } else { q.cut.concat() }, q.lies));
    }
    if s.from.is_some() {
        return None;
    }
    // On a sheet without a model the largest closed line is the piece.
    let lines = s.objects.iter().filter_map(|o| match &o.shape {
        Shape::Line { pts, closed: true } if pts.len() > 2 => Some(closed(pts)),
        _ => None,
    });
    let grain = s.objects.iter().find_map(|o| if let Shape::Grain { a, b } = o.shape { Some((b.y - a.y).atan2(b.x - a.x)) } else { None });
    lines.max_by(|a, b| geom::area(a).total_cmp(&geom::area(b))).map(|l| (l, Lies { grain: grain.unwrap_or(0.0), over: false }))
}

/// How many of each piece the first variant of a model asks for, by the record of the piece. Pieces that were cut
/// out in Modaros stand behind the variant and are not on its list yet: one for each garment, of the main cloth.
pub(crate) fn counts(m: &Model) -> HashMap<i64, (u32, u32, String)> {
    let mut out: HashMap<i64, (u32, u32, String)> = HashMap::new();
    let Some((var, _)) = m.of_kind("Var").next() else { return out };
    for (k, a) in m.of_kind("ArtP").filter(|(_, a)| a.int("Var") == var) {
        let piece = m.obj(a.int("Cmp")).map_or(0, |c| c.int("Piec"));
        let mut all = (0, 0, String::new());
        for (_, c) in m.of_kind("Chp").filter(|(_, c)| c.int("ref") == k) {
            let n = c.int("ent").clamp(0, 99) as u32;
            match m.sym(c.int("nom")) {
                "#nb_p_s" => all.0 += n,
                "#nb_p_d" | "#nb_p_dy" => all.1 += n,
                "#ttiss" => all.2 = m.sym(c.int("ch")).trim().to_string(),
                _ => {}
            }
        }
        let e = out.entry(piece).or_default();
        *e = (e.0 + all.0, e.1 + all.1, all.2);
    }
    let mut cloths: HashMap<&str, usize> = HashMap::new();
    out.values().filter(|c| c.0 + c.1 > 0).for_each(|c| *cloths.entry(c.2.as_str()).or_default() += 1);
    let main = cloths.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|c| c.0.to_string()).unwrap_or_default();
    // In a pattern of our own nobody has said so.
    let main = if crate::blank::is_own_file(m) { String::new() } else { main };
    for (k, _) in m.of_kind("Piec").filter(|(k, _)| *k > var) {
        out.entry(k).or_insert((1, 0, main.clone()));
    }
    out
}

/// The pieces of a pattern in each of the sizes, or as they are drawn when it has no sizes.
pub fn parts(p: &Pattern, sizes: &[String]) -> Result<Vec<(String, Vec<Part>)>, String> {
    let model = p.source.as_ref().filter(|_| p.is_model());
    let axis = model.and_then(|s| grade::axes(&s.bytes, None).into_iter().next());
    let count = match model {
        Some(s) => counts(&Model::parse(&s.bytes)?),
        None => HashMap::new(),
    };
    // Sheets can have been given another name since the model was opened.
    let names: HashMap<i64, &str> = p.sheets.iter().filter_map(|s| Some((s.from?, s.name.as_str()))).collect();
    let part = |s: &Sheet| {
        let (outline, lies) = cut_of(s)?;
        let (single, pairs, fabric) = match &s.piece {
            Some(q) if !count.is_empty() => count.get(&q.rec).cloned().unwrap_or_default(),
            _ => (1, 0, String::new()),
        };
        let name = s.from.and_then(|k| names.get(&k)).map_or(s.name.clone(), |n| n.to_string());
        Some(Part { name, fabric, single, pairs, outline: lay(&outline, lies) })
    };
    let all = |q: &Pattern, size: &str| -> Result<(String, Vec<Part>), String> {
        let kept = |s: &&Sheet| s.from.is_none_or(|k| names.contains_key(&k));
        let l: Vec<Part> = q.sheets.iter().filter(kept).filter_map(part).collect();
        if l.is_empty() { Err("this pattern has no pieces with a closed outline".into()) } else { Ok((size.to_string(), l)) }
    };
    let (Some(src), Some(axis)) = (model, axis) else { return Ok(vec![all(p, "")?]) };
    let own = p.sheets.iter().filter(|s| s.from.is_none()).cloned().collect::<Vec<_>>();
    sizes
        .iter()
        .map(|name| {
            let z = axis.sizes.iter().find(|z| z.name == *name).ok_or_else(|| format!("size {name} is not in this pattern"))?;
            let mut q = import::read_size(src.bytes.clone(), axis.step(z))?;
            q.sheets.extend(own.iter().cloned());
            all(&q, name)
        })
        .collect()
}

/// One piece of a model by name, at the given distance from the base size on each axis: its outline turned as it
/// lies on the cloth, and whether it was turned over.
pub fn piece(model: &[u8], name: &str, at: Step) -> Result<(Vec<Pt>, bool), String> {
    let q = import::read_size(std::sync::Arc::new(model.to_vec()), at)?;
    let s = q.sheets.iter().find(|s| s.piece.is_some() && s.name == name.trim()).ok_or_else(|| {
        let why = q.source.iter().flat_map(|s| &s.not_understood).find(|n| n.starts_with("Outlines to check") && n.contains(name.trim()));
        why.cloned().unwrap_or_else(|| format!("piece {} is not in the model", name.trim()))
    })?;
    let (outline, lies) = cut_of(s).ok_or("the piece has no outline")?;
    Ok((lay(&outline, lies), lies.over))
}
