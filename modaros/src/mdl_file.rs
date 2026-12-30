//! Saves a model as a new `.MDL` file. Before the file gets its name it is read back and compared, in
//! every size, with what the user sees.

use crate::geom::Pt;
use crate::grade;
use crate::import;
use crate::mdl::Model;
use crate::mdl_geom::smooth;
use crate::model::*;
use crate::store::Store;
use std::path::Path;
use std::sync::Arc;

/// Whether users are offered `.MDL` when they save. On since a licensed Modaris V8R1 opened files changed by
/// Modaros and exported the same outlines. Switch it off if that is ever found not to hold.
pub const OFFERED: bool = true;

/// Largest difference allowed, in mm.
const NEAR: f64 = 0.1;

fn model(p: &Pattern) -> Result<&Arc<Vec<u8>>, String> {
    let s = p.source.as_ref().filter(|_| p.is_model());
    s.map(|s| &s.bytes).ok_or_else(|| "Only a model that was opened from an .MDL can be saved as .MDL. Use .mdro for this one".into())
}

/// What the user sees that an `.MDL` file would not hold.
pub fn left_out(p: &Pattern) -> Result<Vec<String>, String> {
    let fresh = import::read(model(p)?.to_vec(), "")?;
    let mut out = Vec::new();
    for s in &p.sheets {
        match fresh.sheets.iter().find(|f| s.from.is_some() && f.from == s.from) {
            None => out.push(format!("sheet {}, which is not part of the model", s.name)),
            Some(f) if f.name != s.name => out.push(format!("the new name of sheet {} ({} in the model)", s.name, f.name)),
            Some(_) => {}
        }
    }
    for f in fresh.sheets.iter().filter(|f| p.sheets.iter().all(|s| s.from != f.from)) {
        out.push(format!("that sheet {} was deleted: it is still in the model", f.name));
    }
    for l in p.layers.iter().filter(|l| fresh.layers.iter().all(|f| !f.name.eq_ignore_ascii_case(&l.name))) {
        out.push(format!("layer {}", l.name));
    }
    Ok(out)
}

/// The dense path of every line of a sheet.
fn lines(s: &Sheet) -> Vec<Vec<Pt>> {
    let path = |o: &Object| match &o.shape {
        Shape::Line { pts, closed } => {
            let mut q = pts.clone();
            if *closed {
                q.extend(pts.first().copied());
            }
            Some(smooth(&q).0)
        }
        _ => None,
    };
    s.objects.iter().filter_map(path).collect()
}

fn off(p: Pt, l: &[Vec<Pt>]) -> f64 {
    let near = |w: &[Pt]| {
        let (v, u) = (w[1] - w[0], p - w[0]);
        let t = ((u.x * v.x + u.y * v.y) / (v.x * v.x + v.y * v.y).max(1e-12)).clamp(0.0, 1.0);
        p.dist(Pt::new(w[0].x + v.x * t, w[0].y + v.y * t))
    };
    l.iter().flat_map(|l| l.windows(2)).map(near).fold(f64::INFINITY, f64::min)
}

/// Compares every point of every object.
fn same(shown: &Pattern, file: &Pattern, size: &str) -> Result<(), String> {
    for s in shown.sheets.iter().filter(|s| s.from.is_some()) {
        let differs = || format!("{}{size} is not the same in the file", s.name);
        let f = file.sheets.iter().find(|f| f.from == s.from).ok_or_else(differs)?;
        let alike = |a: &Object, b: &Object| {
            let (p, q) = (a.shape.points(), b.shape.points());
            a.rec == b.rec && p.len() == q.len() && p.iter().zip(&q).all(|(p, q)| p.dist(*q) <= NEAR)
        };
        if s.objects.len() != f.objects.len() || !s.objects.iter().zip(&f.objects).all(|(a, b)| alike(a, b)) {
            return Err(differs());
        }
    }
    Ok(())
}

/// Reads `file` as if it were new and compares it with the pattern, in every size. Outlines are also
/// worked out by the older reader, which was checked against Diamino's own output.
pub fn check(p: &Pattern, file: Vec<u8>) -> Result<(), String> {
    if Store::parse(&file)?.bytes() != file {
        return Err("the file cannot be read back".into());
    }
    let (shown, file) = (model(p)?, Arc::new(file));
    same(p, &import::read(file.to_vec(), "")?, "")?;
    let old = Model::parse(&file)?;
    let axes = grade::axes(shown, None);
    let sizes: Vec<(usize, &grade::Axis, &grade::Size)> = axes.iter().enumerate().flat_map(|(n, a)| a.sizes.iter().map(move |z| (n, a, z))).collect();
    let one = |&(n, a, z): &(usize, &grade::Axis, &grade::Size)| -> Result<(), String> {
        let size = format!(" in size {}", z.name);
        let now = import::read_size(file.clone(), a.step(z))?;
        same(&import::read_size(shown.clone(), a.step(z))?, &now, &size)?;
        let mut labels = vec![""; n + 1];
        labels[n] = &z.name;
        for name in old.piece_names() {
            // The older reader does not know every kind of line.
            let (Ok(o), Some(s)) = (old.outline(&name, &labels), now.sheets.iter().find(|s| s.name == name)) else { continue };
            let l = lines(s);
            let far = o.iter().map(|&q| off(q, &l)).fold(0.0, f64::max);
            if far > NEAR {
                return Err(format!("the outline of {name}{size} is uncertain by {far:.1} mm"));
            }
        }
        Ok(())
    };
    std::thread::scope(|t| {
        let part = sizes.len().div_ceil(6).max(1);
        let work: Vec<_> = sizes.chunks(part).map(|c| t.spawn(move || c.iter().try_for_each(one))).collect();
        work.into_iter().try_for_each(|w| w.join().unwrap_or_else(|_| Err("the file cannot be read back".into())))
    })
}

/// How many pieces the older reader can compare, for `examples/save_check.rs`.
pub fn covered(file: &[u8]) -> usize {
    Model::parse(file).map_or(0, |m| m.piece_names().iter().filter(|n| m.outline(n, &[]).is_ok()).count())
}

/// Saves to a new file. A file that is there is never replaced, so the original stays as it is.
pub fn save(p: &Pattern, to: &Path) -> Result<(), String> {
    let fail = |e: String| format!("Could not save {}: {e}.", to.display());
    let bytes = model(p)?;
    let there = || fail("there is already a file with this name. An .MDL is always saved as a new file. Choose another name".into());
    if to.exists() {
        return Err(there());
    }
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = Path::new(&tmp);
    let done = (|| {
        let io = |e: std::io::Error| fail(e.to_string());
        let mut f = std::fs::File::create(tmp).map_err(io)?;
        std::io::Write::write_all(&mut f, bytes).and_then(|()| f.sync_all()).map_err(io)?;
        drop(f);
        check(p, std::fs::read(tmp).map_err(io)?).map_err(fail)?;
        // Unlike a rename, a hard link never replaces a file. Drives without links get a plain rename.
        match std::fs::hard_link(tmp, to) {
            Ok(()) => Ok(()),
            Err(_) if to.exists() => Err(there()),
            Err(_) => std::fs::rename(tmp, to).map_err(io),
        }
    })();
    let _ = std::fs::remove_file(tmp);
    done
}
