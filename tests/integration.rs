//! Prove di integrazione su file SINTETICI: il testo oscurato non deve
//! essere più recuperabile dalla copia, in nessun modo verificabile qui.

use anonimizza::logica::{self, rilevamento::Kind, Options, ScanReport};
use anonimizza::testdata_gen as td;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anonimizza_it_{}_{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn opts() -> Options {
    Options {
        kinds: Kind::ALL.to_vec(),
        names: vec![td::NOME.to_string()],
        use_ocr: true,
    }
}

fn run(path: &Path, o: &Options) -> (ScanReport, logica::ApplyResult) {
    let cancel = AtomicBool::new(false);
    let rep = logica::scan(path, o, &cancel, &mut |_| {}).unwrap();
    let res = logica::apply(path, &rep, o, &cancel, &mut |_| {}).unwrap();
    (rep, res)
}

fn ocr_ok() -> bool {
    anonimizza::docengine::ocr::ocr_status().is_ok()
}

/// Tutti i byte utili del PDF: file grezzo + ogni stream decompresso + testo di lopdf.
fn pdf_everything(path: &Path) -> String {
    let raw = std::fs::read(path).unwrap();
    let doc = lopdf::Document::load_mem(&raw).unwrap();
    let mut all = String::from_utf8_lossy(&raw).to_string();
    for o in doc.objects.values() {
        if let lopdf::Object::Stream(s) = o {
            if let Ok(d) = s.decompressed_content() {
                all.push_str(&String::from_utf8_lossy(&d));
            }
        }
    }
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    all.push_str(&doc.extract_text(&pages).unwrap_or_default());
    all
}

fn flat(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

#[test]
fn pdf_fattura_end_to_end() {
    let d = tmp("pdf");
    let p = d.join("fattura.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    let before = std::fs::read(&p).unwrap();
    let (rep, res) = run(&p, &opts());
    let kinds: std::collections::HashSet<_> = rep.findings.iter().map(|f| f.kind).collect();
    for k in [
        Kind::CodiceFiscale,
        Kind::PartitaIva,
        Kind::Iban,
        Kind::Email,
        Kind::Telefono,
        Kind::Indirizzo,
        Kind::Targa,
        Kind::Nome,
    ] {
        assert!(kinds.contains(&k), "manca {k:?}");
    }
    assert!(kinds.contains(&Kind::Importo));
    assert_eq!(
        res.output.file_name().unwrap().to_string_lossy(),
        "fattura_anonimizzato.pdf"
    );
    assert_eq!(
        std::fs::read(&p).unwrap(),
        before,
        "l'originale non va toccato"
    );
    let all = flat(&pdf_everything(&res.output));
    for v in [
        td::CF,
        td::PIVA,
        td::IBAN,
        td::EMAIL,
        td::TEL,
        td::TARGA,
        td::NOME,
        "Garibaldi",
    ] {
        assert!(!all.contains(&flat(v)), "recuperabile: {v}");
    }
    assert!(
        all.contains(&flat(td::TESTO_PUBBLICO)),
        "il testo non sensibile deve restare"
    );
    assert!(!all.contains("annot"), "annotazioni rimaste");
}

#[test]
fn pdf_cid_page_and_black_boxes() {
    let d = tmp("pdf2");
    let p = d.join("f.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    let (rep, res) = run(&p, &opts());
    assert!(
        rep.findings
            .iter()
            .any(|f| f.page == 2 && f.kind == Kind::CodiceFiscale),
        "CF della pagina 2 (font CID) non trovato"
    );
    let doc = lopdf::Document::load(&res.output).unwrap();
    let (_, pid) = doc.get_pages().into_iter().next().unwrap();
    let content = String::from_utf8_lossy(&doc.get_page_content(pid)).to_string();
    assert!(
        content.contains(" re") && content.contains("rg"),
        "riquadri neri mancanti"
    );
}

#[test]
fn exclusion_is_respected_and_originals_never_overwritten() {
    let d = tmp("excl");
    let p = d.join("f.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    let o = opts();
    let cancel = AtomicBool::new(false);
    let mut rep = logica::scan(&p, &o, &cancel, &mut |_| {}).unwrap();
    for f in rep.findings.iter_mut() {
        if f.kind == Kind::Targa {
            f.include = false;
        }
    }
    let r1 = logica::apply(&p, &rep, &o, &cancel, &mut |_| {}).unwrap();
    let r2 = logica::apply(&p, &rep, &o, &cancel, &mut |_| {}).unwrap();
    assert_ne!(r1.output, r2.output);
    assert!(r2.output.to_string_lossy().contains("(2)"));
    let all = flat(&pdf_everything(&r1.output));
    assert!(
        all.contains(&flat(td::TARGA)),
        "la targa esclusa deve restare"
    );
    assert!(!all.contains(&flat(td::CF)));
}

#[test]
fn cancel_leaves_no_output() {
    let d = tmp("cancel");
    let p = d.join("f.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    let o = opts();
    let cancel = AtomicBool::new(false);
    let rep = logica::scan(&p, &o, &cancel, &mut |_| {}).unwrap();
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(logica::apply(&p, &rep, &o, &cancel, &mut |_| {}).is_err());
    let n = std::fs::read_dir(&d).unwrap().count();
    assert_eq!(n, 1, "restano file parziali");
}

fn zip_all(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = Vec::new();
            f.read_to_end(&mut b).unwrap();
            (f.name().unwrap().into_owned(), b)
        })
        .collect()
}

#[test]
fn docx_end_to_end() {
    let d = tmp("docx");
    let p = d.join("contratto.docx");
    std::fs::write(&p, td::docx_contratto()).unwrap();
    let (rep, res) = run(&p, &opts());
    assert!(
        rep.findings
            .iter()
            .any(|f| f.kind == Kind::Nome && f.text == "Mario Rossi"),
        "nome spezzato in più run non trovato"
    );
    assert!(
        rep.findings.iter().any(|f| f.kind == Kind::CodiceFiscale),
        "CF spezzato tra run"
    );
    let entries = zip_all(&res.output);
    let names: Vec<String> = entries.iter().map(|e| e.0.to_lowercase()).collect();
    for bad in ["comments", "people", "thumbnail", "customxml", "custom.xml"] {
        assert!(
            !names.iter().any(|n| n.contains(bad)),
            "parte rimasta: {bad}"
        );
    }
    let joined: String = entries
        .iter()
        .filter(|(n, _)| !n.contains("media"))
        .map(|(_, b)| String::from_utf8_lossy(b).to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let f = flat(&joined);
    for v in [
        td::CF,
        td::PIVA,
        td::IBAN,
        td::EMAIL,
        td::TEL,
        td::TARGA,
        td::NOME,
        "Garibaldi",
        "IT60X0542811101000000123456",
    ] {
        assert!(!f.contains(&flat(v)), "recuperabile nel DOCX: {v}");
    }
    assert!(joined.contains(td::TESTO_PUBBLICO));
    assert!(
        !joined.contains("delText") && !joined.contains("w:ins ") && !joined.contains("Rossi SRL")
    );
    assert!(joined.contains("██████"));
    // originale intatto e copia ancora un DOCX valido
    assert!(
        logica::scan(&res.output, &opts(), &AtomicBool::new(false), &mut |_| {})
            .unwrap()
            .findings
            .is_empty()
    );
}

#[test]
fn hostile_docx_are_rejected() {
    let d = tmp("hostile");
    let cancel = AtomicBool::new(false);
    for (name, bytes) in [
        ("slip.docx", td::docx_zip_slip()),
        ("dtd.docx", td::docx_con_dtd()),
        ("bomba.docx", td::docx_zip_bomb()),
    ] {
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        let e = logica::scan(&p, &opts(), &cancel, &mut |_| {}).expect_err(name);
        let m = e.to_string();
        assert!(!m.contains("win.ini") || name == "dtd.docx");
        assert_eq!(
            std::fs::read_dir(&d)
                .unwrap()
                .filter(|x| x
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("anonimizzato"))
                .count(),
            0
        );
    }
}

#[test]
fn pdf_garbage_and_wrong_extension() {
    let d = tmp("garbage");
    let p = d.join("falso.pdf");
    std::fs::write(&p, b"questo non e un pdf").unwrap();
    let cancel = AtomicBool::new(false);
    assert!(logica::scan(&p, &opts(), &cancel, &mut |_| {}).is_err());
    std::fs::write(&p, b"").unwrap();
    assert!(logica::scan(&p, &opts(), &cancel, &mut |_| {}).is_err());
    // un PNG con estensione .pdf si riconosce dalla firma
    std::fs::write(&p, td::immagine_png()).unwrap();
    assert_eq!(logica::detect_kind(&p).unwrap(), logica::FileKind::Png);
}

#[test]
fn image_png_jpg_pixels_blackened() {
    if !ocr_ok() {
        eprintln!("OCR non disponibile: test immagini saltato");
        return;
    }
    let d = tmp("img");
    for (name, bytes) in [
        ("doc.png", td::immagine_png()),
        ("doc.jpg", td::immagine_jpg_con_exif()),
    ] {
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        let (rep, res) = run(&p, &opts());
        assert!(
            rep.findings.iter().any(|f| f.kind == Kind::CodiceFiscale),
            "OCR non ha trovato il CF in {name}"
        );
        let out = std::fs::read(&res.output).unwrap();
        assert!(
            !String::from_utf8_lossy(&out).contains("GPS"),
            "EXIF rimasto"
        );
        let (rep2, _) = {
            let cancel = AtomicBool::new(false);
            (
                logica::scan(&res.output, &opts(), &cancel, &mut |_| {}).unwrap(),
                0,
            )
        };
        assert!(
            rep2.findings.iter().all(|f| f.kind != Kind::CodiceFiscale),
            "l'OCR legge ancora il CF"
        );
    }
}

#[test]
fn pdf_scansione_ocr() {
    if !ocr_ok() {
        eprintln!("OCR non disponibile: test scansioni saltato");
        return;
    }
    let d = tmp("scan");
    for (name, bytes) in [
        ("scan.pdf", td::pdf_scansione(false)),
        ("ricercabile.pdf", td::pdf_scansione(true)),
    ] {
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        let (rep, res) = run(&p, &opts());
        assert!(
            rep.findings
                .iter()
                .any(|f| matches!(f.loc, logica::Loc::PdfImage { .. })),
            "nessun trovato nell'immagine di {name}"
        );
        let doc = lopdf::Document::load(&res.output).unwrap();
        let mut found_img = false;
        for o in doc.objects.values() {
            if let lopdf::Object::Stream(s) = o {
                if s.dict.get(b"Subtype").ok().and_then(|x| x.as_name().ok()) == Some(b"Image") {
                    found_img = true;
                    let img = anonimizza::logica::immagine::decode(&s.content)
                        .unwrap()
                        .to_rgb8();
                    let rects: Vec<[u32; 4]> = rep
                        .findings
                        .iter()
                        .filter_map(|f| {
                            if let logica::Loc::PdfImage { rect, .. } = f.loc {
                                Some(rect)
                            } else {
                                None
                            }
                        })
                        .collect();
                    for r in rects {
                        assert!(img.get_pixel((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)[0] < 60);
                    }
                }
            }
        }
        assert!(found_img);
        assert!(!flat(&pdf_everything(&res.output)).contains(&flat(td::CF)));
    }
}
