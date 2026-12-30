//! Opens files and prints what came out. Read-only.
fn main() {
    for f in std::env::args().skip(1) {
        match modaros::import::open(std::path::Path::new(&f)) {
            Err(e) => println!("{e}"),
            Ok(p) => {
                println!("{f}: \"{}\", {} sheets, {} layers", p.name, p.sheets.len(), p.layers.len());
                if std::env::var_os("SHEETS").is_some() {
                    for s in &p.sheets {
                        let b = s.bounds();
                        let m = 2.0 * modaros::model::MARGIN;
                        println!("    {:<20} {:>8.1} x {:>7.1}  {} objects", s.name, b.width() - m, b.height() - m, s.objects.len());
                    }
                }
                for n in p.source.iter().flat_map(|s| &s.not_understood).filter(|n| !n.contains("kept")) {
                    println!("    {}", n.chars().take(230).collect::<String>());
                }
            }
        }
    }
}
