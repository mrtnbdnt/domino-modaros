//! Embeds the icon and version details into the setup program.

#[allow(dead_code)]
#[path = "../src/icon.rs"]
mod icon;
#[path = "../tools/winres.rs"]
mod winres;

fn main() {
    for f in ["build.rs", "../src/icon.rs", "../tools/winres.rs", "Cargo.toml"] {
        println!("cargo:rerun-if-changed={f}");
    }
    // The setup embeds the release app, so rebuild it whenever that changes.
    println!("cargo:rerun-if-changed=../target/release/domino.exe");
    println!("cargo:rerun-if-changed=../../modaros/target/release/modaros.exe");
    for (name, file) in [("DOMINO_VERSION", "../Cargo.toml"), ("MODAROS_VERSION", "../../modaros/Cargo.toml")] {
        println!("cargo:rerun-if-changed={file}");
        let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{file}: {e}"));
        let version = text.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).expect("a version");
        println!("cargo:rustc-env={name}={version}");
    }
    winres::embed(
        &icon::ico(&[16, 20, 24, 32, 40, 48, 64, 128, 256]),
        &winres::VersionInfo {
            version: env!("CARGO_PKG_VERSION"),
            description: "Domino and Modaros Setup",
            product: "Domino and Modaros",
            internal_name: "domino-setup",
            original_filename: "Domino-Modaros-Setup.exe",
            copyright: "Made by @mrtnbdnt 2026",
        },
    );
}
