//! Asks the real releases page, as version 0.0.1 would, and downloads and checks the setup. Nothing is run.
fn main() -> Result<(), String> {
    let (version, file, size) = updater::try_out()?;
    println!("Found, downloaded and checked version {version}: {} ({size} bytes)", file.display());
    Ok(())
}
