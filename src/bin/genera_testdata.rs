//! Genera i file di prova SINTETICI in `testdata/anonimizza` (o nella cartella indicata).

fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "testdata/anonimizza".to_string());
    match anonimizza::testdata_gen::write_all(std::path::Path::new(&dir)) {
        Ok(()) => println!("File di prova scritti in {dir}"),
        Err(e) => {
            eprintln!("Errore: {e}");
            std::process::exit(2);
        }
    }
}
