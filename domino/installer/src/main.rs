//! Setup for Domino-Marker Making and Modaros, in one program: installs both for the current Windows user (no admin rights needed).
//!
//! A setup window in the app's glass look walks through: welcome → options (folder, shortcuts,
//! file types) → progress → finish (start the app). Run from the installed folder, or with
//! `/uninstall`, it removes the app the same way.
//!
//! - Program files: %LOCALAPPDATA%\Programs\Domino-Marker Making (or the folder chosen)
//! - Start menu and desktop shortcuts, read-mes and a sample pattern
//! - .dfm markers open with Domino, which is offered in "Open with" for .dxf, .plx, .mdl and .mdro
//! - .mdro patterns open with Modaros, which is offered in "Open with" for .mdl and .dxf
//! - Updates an earlier Domino-only install in place
//! - Listed in Settings → Apps, with an uninstaller
//! - Removes the earlier install made under the old name "Domino Fashion"
//!
//! Switches: `/update modaros.exe` updates with the choices of the last install and starts that program
//! again; `/S` silent, `/uninstall` remove (both together for a silent removal). A silent run
//! that fails exits with code 1 and writes the reason to %TEMP%\domino-setup.log.
//! If the setup window cannot open (no OpenGL), it falls back to simple message boxes.

#![windows_subsystem = "windows"]

#[allow(dead_code)]
#[path = "../../src/icon.rs"]
mod icon;
#[allow(dead_code)]
#[path = "../../../modaros/src/icon.rs"]
mod modaros_icon;
#[allow(dead_code)]
#[path = "../../src/theme.rs"]
mod theme;

use eframe::egui::{self, Align, Color32, Layout, RichText, Vec2};
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;

/// One of the programs this setup installs.
struct Program {
    name: &'static str,
    version: &'static str,
    exe: &'static str,
    ico: &'static str,
    bytes: &'static [u8],
    icon: fn(&[usize]) -> Vec<u8>,
    about: &'static str,
    prog_id: &'static str,
    /// The program's own file type and what Explorer calls it.
    own: (&'static str, &'static str),
    /// Other file types it is offered for in "Open with".
    others: &'static [&'static str],
}

static PROGRAMS: [Program; 2] = [
    Program {
        name: "Domino-Marker Making",
        version: env!("DOMINO_VERSION"),
        exe: "domino.exe",
        ico: "domino.ico",
        bytes: include_bytes!("../../target/release/domino.exe"),
        icon: icon::ico,
        about: "Marker making for garment cutting rooms",
        prog_id: "DominoMarkerMaking.Marker",
        own: (".dfm", "Domino-Marker Making marker"),
        others: &[".dxf", ".plx", ".mdl", ".mdro"],
    },
    Program {
        name: "Modaros",
        version: env!("MODAROS_VERSION"),
        exe: "modaros.exe",
        ico: "modaros.ico",
        bytes: include_bytes!("../../../modaros/target/release/modaros.exe"),
        icon: modaros_icon::ico,
        about: "Pattern making for garments",
        prog_id: "Modaros.Pattern",
        own: (".mdro", "Modaros pattern"),
        others: &[".mdl", ".dxf"],
    },
];

/// Files that come along with the programs.
static EXTRAS: [(&str, &[u8]); 3] = [
    ("README.md", include_bytes!("../../README.md")),
    ("README - Modaros.md", include_bytes!("../../../modaros/README.md")),
    ("Sample - demo shirt (DXF-AAMA).dxf", include_bytes!("../../samples/demo-shirt-aama.dxf")),
];

/// Name in the setup window and in Settings > Apps.
const NAME: &str = "Domino and Modaros";
/// The program folder. It keeps Domino's name, so an earlier install is updated where it is.
const FOLDER: &str = "Domino-Marker Making";
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(not(test))]
const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\DominoMarkerMaking";
#[cfg(not(test))]
const CLASSES: &str = r"HKCU\Software\Classes";
// The tests install for real, but into a registry key of their own.
#[cfg(test)]
const UNINSTALL_KEY: &str = r"HKCU\Software\DominoSetupTest\Uninstall\DominoMarkerMaking";
#[cfg(test)]
const CLASSES: &str = r"HKCU\Software\DominoSetupTest\Classes";

fn megabytes() -> f64 {
    let n: usize = PROGRAMS.iter().map(|p| p.bytes.len()).chain(EXTRAS.iter().map(|e| e.1.len())).sum();
    n as f64 / 1_048_576.0
}

/// The same app was installed as "Domino Fashion" up to version 0.1.0.
const OLD_NAME: &str = "Domino Fashion";
const OLD_PROG_ID: &str = "DominoFashion.Marker";
#[cfg(not(test))]
const OLD_UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\DominoFashion";
#[cfg(test)]
const OLD_UNINSTALL_KEY: &str = r"HKCU\Software\DominoSetupTest\Uninstall\DominoFashion";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(event: i32, flags: u32, a: *const c_void, b: *const c_void);
}

