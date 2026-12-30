//! Sizes and grading rules of a model. A rule holds how far a point moves in x and y at some sizes;
//! in between the move is worked out in a straight line. Every point has a rule of its own.

use crate::edit::why_fixed;
use crate::mdl::Model;
use crate::mdl_geom::{breaks, rule_at, Step};
use crate::store::Store;

#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub name: String,
    /// Distance from the base size, as the model counts it.
    pub step: f64,
}

/// One way in which sizes differ, such as size or length of leg.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub name: String,
    pub sizes: Vec<Size>,
}

impl Axis {
    pub fn step(&self, s: &Size) -> Step {
        Step::from([(self.name.clone(), s.step)])
    }
}

/// The axes and sizes of a sheet (`from` = its record), or of the model when no sheet is given.
pub fn axes(b: &[u8], from: Option<i64>) -> Vec<Axis> {
    let Ok(m) = Model::parse(b) else { return Vec::new() };
    let geom = from.and_then(|k| m.obj(k)).map(|o| if o.kind == "Piec" { o.int("Geom") } else { from.unwrap_or(0) });
    let holder = match geom {
        Some(g) => m.obj(g),
        None => m.of_kind("Mod").next().map(|(_, o)| o),
    };
    let Some(sy) = holder.and_then(|o| m.obj(o.int("SyEv"))) else { return Vec::new() };
    sy.ints("TEvol")
        .iter()
        .map(|&t| {
            let mut sizes: Vec<Size> = m
                .of_kind("Ech")
                .filter(|(_, e)| e.int("TEvol") == t)
                .map(|(_, e)| Size { name: m.sym(e.int("nm")).trim().to_string(), step: e.int("n") as f64 / e.int("d").max(1) as f64 })
                .collect();
            sizes.sort_by(|a, b| a.step.total_cmp(&b.step));
            sizes.dedup_by(|a, b| a.step == b.step);
            Axis { name: m.axis(t).to_string(), sizes }
        })
        .filter(|a| a.sizes.len() > 1)
        .collect()
}

/// How far a point moves from the base size at one size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub step: f64,
    pub x: f64,
    pub y: f64,
}

/// The point's own moves at each size of an axis. `None` when it has no rule and follows its neighbours.
pub fn rule(b: &[u8], k: i64, axis: &Axis) -> Result<Option<Vec<Move>>, String> {
    let s = Store::parse(b)?;
    may_grade(&s, k)?;
    let m = Model::parse(b)?;
    let Some(reg) = rule_for(&m, &s, k, axis)?.and_then(|l| m.obj(s.int(l, "Reg"))) else { return Ok(None) };
    let (_, points) = breaks(&m, reg);
    let at = |f: &str, t: f64| {
        let v = reg.floats(f);
        let p: Vec<_> = points.iter().filter_map(|&(n, i)| Some((n, *v.get(i)?, 0.0))).collect();
        if p.is_empty() { 0.0 } else { crate::mdl::interp(&p, t).0 }
    };
    let base = (at("x", 0.0), at("y", 0.0));
    Ok(Some(axis.sizes.iter().map(|z| Move { step: z.step, x: at("x", z.step) - base.0, y: at("y", z.step) - base.1 }).collect()))
}

/// The rule of a point for an axis. A point can have one for each axis.
fn rule_for(m: &Model, s: &Store, k: i64, axis: &Axis) -> Result<Option<i64>, String> {
    let all: Vec<(i64, String)> = s.ints(k, "Loi").into_iter().map(|l| (l, m.obj(s.int(l, "Reg")).map(|r| breaks(m, r).0).unwrap_or_default())).collect();
    // A rule without steps moves nothing yet, so it can serve any axis.
    match all.iter().find(|(_, a)| *a == axis.name).or(all.iter().find(|(_, a)| a.is_empty())) {
        Some((l, _)) => Ok(Some(*l)),
        None if all.is_empty() => Ok(None),
        None => Err(format!("This point is only graded along {}, and Modaros cannot add a second rule yet", all[0].1)),
    }
}

fn may_grade(s: &Store, k: i64) -> Result<(), String> {
    if let Some(why) = why_fixed(s, k) {
        return Err(why.split('.').next().unwrap_or(why).to_string() + ", so it has no grading of its own");
    }
    if s.ints(k, "Loi").iter().any(|&l| s.int(l, "Vect") > 0) {
        return Err("This point has a rule along a direction, which Modaros cannot change yet".into());
    }
    if !s.has(k, "Loi") {
        return Err("This point cannot take a rule".into());
    }
    Ok(())
}

/// Breakpoints that say the same as all the moves: ends, base size, and every place where the step changes.
fn thin(moves: &[Move]) -> Vec<Move> {
    let mut v = moves.to_vec();
    if !v.iter().any(|m| m.step == 0.0) {
        v.push(Move { step: 0.0, x: 0.0, y: 0.0 });
    }
    v.sort_by(|a, b| a.step.total_cmp(&b.step));
    let mut out: Vec<Move> = Vec::new();
    for (i, m) in v.iter().enumerate() {
        let needed = m.step == 0.0 || out.last().zip(v.get(i + 1)).is_none_or(|(a, b)| {
            let t = (m.step - a.step) / (b.step - a.step);
            (a.x + (b.x - a.x) * t - m.x).abs() > 1e-6 || (a.y + (b.y - a.y) * t - m.y).abs() > 1e-6
        });
        if needed {
            out.push(*m);
        }
    }
    out
}

