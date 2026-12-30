//! The language on the screen. Domino speaks English inside; every text goes through `tr` when it is drawn.
//! The choice is shared with Modaros. The words are in `assets/bahasa.txt`.

use modaros::lang::{self, Lang, Words};
use std::sync::OnceLock;

fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| Words::read(include_str!("../assets/bahasa.txt")))
}

fn bahasa(text: &str) -> Option<String> {
    words().bahasa(text).or_else(|| lang::bahasa(text))
}

/// The text in the language on the screen. A key behind two spaces, as in `Undo  Ctrl+Z`, stays as it is. What is
/// not in the list stays English.
pub fn tr(text: &str) -> String {
    if lang::now() == Lang::English {
        return text.to_string();
    }
    if let Some(t) = bahasa(text) {
        return t;
    }
    // The words behind a number, such as " mm long".
    if let Some(t) = text.strip_prefix(' ').and_then(bahasa) {
        return format!(" {t}");
    }
    match text.split_once("  ") {
        Some((t, key)) => format!("{}  {key}", bahasa(t).unwrap_or_else(|| t.to_string())),
        None => text.to_string(),
    }
}

/// The same for a text of more lines.
pub fn tr_lines(text: &str) -> String {
    text.lines().map(tr).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_no_faults() {
        assert!(words().faults().is_empty(), "{:?}", words().faults());
    }

    /// Whatever the program can say must be in the list. Names of files, formats and settings are not said.
    #[test]
    fn every_text_is_in_the_list() {
        // Parts of longer texts; the whole texts are in the list.
        const PARTS: &[&str] = &[" (R)", " (was ", " M", " Not in that size: ", " copies are wider than", "{what}: {} placed", "{msg} {back} pieces"];
        const NOT_SAID: &[&str] = &["domino.exe", "mdro", "mdl", "dxf", "DXF", "dfm", "plx", "PLX", "plt", "png", "jpg", "jpeg", "bmp", "txt", "aama", "CARGO_PKG_VERSION", "DXF-AAMA", "✂ Domino", "marker", " s"];
        let source = include_str!("app.rs").replace("\r\n", "\n");
        let source = source.split("#[cfg(test)]").next().unwrap();
        let mut missing = Vec::new();
        for l in source.lines().map(str::trim).filter(|l| !l.starts_with("//")) {
            let l = l.replace("\\\"", "'");
            // Names for the toolkit, not for people.
            if ["Grid::new(", "from_id_salt(", "id_salt(", "Panel::", "Id::new(", "load_texture(", "dir.join(", "file_name(", "self.export(", "with_file_name(", "starts_with(", "ends_with("].iter().any(|k| l.contains(k)) && !l.contains("ui.label(") {
                continue;
            }
            for text in l.split('"').skip(1).step_by(2) {
                if NOT_SAID.contains(&text) || PARTS.iter().any(|p| text.contains(p)) || !text.contains(|c: char| c.is_ascii_alphabetic()) {
                    continue;
                }
                let mut out = String::new();
                let mut left = text;
                while let Some(a) = left.find('{') {
                    out += &left[..a];
                    out += "Qx7";
                    left = left[a..].split_once('}').map_or("", |r| r.1);
                }
                out += left;
                let out = out.replace("\\n", "\n");
                let known = bahasa(out.trim_start()).is_some() || out.split_once("  ").is_some_and(|(t, _)| bahasa(t).is_some());
                // Units and file names around a gap say nothing by themselves.
                let bare = out.replace("Qx7", "");
                let bare = bare.trim_matches(|c: char| !c.is_ascii_alphabetic());
                if !known && !["", "mm", "cm", "m", "x mm, y mm", "x mm, y  mm", "aama_pieces", "pieces"].contains(&bare) {
                    missing.push(out);
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{} missing:\n{}", missing.len(), missing.join("\n"));
    }

    #[test]
    fn keys_stay_and_names_stay() {
        lang::set(Lang::Bahasa);
        let got = [tr("Undo  Ctrl+Z"), tr("Placed Save 38."), tr("Open failed: Not a Domino marker file: x"), tr("something new")];
        lang::set(Lang::English);
        assert_eq!(got, ["Batalkan  Ctrl+Z", "Save 38 ditaruh.", "Gagal membuka: Bukan berkas marker Domino: x", "something new"]);
        assert_eq!(tr("Undo  Ctrl+Z"), "Undo  Ctrl+Z");
    }
}