const MB_YESNO: u32 = 0x04;
const MB_ICONERROR: u32 = 0x10;
const MB_ICONQUESTION: u32 = 0x20;
const MB_ICONINFORMATION: u32 = 0x40;
const IDYES: i32 = 6;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn message(text: &str, kind: u32) -> i32 {
    let (t, c) = (wide(text), wide(&format!("{NAME} setup")));
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), kind) }
}

fn programs_dir(name: &str) -> Result<PathBuf, String> {
    #[cfg(test)]
    return Ok(tests::root().join("Programs").join(name));
    #[cfg(not(test))]
    user_programs_dir(name)
}

#[cfg_attr(test, allow(dead_code))]
fn user_programs_dir(name: &str) -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base).join("Programs").join(name))
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd).args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| format!("{cmd}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{cmd} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn reg_set(key: &str, name: Option<&str>, kind: &str, data: &str) -> Result<(), String> {
    let mut args = vec!["add", key];
    match name {
        Some(n) => args.extend(["/v", n]),
        None => args.push("/ve"),
    }
    args.extend(["/t", kind, "/d", data, "/f"]);
    run("reg.exe", &args).map(|_| ())
}

fn reg_get(key: &str, name: &str) -> Option<String> {
    let out = run("reg.exe", &["query", key, "/v", name]).ok()?;
    let line = out.lines().find(|l| l.trim_start().starts_with(name))?;
    let rest = line.trim_start()[name.len()..].trim_start();
    let value = rest.split_once("    ").map(|(_, v)| v).unwrap_or("").trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn reg_delete(key: &str, value: Option<&str>) {
    let mut args = vec!["delete", key];
    if let Some(v) = value {
        args.extend(["/v", v]);
    }
    args.push("/f");
    let _ = run("reg.exe", &args);
}

/// Runs a PowerShell snippet (used for shortcuts, which need the WScript.Shell COM object).
fn powershell(script: &str) -> Result<(), String> {
    run("powershell.exe", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).map(|_| ())
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "''"))
}

/// The Start menu and desktop folders, as PowerShell expressions.
fn shortcut_folders() -> [String; 2] {
    #[cfg(test)]
    return ["Start menu", "Desktop"].map(|f| ps_quote(&tests::root().join(f)));
    #[cfg(not(test))]
    ["Programs", "Desktop"].map(|f| format!("[Environment]::GetFolderPath('{f}')"))
}

/// Removes both shortcuts called `name`.
fn remove_shortcuts(name: &str) -> Result<(), String> {
    let list = shortcut_folders().join(", ");
    let lnk = format!("{name}.lnk").replace('\'', "''");
    // Test-Path first: a failed Remove-Item makes powershell.exe exit 1 even when silenced.
    powershell(&format!("foreach ($f in @({list})) {{ $p = Join-Path $f '{lnk}'; if (Test-Path -LiteralPath $p) {{ Remove-Item -LiteralPath $p }} }}; exit 0"))
}

/// Creates the shortcuts asked for.
fn add_shortcuts(p: &Program, dir: &Path, start_menu: bool, desktop: bool) -> Result<(), String> {
    let [menu, desk] = shortcut_folders();
    let folders: Vec<String> = [(start_menu, menu), (desktop, desk)].into_iter().filter(|f| f.0).map(|f| f.1).collect();
    if folders.is_empty() {
        return Ok(());
    }
    let (exe, ico, wd) = (ps_quote(&dir.join(p.exe)), ps_quote(&dir.join(p.ico)), ps_quote(dir));
    powershell(&format!(
        "$s = New-Object -ComObject WScript.Shell; \
         foreach ($f in @({})) {{ \
           $l = $s.CreateShortcut((Join-Path $f '{}.lnk')); $l.TargetPath = {exe}; $l.WorkingDirectory = {wd}; \
           $l.IconLocation = {ico} + ',0'; $l.Description = '{}'; $l.Save() }}",
        folders.join(", "),
        p.name,
        p.about
    ))
}

/// Whether files of type `ext` open with `prog_id`.
fn opens_with(ext: &str, prog_id: &str) -> bool {
    run("reg.exe", &["query", &format!(r"{CLASSES}\{ext}"), "/ve"]).is_ok_and(|o| o.contains(prog_id))
}

/// Removes a program's file types.
fn unregister(prog_id: &str, own: &str, others: &[&str]) {
    // Only when the file type still opens with this program.
    if opens_with(own, prog_id) {
        reg_delete(&format!(r"{CLASSES}\{own}"), None);
    }
    reg_delete(&format!(r"{CLASSES}\{prog_id}"), None);
    for ext in others {
        reg_delete(&format!(r"{CLASSES}\{ext}\OpenWithProgids"), Some(prog_id));
    }
}

/// Whether a program file is in use, so that it can be neither replaced nor removed.
fn in_use(p: &Path) -> bool {
    p.exists() && std::fs::OpenOptions::new().write(true).open(p).is_err()
}