/// Gives a point the moves at the sizes of an axis. The base size stays as it is.
pub fn set_rule(s: &mut Store, k: i64, axis: &Axis, moves: &[Move]) -> Result<(), String> {
    may_grade(s, k)?;
    if moves.iter().any(|m| !m.x.is_finite() || !m.y.is_finite()) {
        return Err("That is not a distance".into());
    }
    if moves.iter().any(|m| m.step == 0.0 && (m.x != 0.0 || m.y != 0.0)) {
        return Err("The base size cannot move by grading. Use Reshape".into());
    }
    let mut k = k;
    let new = s.ints(k, "Loi").is_empty();
    if new {
        // A new rule, made like an earlier one that has both x and y.
        let like = s.of_kind("Loi").into_iter().take_while(|&l| l < k).find(|&l| !s.has(l, "Vect") && s.has(s.int(l, "Reg"), "y"));
        let like = like.ok_or("No earlier point in this model has a rule to start from")?;
        let reg = s.add_like(s.int(like, "Reg"), k)?;
        let loi = s.add_like(like, reg + 1)?;
        k += 2;
        s.set_int(loi, "Reg", reg)?;
        s.set_ints(k, "Loi", &[loi])?;
    }
    let loi = rule_for(&Model::parse(&s.bytes())?, s, k, axis)?.ok_or("The rule is gone")?;
    let mut reg = s.int(loi, "Reg");
    if !s.has(reg, "x") || !s.has(reg, "y") {
        return Err("This rule has a form Modaros cannot change yet".into());
    }
    let sy = s.int(s.int(k, "Geom"), "SyEv");
    let all = s.ints(sy, "TEvol");
    let name = |s: &Store, t: i64| Model::parse(&s.bytes()).map(|m| m.axis(t).to_string()).unwrap_or_default();
    let main = all.iter().copied().find(|&t| name(s, t) == axis.name).ok_or("The sheet does not have these sizes")?;

    // Some rules hold a small distance at the base size as well. It stays in.
    let m = Model::parse(&s.bytes())?;
    let rest = |f: &str| m.obj(reg).map_or(0.0, |r| rule_at(&m, r, f, &Step::new()));
    let rest = if new { (0.0, 0.0) } else { (rest("x"), rest("y")) };
    let moves = thin(moves);
    let mut tails = Vec::new();
    for m in &moves {
        // One mark per axis; the other axes stay at their base size.
        let mut marks = Vec::new();
        for &t in &all {
            let step = if t == main { m.step } else { 0.0 };
            marks.push(mark(s, t, step, &mut reg)?);
        }
        let same = |s: &Store, l: i64| {
            let mut a = s.ints(l, "TlS");
            let mut b = marks.clone();
            a.sort();
            b.sort();
            a == b
        };
        let have = s.of_kind("Tail").into_iter().take_while(|&l| l < reg).find(|&l| same(s, l));
        let tail = match have {
            Some(l) => l,
            None => {
                let like = s.of_kind("Tail").into_iter().find(|&l| l < reg).ok_or("The model has no size marks to start from")?;
                let l = s.add_like(like, reg)?;
                reg += 1;
                s.set_ints(l, "TlS", &marks)?;
                l
            }
        };
        tails.push(tail);
    }
    s.set_ints(reg, "Tail", &tails)?;
    s.set_floats(reg, "x", &moves.iter().map(|m| m.x + rest.0).collect::<Vec<_>>())?;
    s.set_floats(reg, "y", &moves.iter().map(|m| m.y + rest.1).collect::<Vec<_>>())
}

/// The mark for one size on one axis, standing before the rule. Marks never move once made, because
/// everything new is put right in front of the rule.
fn mark(s: &mut Store, tevol: i64, step: f64, reg: &mut i64) -> Result<i64, String> {
    let on = |s: &Store, k: i64| s.int(k, "TEvol") == tevol;
    let at = |s: &Store, k: i64| s.int(k, "n") as f64 / s.int(k, "d").max(1) as f64;
    let marks: Vec<i64> = s.of_kind("TlS").into_iter().take_while(|&k| k < *reg).filter(|&k| on(s, k)).collect();
    if let Some(&k) = marks.iter().find(|&&k| at(s, k) == step) {
        return Ok(k);
    }
    let like = *marks.first().ok_or("The model has no size marks to start from")?;
    let (n, d) = s.of_kind("Ech").into_iter().find(|&k| on(s, k) && at(s, k) == step).map_or((step.round() as i64, 1), |k| (s.int(k, "n"), s.int(k, "d")));
    let k = s.add_like(like, *reg)?;
    *reg += 1;
    s.set_int(k, "n", n)?;
    s.set_int(k, "d", d)?;
    Ok(k)
}
