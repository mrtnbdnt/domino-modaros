//! Tells the user when a new version of Domino and Modaros is out, and installs it if they want.
//!
//! Each release has a small file `update.txt`: a signature, then the version, the size and the SHA-256 of
//! the setup program. The signing key is not on GitHub, so nobody who gets into the GitHub account can make
//! the programs install something else. Nothing about the user or their files is sent.

mod http;

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// Where releases are.
const RELEASES: &str = "https://github.com/mrtnbdnt/domino-modaros/releases";
/// The public half of the signing key.
const KEY: &str = "02e38be7a2d3b00733b81e17dec868f6c446734aa69a3bf5de9e1ab39f69d3b1";
const SETUP: &str = "Domino-Modaros-Setup.exe";
/// First line of the signed part. A signature made for anything else does not fit.
const HEAD: &str = "domino-modaros update 1";
/// No setup program is larger than this, in bytes.
const MOST: usize = 200 << 20;

/// The version of the setup this program came with. It is the version of the release.
pub fn current() -> &'static str {
    let t = include_str!("../../domino/installer/Cargo.toml");
    t.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).unwrap_or("0.0.0")
}

fn number(v: &str) -> Option<[u32; 3]> {
    let p: Vec<u32> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    p.try_into().ok()
}

fn is_newer(v: &str, than: &str) -> bool {
    number(v).zip(number(than)).is_some_and(|(a, b)| a > b)
}

fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != 2 * N || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v: Vec<u8> = (0..N).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect();
    v.try_into().ok()
}

/// What a release offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    size: usize,
    sha256: [u8; 32],
}

impl Offer {
    /// Reads `update.txt`: the signature in hex on the first line, and the signed text after it.
    fn read(b: &[u8], key: &str) -> Result<Offer, String> {
        let bad = || "the update information is not signed by the makers of this program".to_string();
        let text = std::str::from_utf8(b).map_err(|_| bad())?;
        let (sig, signed) = text.split_once('\n').ok_or_else(bad)?;
        let sig = Signature::from_bytes(&unhex(sig.trim()).ok_or_else(bad)?);
        let key = unhex(key).and_then(|k| VerifyingKey::from_bytes(&k).ok()).ok_or_else(bad)?;
        key.verify_strict(signed.as_bytes(), &sig).map_err(|_| bad())?;
        let mut lines = signed.lines();
        if lines.next() != Some(HEAD) {
            return Err(bad());
        }
        let mut field = |name: &str| lines.next().and_then(|l| l.strip_prefix(name)).map(|v| v.trim().to_string()).ok_or("the update information cannot be read");
        let (version, size, sha) = (field("version ")?, field("size ")?, field("sha256 ")?);
        number(&version).ok_or("the update information has no version")?;
        Ok(Offer { version, size: size.parse().map_err(|_| "the update information has no size")?, sha256: unhex(&sha).ok_or("the update information has no checksum")? })
    }

    fn fits(&self, setup: &[u8]) -> bool {
        setup.len() == self.size && Sha256::digest(setup)[..] == self.sha256
    }
}

fn look(base: &str, key: &str, than: &str) -> Result<Option<Offer>, String> {
    let b = http::get(&format!("{base}/latest/download/update.txt"), 4096, |_| true)?;
    Ok(Some(Offer::read(&b, key)?).filter(|o| is_newer(&o.version, than)))
}

