//! Saving and loading `.mdro` files, and the recovery copy kept while working.

use crate::model::Pattern;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const VERSION: u64 = 1;

/// Bytes stored as base64 text.
pub mod b64 {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde::{Deserialize, Deserializer, Serializer};
    use std::sync::Arc;
    pub fn serialize<S: Serializer>(b: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(b.as_slice()))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let s = String::deserialize(d)?;
        STANDARD.decode(s).map(Arc::new).map_err(serde::de::Error::custom)
    }
}

#[derive(Serialize)]
struct Out<'a> {
    modaros: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    original: Option<&'a Path>,
    pattern: &'a Pattern,
}

#[derive(Deserialize)]
struct Head {
    modaros: u64,
    original: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Body {
    pattern: Pattern,
}

fn with_suffix(p: &Path, s: &str) -> PathBuf {
    let mut n = p.as_os_str().to_owned();
    n.push(s);
    n.into()
}

/// Writes to a temporary file first, so a failure never damages the file already there.
/// The previous version stays beside it as `.bak`.
pub fn save(p: &Pattern, to: &Path) -> Result<(), String> {
    write(p, to, None, true)
}

fn write(p: &Pattern, to: &Path, original: Option<&Path>, backup: bool) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not save {}: {e}", to.display());
    let old = fs::metadata(to).ok();
    if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(format!("Could not save {}: the file is read-only.", to.display()));
    }
    // JSON has no way to write such numbers, so the file could never be opened again.
    let bad = |s: &&crate::model::Sheet| !s.at.x.is_finite() || !s.at.y.is_finite() || s.objects.iter().any(|o| !o.shape.is_finite());
    if let Some(s) = p.sheets.iter().find(bad) {
        return Err(format!("Could not save {}: sheet {} holds an impossible position.", to.display(), s.name));
    }
    let text = serde_json::to_vec(&Out { modaros: VERSION, original, pattern: p }).map_err(|e| format!("Could not save: {e}"))?;
    let tmp = with_suffix(to, ".tmp");
    let done = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&text)?;
        f.sync_all()?;
        drop(f);
        if backup && old.is_some() {
            fs::copy(to, with_suffix(to, ".bak"))?;
        }
        fs::rename(&tmp, to)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done.map_err(fail)
}

pub fn load(from: &Path) -> Result<Pattern, String> {
    let b = fs::read(from).map_err(|e| format!("Could not open {}: {e}", from.display()))?;
    parse(&b).map_err(|e| format!("Could not open {}: {e}", from.display()))
}

pub fn parse(b: &[u8]) -> Result<Pattern, String> {
    let bad = |_| "the file is damaged or is not a Modaros file.".to_string();
    let h: Head = serde_json::from_slice(b).map_err(bad)?;
    if h.modaros > VERSION {
        return Err("it was made by a newer version of Modaros.".into());
    }
    let mut p = serde_json::from_slice::<Body>(b).map(|b| b.pattern).map_err(bad)?;
    p.relink();
    p.read_pieces();
    Ok(p)
}

/// `%LOCALAPPDATA%\Modaros\recovery`
pub fn recovery_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Modaros").join("recovery")
}

pub struct Recovery {
    pub file: PathBuf,
    pub original: Option<PathBuf>,
    pub saved_at: SystemTime,
}

fn own(dir: &Path) -> PathBuf {
    // Windows uses process numbers again, so the start time is part of the name.
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let name = NAME.get_or_init(|| {
        let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        format!("{}-{t}.mdro", std::process::id())
    });
    dir.join(name)
}

/// Each running Modaros keeps its own copy.
pub fn write_recovery(dir: &Path, p: &Pattern, original: Option<&Path>) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Could not write the recovery copy: {e}"))?;
    write(p, &own(dir), original, false)
}

pub fn find_recovery(dir: &Path) -> Vec<Recovery> {
    let mut v: Vec<Recovery> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "mdro"))
        .filter_map(|e| {
            let h: Head = serde_json::from_slice(&fs::read(e.path()).ok()?).ok()?;
            Some(Recovery { file: e.path(), original: h.original, saved_at: e.metadata().ok()?.modified().ok()? })
        })
        .collect();
    v.sort_by_key(|r| std::cmp::Reverse(r.saved_at));
    v
}

/// Marks this program as running for as long as the returned file is kept open.
pub fn hold(dir: &Path) -> Option<fs::File> {
    fs::create_dir_all(dir).ok()?;
    lock(&own(dir).with_extension("lock"))
}

/// Whether the Modaros that wrote this copy is still running.
pub fn in_use(r: &Recovery) -> bool {
    let l = r.file.with_extension("lock");
    l.exists() && lock(&l).is_none()
}

/// Takes away this program's mark, and marks left by programs that were stopped.
pub fn let_go(dir: &Path, own_mark: Option<fs::File>) {
    if own_mark.is_some() {
        drop(own_mark);
        let _ = fs::remove_file(own(dir).with_extension("lock"));
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "lock") && !p.with_extension("mdro").exists() && lock(&p).is_some() {
            let _ = fs::remove_file(p);
        }
    }
}

/// Opens a file that no other program may open at the same time.
fn lock(p: &Path) -> Option<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(false);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 0);
    o.open(p).ok()
}

/// Removes this program's own recovery copy.
pub fn clear_recovery(dir: &Path) {
    let _ = fs::remove_file(own(dir));
}
