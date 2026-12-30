//! Checks update.txt against a setup program the way the programs do. check UPDATE.TXT SETUP.EXE
fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [update, setup] = &a[..] else { return Err("check UPDATE.TXT SETUP.EXE".into()) };
    let read = |p: &str| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    println!("Signed correctly: version {}", updater::check(&read(update)?, &read(setup)?)?);
    Ok(())
}
