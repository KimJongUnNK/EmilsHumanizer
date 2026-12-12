//! Entwicklerwerkzeug: `cargo run -p humanizer-core --example lesen -- datei.pdf` gibt den gelesenen Text aus.
fn main() {
    for arg in std::env::args().skip(1) {
        match humanizer_core::docs::read_document(std::path::Path::new(&arg)) {
            Ok(t) => println!("{t}"),
            Err(e) => eprintln!("{e}"),
        }
    }
}
