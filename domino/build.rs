//! Embeds the app icon and version details into domino.exe.

#[allow(dead_code)]
#[path = "src/icon.rs"]
mod icon;
#[path = "tools/winres.rs"]
mod winres;

fn main() {
    for f in ["build.rs", "src/icon.rs", "tools/winres.rs", "Cargo.toml"] {
        println!("cargo:rerun-if-changed={f}");
    }
    winres::embed(
        &icon::ico(&[16, 20, 24, 32, 40, 48, 64, 128, 256]),
        &winres::VersionInfo {
            version: env!("CARGO_PKG_VERSION"),
            description: "Domino-Marker Making",
            product: "Domino-Marker Making",
            internal_name: "domino",
            original_filename: "domino.exe",
            copyright: "Made by @mrtnbdnt 2026",
        },
    );
}
