//! The language on the screen. The program itself speaks English; every text goes through `tr` when it is
//! drawn, so the language can change at any moment. The words are in `assets/bahasa.txt`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    English,
    Bahasa,
}

static BAHASA: AtomicBool = AtomicBool::new(false);

pub fn now() -> Lang {
    if BAHASA.load(Relaxed) { Lang::Bahasa } else { Lang::English }
}

pub fn set(l: Lang) {
    BAHASA.store(l == Lang::Bahasa, Relaxed);
}

/// A gap in a text.
#[derive(Clone, Copy, PartialEq)]
enum Gap {
    /// `{}`: a name or a number.
    Plain,
    /// `{*}`: words that are translated too.
    Words,
}

struct Template {
    /// The fixed parts in English; there is one gap between each two.
    parts: Vec<String>,
    gaps: Vec<Gap>,
    to: String,
}

/// A list of words. Domino has its own, in the same format.
pub struct Words {
    whole: HashMap<String, String>,
    /// The ones with the most fixed text first.
    templates: Vec<Template>,
}

fn split(t: &str) -> (Vec<String>, Vec<Gap>) {
    let (mut parts, mut gaps, mut rest) = (Vec::new(), Vec::new(), t);
    while let Some(i) = rest.find('{') {
        let (gap, skip) = if rest[i..].starts_with("{*}") { (Gap::Words, 3) } else { (Gap::Plain, 2) };
        parts.push(rest[..i].to_string());
        gaps.push(gap);
        rest = &rest[i + skip..];
    }
    parts.push(rest.to_string());
    (parts, gaps)
}

impl Words {
    pub fn read(text: &str) -> Words {
        read(text)
    }

    /// The text in Bahasa Indonesia, or `None` when it is not in the list.
    pub fn bahasa(&self, text: &str) -> Option<String> {
        if let Some(t) = self.whole.get(text) {
            return Some(t.clone());
        }
        self.templates.iter().find_map(|t| {
            let found = fits(t, text)?;
            let (parts, gaps) = split(&t.to);
            // Gaps of each kind are filled in order.
            let mut plain = t.gaps.iter().zip(&found).filter(|g| *g.0 == Gap::Plain).map(|g| g.1.to_string());
            let mut wordy = t.gaps.iter().zip(&found).filter(|g| *g.0 == Gap::Words).map(|g| self.bahasa(g.1).or_else(|| bahasa(g.1)).unwrap_or_else(|| g.1.to_string()));
            let mut out = parts[0].clone();
            for (g, p) in gaps.iter().zip(&parts[1..]) {
                out += &if *g == Gap::Plain { plain.next()? } else { wordy.next()? };
                out += p;
            }
            Some(out)
        })
    }

    /// The lines of the list that have something wrong, for the tests.
    pub fn faults(&self) -> Vec<String> {
        let count = |g: &[Gap], k| g.iter().filter(|x| **x == k).count();
        let bad = |t: &&Template| {
            let to = split(&t.to).1;
            count(&to, Gap::Plain) != count(&t.gaps, Gap::Plain) || count(&to, Gap::Words) != count(&t.gaps, Gap::Words)
        };
        self.templates.iter().filter(bad).map(|t| t.to.clone()).collect()
    }
}

fn read(text: &str) -> Words {
    let mut w = Words { whole: HashMap::new(), templates: Vec::new() };
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("# ") && *l != "#") {
        let (en, to) = l.split_once(" = ").unwrap_or((l, l));
        let (en, to) = (en.replace("\\n", "\n"), to.replace("\\n", "\n"));
        if en.contains("{}") || en.contains("{*}") {
            let (parts, gaps) = split(&en);
            w.templates.push(Template { parts, gaps, to });
        } else {
            w.whole.insert(en, to);
        }
    }
    w.templates.sort_by_key(|t| std::cmp::Reverse(t.parts.iter().map(String::len).sum::<usize>()));
    w
}

fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| read(include_str!("../assets/bahasa.txt")))
}

/// What stands in the gaps when the text fits.
fn fits<'a>(t: &Template, text: &'a str) -> Option<Vec<&'a str>> {
    let last = &t.parts[t.parts.len() - 1];
    let mut rest = text.strip_prefix(t.parts[0].as_str())?.strip_suffix(last.as_str())?;
    let mut out = Vec::new();
    for p in &t.parts[1..t.parts.len() - 1] {
        let i = rest.find(p.as_str())?;
        out.push(&rest[..i]);
        rest = &rest[i + p.len()..];
    }
    out.push(rest);
    out.iter().all(|g| !g.is_empty()).then_some(out)
}

/// The text in Bahasa Indonesia, or `None` when it is not in Modaros's list.
pub fn bahasa(text: &str) -> Option<String> {
    words().bahasa(text)
}

/// The text in the language on the screen. What is not in the list stays English.
pub fn tr(text: &str) -> String {
    match now() {
        Lang::English => text.to_string(),
        Lang::Bahasa => bahasa(text).unwrap_or_else(|| text.to_string()),
    }
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Modaros").join("language"))
}

/// Takes up the language that was chosen last time, in Modaros or in Domino.
pub fn load() {
    if file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| t.trim() == "id") {
        set(Lang::Bahasa);
    }
}

/// Keeps the choice for next time.
pub fn keep() -> Result<(), String> {
    let f = file().ok_or("no folder")?;
    let text = if now() == Lang::Bahasa { "id" } else { "en" };
    std::fs::create_dir_all(f.parent().unwrap_or(&f)).and_then(|()| std::fs::write(&f, text)).map_err(|e| e.to_string())
}

/// The faults of Modaros's list, for the tests.
pub fn faults() -> Vec<String> {
    words().faults()
}