/// Downloads the setup program, checks it and writes it to `dir`.
fn fetch(base: &str, o: &Offer, dir: &Path, mut step: impl FnMut(f32) -> bool) -> Result<PathBuf, String> {
    let b = http::get(&format!("{base}/download/v{}/{SETUP}", o.version), o.size.min(MOST), |n| step(n as f32 / o.size.max(1) as f32))?;
    if !o.fits(&b) {
        return Err("the download is damaged or not the original".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let to = dir.join(format!("Domino-Modaros-Setup-{}.exe", o.version));
    std::fs::write(&to, b).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(to)
}

/// For the example `look`: a real search and download, without running anything.
pub fn try_out() -> Result<(String, PathBuf, u64), String> {
    let o = look(RELEASES, KEY, "0.0.1")?.ok_or("nothing newer")?;
    let p = fetch(RELEASES, &o, &std::env::temp_dir().join("domino-modaros-look"), |_| true)?;
    let n = std::fs::metadata(&p).map_err(|e| e.to_string())?.len();
    Ok((o.version, p, n))
}

/// Checks `update.txt` against a setup program and returns the version, before a release goes out.
pub fn check(update: &[u8], setup: &[u8]) -> Result<String, String> {
    let o = Offer::read(update, KEY)?;
    if !o.fits(setup) {
        return Err("this is not the setup program that was signed".into());
    }
    if o.version != current() {
        return Err(format!("signed as {}, but the programs are {}", o.version, current()));
    }
    Ok(o.version)
}

fn download_dir() -> PathBuf {
    std::env::temp_dir().join("domino-modaros-update")
}

/// This file is there when the user does not want the programs to look for updates by themselves.
fn off_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Domino-Modaros").join("no-update-check"))
}

/// The setup program puts its uninstaller beside the programs. A portable copy has none.
fn is_installed() -> bool {
    std::env::current_exe().is_ok_and(|p| p.with_file_name("uninstall.exe").exists())
}

enum Said {
    Found(Result<Option<Offer>, String>),
    Part(f32),
    Here(Result<PathBuf, String>),
}

#[derive(Debug, PartialEq)]
enum State {
    Quiet,
    Looking { asked: bool },
    Latest,
    Offered(Offer),
    Loading(Offer, f32),
    /// Checked and on disk; it runs once the program has closed.
    Ready(Offer, PathBuf),
    Failed(String),
}

pub struct Updater {
    /// The program file the setup starts again, for example `modaros.exe`.
    exe: &'static str,
    state: State,
    said: Option<Receiver<Said>>,
    automatic: bool,
    /// Puts its texts in the language of the program.
    words: fn(&str) -> String,
}

impl Updater {
    /// Does nothing until it is asked to.
    pub fn new(exe: &'static str) -> Self {
        Updater { exe, state: State::Quiet, said: None, automatic: off_file().is_none_or(|f| !f.exists()), words: str::to_string }
    }

    /// Sends every text through `words` before it is shown.
    pub fn in_words(self, words: fn(&str) -> String) -> Self {
        Updater { words, ..self }
    }

    /// Looks for a new version at the start of the program, unless the user turned that off.
    pub fn start(&mut self, ctx: &egui::Context) {
        // What an earlier update left behind.
        let _ = std::fs::remove_dir_all(download_dir());
        if self.automatic {
            self.look(ctx, false);
        }
    }

    fn work(&mut self, ctx: &egui::Context, f: impl FnOnce(&dyn Fn(Said) -> bool) + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        self.said = Some(rx);
        std::thread::spawn(move || {
            f(&|s| {
                let heard = tx.send(s).is_ok();
                ctx.request_repaint();
                heard
            })
        });
    }

    fn look(&mut self, ctx: &egui::Context, asked: bool) {
        self.state = State::Looking { asked };
        self.work(ctx, |say| {
            say(Said::Found(look(RELEASES, KEY, current())));
        });
    }

    fn load(&mut self, ctx: &egui::Context, o: Offer) {
        self.state = State::Loading(o.clone(), 0.0);
        self.work(ctx, move |say| {
            let r = fetch(RELEASES, &o, &download_dir(), |f| say(Said::Part(f)));
            say(Said::Here(r));
        });
    }

    fn hear(&mut self) {
        while let Some(s) = self.said.as_ref().and_then(|r| r.try_recv().ok()) {
            let asked = self.state == State::Looking { asked: true };
            self.state = match (s, std::mem::replace(&mut self.state, State::Quiet)) {
                (Said::Found(Ok(Some(o))), _) => State::Offered(o),
                (Said::Found(Ok(None)), _) if asked => State::Latest,
                (Said::Found(Err(e)), _) if asked => State::Failed(e),
                // Without internet the program just goes on.
                (Said::Found(_), _) => State::Quiet,
                (Said::Part(f), State::Loading(o, _)) => State::Loading(o, f),
                (Said::Here(Ok(p)), State::Loading(o, _)) => State::Ready(o, p),
                (Said::Here(Err(e)), _) => State::Failed(e),
                (_, was) => was,
            };
        }
    }

    /// Shows what there is to say. Call it every frame.
    pub fn show(&mut self, ctx: &egui::Context) {
        self.hear();
        let words = self.words;
        if matches!(self.state, State::Quiet | State::Looking { asked: false }) {
            return;
        }
        enum Do { Nothing, Hide, Load(Offer), Page, Close }
        let mut act = Do::Nothing;
        let area = egui::Window::new(words("Update")).collapsible(false).resizable(false).anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0]);
        area.show(ctx, |ui| match &self.state {
            State::Quiet => {}
            State::Looking { .. } => {
                ui.label(words("Looking for a new version..."));
            }
            State::Latest => {
                ui.label(words(&format!("You have the newest version ({}).", current())));
                if ui.button(words("Close")).clicked() {
                    act = Do::Hide;
                }
            }
            State::Offered(o) => {
                ui.label(words(&format!("Version {} of Domino and Modaros is ready. You have {}.", o.version, current())));
                ui.horizontal(|ui| {
                    if is_installed() {
                        if ui.button(words("Update")).clicked() {
                            act = Do::Load(o.clone());
                        }
                    } else if ui.button(words("Open the download page")).clicked() {
                        act = Do::Page;
                    }
                    if ui.button(words("Later")).clicked() {
                        act = Do::Hide;
                    }
                });
            }
            State::Loading(o, f) => {
                ui.label(words(&format!("Downloading version {}. You can go on working.", o.version)));
                ui.add(egui::ProgressBar::new(*f).desired_width(280.0).show_percentage());
                if ui.button(words("Cancel")).clicked() {
                    act = Do::Hide;
                }
            }
            State::Ready(o, _) => {
                ui.label(words(&format!("Version {} is downloaded. It is installed when you close the program.\nYou are asked to save your work first.", o.version)));
                ui.horizontal(|ui| {
                    if ui.button(words("Close and update now")).clicked() {
                        act = Do::Close;
                    }
                    if ui.button(words("Not now")).clicked() {
                        act = Do::Hide;
                    }
                });
            }
            State::Failed(e) => {
                ui.label(words(&format!("The update did not work: {e}.\nNothing was changed.")));
                if ui.button(words("Close")).clicked() {
                    act = Do::Hide;
                }
            }
        });
        match act {
            Do::Nothing => {}
            Do::Hide => {
                self.state = State::Quiet;
                // The download notices that nobody listens and stops.
                self.said = None;
            }
            Do::Load(o) => self.load(ctx, o),
            Do::Page => {
                ctx.open_url(egui::OpenUrl::new_tab(format!("{RELEASES}/latest")));
                self.state = State::Quiet;
            }
            Do::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// The part of the About window about updates.
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        let words = self.words;
        ui.label(words(&format!("Release {}", current())));
        if ui.checkbox(&mut self.automatic, words("Look for updates when the program starts")).changed() {
            let done = off_file().ok_or_else(|| std::io::Error::other("no folder")).and_then(|f| {
                if self.automatic {
                    return std::fs::remove_file(f);
                }
                std::fs::create_dir_all(f.parent().unwrap_or(&f))?;
                std::fs::write(f, "")
            });
            if let Err(e) = done {
                self.automatic ^= true;
                self.state = State::Failed(format!("the choice could not be kept: {e}"));
            }
        }
        let busy = matches!(self.state, State::Looking { .. } | State::Loading(..) | State::Ready(..));
        if ui.add_enabled(!busy, egui::Button::new(words("Look for updates now"))).clicked() {
            self.look(ui.ctx(), true);
        }
    }

    /// Call this when the program has closed. Starts the setup if the user agreed to the update.
    pub fn finish(&mut self) {
        if let State::Ready(_, setup) = &self.state {
            let _ = std::process::Command::new(setup).args(["/update", self.exe]).spawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::io::{Read, Write};

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn signed(k: &SigningKey, text: &str) -> Vec<u8> {
        format!("{}\n{text}", hex(&k.sign(text.as_bytes()).to_bytes())).into_bytes()
    }
    fn text(version: &str, setup: &[u8]) -> String {
        format!("{HEAD}\nversion {version}\nsize {}\nsha256 {}\n", setup.len(), hex(&Sha256::digest(setup)))
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("0.5.0", "0.5.0") && !is_newer("0.4.9", "0.5.0") && !is_newer("new", "0.5.0"));
        assert!(number(current()).is_some_and(|v| v > [0, 0, 0]));
        assert!(unhex::<32>(KEY).is_some_and(|k| VerifyingKey::from_bytes(&k).is_ok()));
    }

    #[test]
    fn only_what_we_signed_is_believed() {
        let (ours, other) = (SigningKey::from_bytes(&[7; 32]), SigningKey::from_bytes(&[8; 32]));
        let key = hex(ours.verifying_key().as_bytes());
        let good = signed(&ours, &text("9.0.0", b"setup"));
        let o = Offer::read(&good, &key).unwrap();
        assert!(o.version == "9.0.0" && o.fits(b"setup") && !o.fits(b"setuq") && !o.fits(b"setup2"));
        assert!(Offer::read(&signed(&other, &text("9.0.0", b"setup")), &key).is_err());
        let changed = String::from_utf8(good.clone()).unwrap().replace("9.0.0", "9.0.1");
        assert!(Offer::read(changed.as_bytes(), &key).is_err());
        assert!(Offer::read(&signed(&ours, "something else"), &key).is_err());
        for n in 0..good.len() - 1 {
            assert!(Offer::read(&good[..n], &key).is_err(), "cut at {n}");
        }
    }

    /// Answers a few requests on this computer the way the releases page does.
    fn serve(files: Vec<(String, Vec<u8>)>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/r", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut b = [0; 4096];
                let n = s.read(&mut b).unwrap();
                let q = String::from_utf8_lossy(&b[..n]).into_owned();
                let want = q.split(' ').nth(1).unwrap_or("");
                let (code, body) = files.iter().find(|f| f.0 == want).map_or(("404 Not Found", &[][..]), |f| ("200 OK", &f.1[..]));
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = s.write_all(body);
            }
        });
        at
    }

    #[test]
    fn finds_and_downloads_a_new_version() {
        let k = SigningKey::from_bytes(&[7; 32]);
        let key = hex(k.verifying_key().as_bytes());
        let setup = vec![5u8; 300_000];
        let at = serve(vec![
            ("/r/latest/download/update.txt".into(), signed(&k, &text("9.0.0", &setup))),
            (format!("/r/download/v9.0.0/{SETUP}"), setup.clone()),
        ]);
        assert_eq!(look(&at, &key, "9.0.0"), Ok(None));
        let o = look(&at, &key, "8.9.0").unwrap().unwrap();
        let dir = std::env::temp_dir().join(format!("updater-test-{}", std::process::id()));
        let mut parts = Vec::new();
        let f = fetch(&at, &o, &dir, |p| { parts.push(p); true }).unwrap();
        assert!(std::fs::read(&f).unwrap() == setup && parts.last() == Some(&1.0));
        std::fs::remove_file(&f).unwrap();
        assert_eq!(fetch(&at, &o, &dir, |_| false), Err("stopped".into()));
        // A different file under the same name is not kept.
        let mut wrong = setup.clone();
        wrong[7] = 6;
        let bad = serve(vec![(format!("/r/download/v9.0.0/{SETUP}"), wrong)]);
        assert!(fetch(&bad, &o, &dir, |_| true).unwrap_err().contains("not the original") && !f.exists());
        assert!(look(&bad, &key, "8.9.0").unwrap_err().contains("404"));
        assert!(http::get("http://example.com/x", 9, |_| true).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
