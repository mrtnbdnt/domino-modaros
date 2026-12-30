fn main() {
    let f = std::env::args().nth(1).expect("file");
    match modaros::mdl::dump(&std::fs::read(f).expect("read")) {
        Ok(s) => print!("{s}"),
        Err(e) => eprintln!("{e}"),
    }
}