/// Removes an install made under the old name. Returns a note if its program could not be deleted.
fn remove_old_install() -> Option<String> {
    let dir = programs_dir(OLD_NAME).ok()?;
    let had_key = run("reg.exe", &["query", OLD_UNINSTALL_KEY]).is_ok();
    if !had_key && !dir.exists() {
        return None;
    }
    let _ = remove_shortcuts(OLD_NAME);
    unregister(OLD_PROG_ID, ".dfm", &[".dxf", ".plx"]);
    reg_delete(OLD_UNINSTALL_KEY, None);
    let stuck = ["domino.exe", "domino.ico", "uninstall.exe"].iter().map(|f| dir.join(f)).filter(|p| p.exists() && std::fs::remove_file(p).is_err()).count();
    if stuck > 0 {
        return Some(format!("The old \"{OLD_NAME}\" program is still open, so its folder was left behind:\n{}\nClose it and delete that folder by hand.", dir.display()));
    }
    let _ = std::fs::remove_dir(&dir);
    None
}

fn refresh_shell() {
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
}

/// The version and folder of an existing install, if any.
fn installed() -> Option<(String, PathBuf)> {
    let version = reg_get(UNINSTALL_KEY, "DisplayVersion")?;
    let dir = reg_get(UNINSTALL_KEY, "InstallLocation").map(PathBuf::from).or_else(|| programs_dir(FOLDER).ok())?;
    Some((version, dir))
}

// ---------- the work ----------

#[derive(Clone, Debug)]
struct Options {
    dir: PathBuf,
    start_menu: bool,
    desktop: bool,
    open_own: bool,
    open_with: bool,
}

impl Options {
    fn defaults() -> Result<Options, String> {
        let dir = installed().map(|(_, d)| d).map_or_else(|| programs_dir(FOLDER), Ok)?;
        Ok(Options { dir, start_menu: true, desktop: true, open_own: true, open_with: true })
    }
}

impl Options {
    /// The choices of the last install, so that an update does not bring back what the user removed.
    fn as_installed() -> Result<Options, String> {
        let there = |folder: &str| {
            let names = PROGRAMS.iter().map(|p| format!("'{}.lnk'", p.name)).collect::<Vec<_>>().join(", ");
            let ask = format!("foreach ($n in @({names})) {{ if (Test-Path -LiteralPath (Join-Path ({folder}) $n)) {{ 'yes' }} }}; exit 0");
            // When Windows gives no answer the shortcut is made.
            run("powershell.exe", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &ask]).map_or(true, |o| o.contains("yes"))
        };
        let [menu, desk] = shortcut_folders();
        let offered = |p: &Program| p.others.iter().any(|e| run("reg.exe", &["query", &format!(r"{CLASSES}\{e}\OpenWithProgids"), "/v", p.prog_id]).is_ok());
        Ok(Options {
            start_menu: there(&menu),
            desktop: there(&desk),
            open_own: PROGRAMS.iter().any(|p| opens_with(p.own.0, p.prog_id)),
            open_with: PROGRAMS.iter().any(offered),
            ..Options::defaults()?
        })
    }
}

/// How far the work is when the first file is written.
const BEGUN: f32 = 0.05;

