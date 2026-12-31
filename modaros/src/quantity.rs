//! How many of each piece a garment needs, and of which cloth. A model keeps this in its variant.

use crate::cloth;
use crate::draw::check_whole;
use crate::mdl::Model;
use crate::model::*;
use crate::store::Store;

#[derive(Clone, Debug, PartialEq)]
pub struct Quantity {
    pub sheet: Id,
    pub name: String,
    /// Copies that all lie the same way.
    pub single: u32,
    /// Left and right pairs.
    pub pairs: u32,
    /// Code of the cloth.
    pub fabric: String,
}

/// The most copies of a piece in one garment.
pub const MOST: u32 = 99;
const FIELDS: [&str; 4] = ["#nb_p_s", "#nb_p_d", "#nb_p_dy", "#ttiss"];

/// The record that holds a field of an article.
fn held(s: &Store, article: i64, field: &str) -> Option<i64> {
    s.of_kind("Chp").into_iter().find(|&k| s.int(k, "ref") == article && s.text(k, "nom") == field)
}

/// Puts a piece that is not in the variant yet into it. Returns its article.
fn add_article(s: &mut Store, var: i64, piece: i64) -> Result<i64, String> {
    const NONE: &str = "This model has no variant that can hold the quantities";
    let whole = |s: &Store, k: i64| s.int(k, "Var") == var && s.int(k, "Cmp") > 0 && FIELDS.iter().all(|f| held(s, k, f).is_some());
    let like = s.of_kind("ArtP").into_iter().find(|&k| whole(s, k)).ok_or(NONE)?;
    let end = |s: &Store| s.last() as i64;
    let e = end(s);
    let part = s.add_like(s.int(like, "Cmp"), e)?;
    s.set_int(part, "Piec", piece)?;
    let e = end(s);
    let article = s.add_like(like, e)?;
    s.set_int(article, "Cmp", part)?;
    for f in FIELDS {
        let from = held(s, like, f).ok_or(NONE)?;
        let e = end(s);
        let k = s.add_like(from, e)?;
        s.set_int(k, "ref", article)?;
        if f != "#ttiss" {
            s.set_int(k, "ent", 0)?;
        }
    }
    Ok(article)
}

fn set_in_model(s: &mut Store, piece: i64, q: &Quantity) -> Result<(), String> {
    check_whole(s)?;
    let var = *s.of_kind("Var").first().ok_or("This model has no variant that can hold the quantities")?;
    let mut articles: Vec<i64> = s.of_kind("ArtP").into_iter().filter(|&k| s.int(k, "Var") == var && s.int(s.int(k, "Cmp"), "Piec") == piece).collect();
    if articles.is_empty() {
        articles.push(add_article(s, var, piece)?);
    }
    for (n, &a) in articles.iter().enumerate() {
        // A piece can stand in the variant more than once; the first place then holds all of them.
        let (single, pairs) = if n == 0 { (q.single, q.pairs) } else { (0, 0) };
        for (f, v) in [("#nb_p_s", single), ("#nb_p_d", pairs), ("#nb_p_dy", 0)] {
            match held(s, a, f) {
                Some(k) => s.set_int(k, "ent", v.into())?,
                None if v == 0 => {}
                None => return Err("This model has no variant that can hold the quantities".into()),
            }
        }
        if let Some(k) = held(s, a, "#ttiss").filter(|&k| s.text(k, "ch").trim() != q.fabric) {
            let word = if q.fabric.is_empty() { 0 } else { s.add_text(&q.fabric)? };
            s.set_int(k, "ch", word)?;
        }
    }
    Ok(())
}

impl Pattern {
    /// What a garment needs of each piece.
    pub fn quantities(&self) -> Result<Vec<Quantity>, String> {
        let src = self.source.as_ref().filter(|_| self.is_model()).ok_or("Quantities are only kept in a model. Give them in Domino for this pattern")?;
        let m = Model::parse(&src.bytes)?;
        if m.of_kind("Var").next().is_none() {
            return Err("This model has no variant that can hold the quantities".into());
        }
        let all = cloth::counts(&m);
        let l: Vec<Quantity> = self
            .sheets
            .iter()
            .filter_map(|s| {
                let (single, pairs, fabric) = all.get(&s.piece.as_ref()?.rec).cloned().unwrap_or_default();
                Some(Quantity { sheet: s.id, name: s.name.clone(), single, pairs, fabric })
            })
            .collect();
        if l.is_empty() { Err("There are no pieces yet. Cut one out of the drawing first (F4, Seam)".into()) } else { Ok(l) }
    }

    /// Changes the quantities that differ from the ones the model has.
    pub fn set_quantities(&mut self, all: &[Quantity]) -> Result<(), String> {
        let old = self.quantities()?;
        for q in all {
            if q.single.max(q.pairs) > MOST {
                return Err(format!("A garment can have at most {MOST} of a piece"));
            }
            if q.fabric.chars().count() > 20 || q.fabric.chars().any(char::is_control) {
                return Err("The code of a cloth can have at most 20 letters".into());
            }
        }
        let changed: Vec<(i64, &Quantity)> = all.iter().filter(|q| !old.contains(q)).filter_map(|q| Some((self.sheet(q.sheet)?.piece.as_ref()?.rec, q))).collect();
        if changed.is_empty() {
            return Ok(());
        }
        // Everything new goes to the end, so the numbers of the pieces stay as they are.
        self.edit_model(|s| changed.iter().try_for_each(|(k, q)| set_in_model(s, *k, q)))
    }
}
