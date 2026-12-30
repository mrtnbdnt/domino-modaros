//! Prints what Domino reads from a Diamino order file:  cargo run --example read_plx -- <file.PLX>
fn main() {
    let path = std::env::args_os().nth(1).expect("usage: read_plx <file.PLX>");
    let o = domino::plx::read(std::path::Path::new(&path)).unwrap_or_else(|e| panic!("{e}"));
    println!("Order       {}", o.name);
    println!("Fabric      {:.1} mm wide, up to {:.1} m long, spacing {:.1} mm", o.fabric_width_mm, o.max_length_mm / 1000.0, o.spacing_mm);
    println!("Garments    {} in {} variants, {} pieces listed", o.garments(), o.variants.len(), o.piece_count);
    for v in &o.variants {
        println!("  {:<16} size {:<6} x {}", v.model, v.size, v.quantity);
    }
    println!("Models      {:?}  (export each as DXF-AAMA from Modaris)", o.models());
    if let Some(i) = &o.image {
        println!("Background  {} ({:.1} x {:.1} mm)", i.path, i.width_mm, i.height_mm);
    }
}