/// Waits until the programs are closed. Nothing has been changed yet at this point.
fn wait_until_closed(dir: &Path, longest: std::time::Duration, step: &mut dyn FnMut(f32, &str)) {
    let from = std::time::Instant::now();
    while let Some(p) = PROGRAMS.iter().find(|p| in_use(&dir.join(p.exe))) {
        if from.elapsed() > longest {
            return; // the install itself says which program is open
        }
        step(0.0, &format!("Waiting for {}. Save your work there and close it.", p.name));
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// Installs. `step` gets (fraction done, what is happening). Returns a note for the user, if any.
fn do_install(o: &Options, step: &mut dyn FnMut(f32, &str)) -> Result<Option<String>, String> {
    let dir = &o.dir;
    step(BEGUN, "Creating the program folder");
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;

    step(0.15, "Copying the programs");
    // Re-running the same setup while a program is open is fine: identical files are left alone.
    let changed: Vec<&Program> = PROGRAMS.iter().filter(|p| !std::fs::read(dir.join(p.exe)).is_ok_and(|old| old == p.bytes)).collect();
    // Checked before anything is written, so an update is never half done.
    if let Some(p) = changed.iter().find(|p| in_use(&dir.join(p.exe))) {
        return Err(format!("{} is open. Close it and run setup again.", p.name));
    }
    for p in changed {
        let exe = dir.join(p.exe);
        std::fs::write(&exe, p.bytes).map_err(|e| format!("Cannot write {}: {e}", exe.display()))?;
    }
    for p in &PROGRAMS {
        std::fs::write(dir.join(p.ico), (p.icon)(&[16, 24, 32, 48, 64, 128, 256])).map_err(|e| e.to_string())?;
    }
    step(0.35, "Adding the read-mes and a sample pattern");
    for (name, bytes) in &EXTRAS {
        std::fs::write(dir.join(name), bytes).map_err(|e| e.to_string())?;
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninstaller = dir.join("uninstall.exe");
    if me != uninstaller {
        std::fs::copy(&me, &uninstaller).map_err(|e| format!("Cannot write {}: {e}", uninstaller.display()))?;
    }

    step(0.45, "Removing the old \"Domino Fashion\" install, if any");
    let note = remove_old_install();

    step(0.55, "Creating shortcuts");
    for p in &PROGRAMS {
        remove_shortcuts(p.name)?; // clear old ones, then add the ones asked for
        add_shortcuts(p, dir, o.start_menu, o.desktop)?;
    }

    step(0.70, "Registering file types");
    for p in &PROGRAMS {
        let (id, (own, kind)) = (p.prog_id, p.own);
        reg_set(&format!(r"{CLASSES}\{id}"), None, "REG_SZ", kind)?;
        reg_set(&format!(r"{CLASSES}\{id}\DefaultIcon"), None, "REG_SZ", &dir.join(p.ico).display().to_string())?;
        reg_set(&format!(r"{CLASSES}\{id}\shell\open\command"), None, "REG_SZ", &format!("\"{}\" \"%1\"", dir.join(p.exe).display()))?;
        if o.open_own {
            reg_set(&format!(r"{CLASSES}\{own}"), None, "REG_SZ", id)?;
        } else if opens_with(own, id) {
            reg_delete(&format!(r"{CLASSES}\{own}"), None);
        }
        for ext in p.others {
            let key = format!(r"{CLASSES}\{ext}\OpenWithProgids");
            if o.open_with {
                reg_set(&key, Some(id), "REG_SZ", "")?;
            } else {
                reg_delete(&key, Some(id));
            }
        }
    }

    step(0.85, "Adding it to Settings > Apps");
    let un = format!("\"{}\" /uninstall", uninstaller.display());
    reg_set(UNINSTALL_KEY, Some("DisplayName"), "REG_SZ", NAME)?;
    reg_set(UNINSTALL_KEY, Some("DisplayVersion"), "REG_SZ", VERSION)?;
    reg_set(UNINSTALL_KEY, Some("Publisher"), "REG_SZ", "@mrtnbdnt")?;
    reg_set(UNINSTALL_KEY, Some("DisplayIcon"), "REG_SZ", &dir.join(PROGRAMS[0].ico).display().to_string())?;
    reg_set(UNINSTALL_KEY, Some("InstallLocation"), "REG_SZ", &dir.display().to_string())?;
    reg_set(UNINSTALL_KEY, Some("UninstallString"), "REG_SZ", &un)?;
    reg_set(UNINSTALL_KEY, Some("QuietUninstallString"), "REG_SZ", &format!("{un} /S"))?;
    reg_set(UNINSTALL_KEY, Some("NoModify"), "REG_DWORD", "1")?;
    reg_set(UNINSTALL_KEY, Some("NoRepair"), "REG_DWORD", "1")?;
    reg_set(UNINSTALL_KEY, Some("EstimatedSize"), "REG_DWORD", &((megabytes() * 1024.0) as u64).to_string())?;
    refresh_shell();
    step(1.0, "Done");
    Ok(note)
}

/// The folder to remove: where this uninstaller sits if the app is beside it, else the registered one.
fn removal_dir() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(d) = me.parent().filter(|d| PROGRAMS.iter().any(|p| d.join(p.exe).exists())) {
        return Ok(d.to_path_buf());
    }
    installed().map(|(_, d)| d).map_or_else(|| programs_dir(FOLDER), Ok)
}

fn do_uninstall(dir: &Path, step: &mut dyn FnMut(f32, &str)) -> Result<(), String> {
    step(0.1, "Removing the program");
    if let Some(p) = PROGRAMS.iter().find(|p| in_use(&dir.join(p.exe))) {
        return Err(format!("{} is open. Close it and try again.", p.name));
    }
    for p in &PROGRAMS {
        let exe = dir.join(p.exe);
        if exe.exists() {
            std::fs::remove_file(&exe).map_err(|e| format!("Cannot remove {}: {e}", exe.display()))?;
        }
    }
    step(0.4, "Removing shortcuts");
    for p in &PROGRAMS {
        let _ = remove_shortcuts(p.name);
    }
    step(0.6, "Removing file types and the Apps entry");
    for p in &PROGRAMS {
        unregister(p.prog_id, p.own.0, p.others);
    }
    reg_delete(UNINSTALL_KEY, None);
    refresh_shell();
    step(0.8, "Removing the program folder");
    for f in PROGRAMS.iter().map(|p| p.ico).chain(EXTRAS.iter().map(|e| e.0)) {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me.parent() == Some(dir) {
        // A running exe cannot delete itself: main() removes it and the folder once this window closes.
        let _ = SELF_DELETE.set(dir.to_path_buf());
    } else {
        let _ = std::fs::remove_file(dir.join("uninstall.exe"));
        let _ = std::fs::remove_dir(dir);
    }
    step(1.0, "Done");
    Ok(())
}

/// The program folder to delete after this (uninstaller) process exits.
static SELF_DELETE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Starts a hidden cmd.exe that keeps trying (about 20 s) to remove the uninstaller once we have
/// exited, and then the folder if nothing else is in it. Files the user put there stay.
fn schedule_self_delete() {
    let Some(dir) = SELF_DELETE.get() else { return };
    let _ = Command::new("cmd.exe").raw_arg(self_delete_command(dir)).creation_flags(CREATE_NO_WINDOW).spawn();
}

/// cmd.exe needs this line verbatim (it does not understand \" escapes).
fn self_delete_command(dir: &Path) -> String {
    let d = dir.display();
    format!("/c \"for /l %i in (1,1,20) do (ping -n 2 127.0.0.1 >nul & del /q \"{d}\\uninstall.exe\" 2>nul & if not exist \"{d}\\uninstall.exe\" (rmdir \"{d}\" 2>nul & exit))\"")
}

// ---------- the setup window ----------

#[derive(Clone, Debug, PartialEq)]
enum Page {
    Welcome,
    Options,
    Working,
    Finished,
    Failed(String),
    ConfirmRemove,
    Removed,
}

enum Msg {
    Step(f32, String),
    Installed(Result<Option<String>, String>),
    Removed(Result<(), String>),
}

struct Setup {
    page: Page,
    opts: Options,
    existing: Option<(String, PathBuf)>,
    removing: bool,
    rx: Option<mpsc::Receiver<Msg>>,
    progress: f32,
    doing: String,
    note: Option<String>,
    /// Which programs to start at the end.
    launch: [bool; 2],
    /// Updating, asked for by this program.
    update: Option<&'static Program>,
    logo: Option<egui::TextureHandle>,
}

impl Setup {
    fn new(removing: bool, update: Option<&'static Program>) -> Result<Setup, String> {
        let opts = if update.is_some() {
            Options::as_installed()?
        } else if removing { Options { dir: removal_dir()?, ..Options::defaults()? } } else { Options::defaults()? };
        Ok(Setup {
            page: if removing { Page::ConfirmRemove } else { Page::Welcome },
            opts,
            existing: installed(),
            removing,
            rx: None,
            progress: 0.0,
            doing: String::new(),
            note: None,
            launch: [true, false],
            update,
            logo: None,
        })
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let opts = self.opts.clone();
        let (removing, updating) = (self.removing, self.update.is_some());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut step = |f: f32, s: &str| {
                let _ = tx.send(Msg::Step(f, s.to_string()));
                ctx.request_repaint();
            };
            if updating {
                wait_until_closed(&opts.dir, std::time::Duration::from_secs(600), &mut step);
            }
            let msg = if removing { Msg::Removed(do_uninstall(&opts.dir, &mut step)) } else { Msg::Installed(do_install(&opts, &mut step)) };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.progress = 0.0;
        self.doing = if removing { "Starting removal".into() } else { "Starting".into() };
        self.page = Page::Working;
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Step(f, s) => {
                    self.progress = f;
                    self.doing = s;
                }
                Msg::Installed(r) => {
                    self.page = match r {
                        Ok(note) => {
                            self.note = note;
                            Page::Finished
                        }
                        Err(e) => Page::Failed(e),
                    };
                }
                Msg::Removed(r) => {
                    self.page = match r {
                        Ok(()) => Page::Removed,
                        Err(e) => Page::Failed(e),
                    };
                }
            }
        }
        if !matches!(self.page, Page::Working) {
            self.rx = None;
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let logo = self.logo.get_or_insert_with(|| {
            let n = 128;
            let img = egui::ColorImage::from_rgba_unmultiplied([n, n], &icon::rgba(n));
            ui.ctx().load_texture("logo", img, egui::TextureOptions::LINEAR)
        });
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((logo.id(), Vec2::splat(64.0))));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(NAME).size(24.0).strong().color(theme::TEXT));
                let sub = if self.removing { "Uninstall".to_string() } else { format!("Setup  -  version {VERSION}") };
                ui.label(RichText::new(sub).size(14.0).color(theme::ACCENT));
                ui.label(RichText::new("Created by @mrtnbdnt").size(12.0).color(theme::TEXT_DIM));
            });
        });
    }

    fn body(&mut self, ui: &mut egui::Ui) {
        let dim = |s: &str| RichText::new(s).color(theme::TEXT_DIM);
        match self.page.clone() {
            Page::Welcome => {
                ui.label(RichText::new("Welcome").size(18.0).strong());
                ui.add_space(4.0);
                ui.label("Pattern making and marker making for garments, installed together.");
                ui.add_space(6.0);
                for line in [
                    "Domino-Marker Making: automatic and hand placement, plots, and Diamino orders (.PLX)",
                    "Modaros: pattern making with the Modaris layout. Opens models, edits points and grading",
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("+").color(theme::ACCENT).strong());
                        ui.label(line);
                    });
                }
                ui.add_space(10.0);
                match &self.existing {
                    Some((v, d)) if v == VERSION => {
                        ui.label(dim(&format!("Version {v} is already installed in {}. Setup will install it again.", d.display())));
                    }
                    Some((v, d)) => {
                        ui.label(dim(&format!("Version {v} is installed in {}. Setup will update it to {VERSION}; your files are not touched.", d.display())));
                    }
                    None => {
                        ui.label(dim("Installs for this Windows user only. No administrator rights are needed."));
                    }
                }
            }
            Page::Options => {
                ui.label(RichText::new("Options").size(18.0).strong());
                ui.add_space(6.0);
                ui.label("Install folder");
                ui.horizontal(|ui| {
                    let mut s = self.opts.dir.display().to_string();
                    let w = ui.available_width() - 90.0;
                    if ui.add(egui::TextEdit::singleline(&mut s).desired_width(w)).changed() {
                        self.opts.dir = PathBuf::from(s);
                    }
                    if ui.button("Browse…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("Install folder").set_directory(self.opts.dir.parent().unwrap_or(&self.opts.dir)).pick_folder() {
                            self.opts.dir = if p.ends_with(FOLDER) { p } else { p.join(FOLDER) };
                        }
                    }
                });
                ui.add_space(8.0);
                ui.checkbox(&mut self.opts.start_menu, "Start menu shortcuts");
                ui.checkbox(&mut self.opts.desktop, "Desktop shortcuts");
                ui.checkbox(&mut self.opts.open_own, "Open Domino markers (.dfm) and Modaros patterns (.mdro) with a double-click");
                ui.checkbox(&mut self.opts.open_with, "Offer them in \"Open with\" for .plx, .mdl and .dxf files");
                ui.add_space(8.0);
                let mb = megabytes();
                ui.label(dim(&format!("Needs about {mb:.0} MB.")));
            }
            Page::Working => {
                ui.label(RichText::new(if self.removing { "Removing" } else { "Installing" }).size(18.0).strong());
                ui.add_space(14.0);
                ui.add(egui::ProgressBar::new(self.progress).desired_width(ui.available_width()).fill(theme::ACCENT.gamma_multiply(0.7)).show_percentage());
                ui.add_space(6.0);
                ui.label(dim(&self.doing));
                ui.add_space(6.0);
                ui.spinner();
            }
            Page::Finished => {
                ui.label(RichText::new("Installed").size(18.0).strong().color(theme::ACCENT));
                ui.add_space(6.0);
                ui.label(PROGRAMS.iter().map(|p| format!("{} {}", p.name, p.version)).collect::<Vec<_>>().join(" and ") + " are ready.");
                ui.label(dim(&format!("Folder: {}", self.opts.dir.display())));
                if let Some(n) = &self.note {
                    ui.add_space(6.0);
                    ui.label(RichText::new(n).color(theme::WARN));
                }
                ui.add_space(10.0);
                for (p, on) in PROGRAMS.iter().zip(&mut self.launch) {
                    ui.checkbox(on, format!("Start {} now", p.name));
                }
                ui.add_space(4.0);
                ui.label(dim("A sample pattern and the read-mes are in the program folder. Remove it any time from Settings > Apps."));
            }
            Page::Failed(e) => {
                ui.label(RichText::new(if self.removing { "Removal failed" } else { "Setup failed" }).size(18.0).strong().color(theme::WARN));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    ui.label(e);
                });
            }
            Page::ConfirmRemove => {
                ui.label(RichText::new("Remove the programs?").size(18.0).strong());
                ui.add_space(6.0);
                ui.label(format!("This removes {NAME} from this computer:"));
                ui.label(dim(&format!("{}", self.opts.dir.display())));
                ui.add_space(6.0);
                ui.label(dim("Shortcuts, file types and the Apps entry go too. Your markers and patterns are not touched."));
            }
            Page::Removed => {
                ui.label(RichText::new("Removed").size(18.0).strong().color(theme::ACCENT));
                ui.add_space(6.0);
                ui.label(format!("{NAME} have been removed. Your files were not touched."));
            }
        }
    }

    fn buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let big = |t: &str| egui::Button::new(RichText::new(t).size(15.0)).min_size(Vec2::new(96.0, 30.0));
        let primary = |t: &str| egui::Button::new(RichText::new(t).size(15.0).strong().color(Color32::WHITE)).fill(theme::ACCENT.gamma_multiply(0.45)).min_size(Vec2::new(110.0, 30.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| match self.page.clone() {
            Page::Welcome => {
                if ui.add(primary("Next")).clicked() {
                    self.page = Page::Options;
                }
                if ui.add(big("Cancel")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Page::Options => {
                let label = if self.existing.is_some() { "Update" } else { "Install" };
                if ui.add_enabled(!self.opts.dir.as_os_str().is_empty(), primary(label)).clicked() {
                    self.start(ctx);
                }
                if ui.add(big("Back")).clicked() {
                    self.page = Page::Welcome;
                }
                if ui.add(big("Cancel")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Page::Working => {
                ui.add_enabled(false, big("Please wait"));
            }
            Page::Finished => {
                if ui.add(primary("Finish")).clicked() {
                    for (p, _) in PROGRAMS.iter().zip(self.launch).filter(|l| l.1) {
                        let _ = Command::new(self.opts.dir.join(p.exe)).current_dir(&self.opts.dir).spawn();
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Page::Failed(_) => {
                if ui.add(primary("Close")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if !self.removing && ui.add(big("Back")).clicked() {
                    self.page = Page::Options;
                }
            }
            Page::ConfirmRemove => {
                if ui.add(primary("Remove")).clicked() {
                    self.start(ctx);
                }
                if ui.add(big("Cancel")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Page::Removed => {
                if ui.add(primary("Close")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if let Some(p) = self.update {
            if self.page == Page::Welcome {
                self.start(ctx);
            } else if self.page == Page::Finished && self.note.is_none() {
                self.update = None;
                let _ = Command::new(self.opts.dir.join(p.exe)).current_dir(&self.opts.dir).spawn();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        theme::paint_backdrop(ctx);
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin::same(18))).show(ctx, |ui| {
            self.header(ui);
            ui.add_space(10.0);
            let card_h = ui.available_height() - 52.0;
            theme::panel().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                ui.set_min_size(Vec2::new(ui.available_width(), card_h - 40.0));
                ui.set_max_height(card_h - 40.0);
                self.body(ui);
            });
            ui.add_space(8.0);
            self.buttons(ui, ctx);
        });
        // Closing the window while working would leave a half install: keep it open.
        if matches!(self.page, Page::Working) && self.progress >= BEGUN && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }
}

// ---------- start ----------

/// The old message-box flow, used for silent runs and when the setup window cannot open.
fn plain(removing: bool, silent: bool) -> Result<(), String> {
    if removing {
        let dir = removal_dir()?;
        if !silent && message(&format!("Remove {NAME} from this computer?\n\nYour files are not touched."), MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(());
        }
        do_uninstall(&dir, &mut |_, _| {})?;
        if !silent {
            message(&format!("{NAME} have been removed."), MB_ICONINFORMATION);
        }
        return Ok(());
    }
    let o = Options::defaults()?;
    if !silent {
        let ask = format!("Install {NAME} {VERSION} for this Windows user?\n\nFolder: {}\n\nAdds Start menu and desktop shortcuts and opens .dfm and .mdro files. No administrator rights are needed.", o.dir.display());
        if message(&ask, MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(());
        }
    }
    let note = do_install(&o, &mut |_, _| {})?;
    if !silent {
        if let Some(n) = note {
            message(&n, MB_ICONINFORMATION);
        }
        if message(&format!("{NAME} are installed.\n\nStart {} now?", PROGRAMS[0].name), MB_YESNO | MB_ICONINFORMATION) == IDYES {
            let _ = Command::new(o.dir.join(PROGRAMS[0].exe)).current_dir(&o.dir).spawn();
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).map(|a| a.to_ascii_lowercase()).collect();
    let silent = args.iter().any(|a| a == "/s" || a == "/silent");
    let me = std::env::current_exe().ok();
    // The copy in the program folder (Settings > Apps runs it with /uninstall) always removes.
    let is_uninstaller = me.as_ref().and_then(|p| p.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("uninstall.exe"));
    let removing = args.iter().any(|a| a == "/uninstall") || is_uninstaller;

    let update = args.iter().position(|a| a == "/update").filter(|_| !removing).map(|n| {
        PROGRAMS.iter().find(|p| args.get(n + 1).is_some_and(|a| a == p.exe)).unwrap_or(&PROGRAMS[0])
    });

    let result = if silent {
        plain(removing, true)
    } else {
        match Setup::new(removing, update) {
            Ok(setup) => {
                let n = 64;
                let icon = egui::IconData { rgba: icon::rgba(n), width: n as u32, height: n as u32 };
                let viewport = egui::ViewportBuilder::default()
                    .with_title(if removing { format!("Uninstall {NAME}") } else { format!("{NAME} {VERSION} Setup") })
                    .with_inner_size([640.0, 460.0])
                    .with_resizable(false)
                    .with_maximize_button(false)
                    .with_icon(icon);
                let opts = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
                let started = eframe::run_native("domino-setup", opts, Box::new(move |cc| {
                    theme::apply(&cc.egui_ctx);
                    Ok(Box::new(setup))
                }));
                match started {
                    Ok(()) => Ok(()),
                    Err(_) => plain(removing, false),
                }
            }
            Err(e) => Err(e),
        }
    };
    schedule_self_delete();
    if let Err(e) = result {
        let text = format!("{} failed:\n\n{e}", if removing { "Removal" } else { "Setup" });
        if silent {
            // Silent runs (IT deployment) leave the reason in %TEMP%\domino-setup.log.
            let _ = std::fs::write(std::env::temp_dir().join("domino-setup.log"), &text);
        } else {
            message(&text, MB_ICONERROR);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn root() -> PathBuf {
        std::env::temp_dir().join(format!("domino-setup-test-{}", std::process::id()))
    }

    fn value(key: &str) -> String {
        run("reg.exe", &["query", &format!(r"{CLASSES}\{key}"), "/ve"]).unwrap_or_default()
    }

    /// One test, because every step works on the same folders and registry key.
    #[test]
    fn update_from_domino_alone_then_remove() {
        let r = root();
        for f in ["Start menu", "Desktop"] {
            std::fs::create_dir_all(r.join(f)).unwrap();
        }
        // An older install of Domino alone, in a folder the user chose.
        let dir = r.join("my programs").join(FOLDER);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("domino.exe"), "old").unwrap();
        reg_set(UNINSTALL_KEY, Some("DisplayVersion"), "REG_SZ", "0.3.1").unwrap();
        reg_set(UNINSTALL_KEY, Some("InstallLocation"), "REG_SZ", &dir.display().to_string()).unwrap();

        let o = Options::defaults().unwrap();
        assert_eq!(o.dir, dir, "updated where it is");

        // A program that is open stops the update before anything is written.
        std::fs::write(dir.join("modaros.exe"), "old").unwrap();
        let open = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("modaros.exe")).unwrap()
        };
        assert!(do_install(&o, &mut |_, _| {}).unwrap_err().contains("Modaros is open"));
        assert_eq!(std::fs::read(dir.join("domino.exe")).unwrap(), b"old");
        drop(open);

        do_install(&o, &mut |_, _| {}).unwrap();
        for p in &PROGRAMS {
            assert_eq!(std::fs::read(dir.join(p.exe)).unwrap(), p.bytes);
            for f in ["Start menu", "Desktop"] {
                assert!(r.join(f).join(format!("{}.lnk", p.name)).exists(), "{f} {}", p.name);
            }
            assert!(value(p.own.0).contains(p.prog_id));
            assert!(value(&format!(r"{}\shell\open\command", p.prog_id)).contains(p.exe));
        }
        assert!(run("reg.exe", &["query", &format!(r"{CLASSES}\.mdl\OpenWithProgids"), "/v", "Modaros.Pattern"]).is_ok());
        assert_eq!(installed().unwrap().0, VERSION);

        // Turning things off removes them.
        do_install(&Options { desktop: false, open_own: false, ..o.clone() }, &mut |_, _| {}).unwrap();
        assert!(!r.join("Desktop").join("Modaros.lnk").exists() && r.join("Start menu").join("Modaros.lnk").exists());
        assert!(!value(".mdro").contains("Modaros"));

        // An update keeps those choices, and waits for a program that is still open.
        let kept = Options::as_installed().unwrap();
        assert_eq!((kept.start_menu, kept.desktop, kept.open_own, kept.open_with, &kept.dir), (true, false, false, true, &dir));
        let open = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("modaros.exe")).unwrap()
        };
        let closing = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            drop(open);
        });
        let mut said = Vec::new();
        wait_until_closed(&dir, std::time::Duration::from_secs(20), &mut |f, s| said.push((f, s.to_string())));
        closing.join().unwrap();
        assert!(!said.is_empty() && said.iter().all(|s| s.0 < BEGUN && s.1.contains("Modaros")));
        do_install(&kept, &mut |_, _| {}).unwrap();
        assert!(!r.join("Desktop").join("Modaros.lnk").exists() && !value(".mdro").contains("Modaros"));

        // Removal takes everything of ours and leaves the user's own file.
        std::fs::write(dir.join("my shirt.mdro"), "mine").unwrap();
        do_uninstall(&dir, &mut |_, _| {}).unwrap();
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["my shirt.mdro"]);
        assert_eq!(std::fs::read_dir(r.join("Start menu")).unwrap().count(), 0);
        assert!(installed().is_none() && !value("Modaros.Pattern").contains("Modaros"));

        // The last step, done by cmd.exe after the uninstaller has closed.
        std::fs::write(dir.join("uninstall.exe"), "x").unwrap();
        Command::new("cmd.exe").raw_arg(self_delete_command(&dir)).creation_flags(CREATE_NO_WINDOW).status().unwrap();
        assert!(!dir.join("uninstall.exe").exists() && dir.join("my shirt.mdro").exists());
        std::fs::remove_file(dir.join("my shirt.mdro")).unwrap();
        std::fs::write(dir.join("uninstall.exe"), "x").unwrap();
        Command::new("cmd.exe").raw_arg(self_delete_command(&dir)).creation_flags(CREATE_NO_WINDOW).status().unwrap();
        assert!(!dir.exists());

        reg_delete(r"HKCU\Software\DominoSetupTest", None);
        std::fs::remove_dir_all(&r).unwrap();
    }
}
