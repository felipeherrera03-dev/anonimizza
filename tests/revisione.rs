//! Prove della revisione indipendente: irreversibilita' dell'oscuramento
//! (PDF, DOCX, immagini), input ostili, nomi di file, privacy di impostazioni
//! e journal. Tutti i dati sono FINTI (vedi `testdata_gen`). Nessuna finestra.

use anonimizza::logica::{self, rilevamento::Kind, Finding, Loc, Options, ScanReport};
use anonimizza::testdata_gen as td;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anonimizza_rev_{}_{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn opts() -> Options {
    Options {
        kinds: Kind::ALL.to_vec(),
        names: vec![td::NOME.to_string()],
        use_ocr: false, // i test non dipendono dall'OCR di sistema
    }
}

fn scan(p: &Path) -> anyhow::Result<ScanReport> {
    logica::scan(p, &opts(), &AtomicBool::new(false), &mut |_| {})
}

fn run(p: &Path) -> anyhow::Result<(ScanReport, logica::ApplyResult)> {
    let rep = scan(p)?;
    let res = logica::apply(p, &rep, &opts(), &AtomicBool::new(false), &mut |_| {})?;
    Ok((rep, res))
}

/// Ogni forma in cui un valore puo' ancora stare in un PDF: file grezzo,
/// stream decompressi, stringhe UTF-16/esadecimali (cercate ad occhio).
fn pdf_blob(path: &Path) -> Vec<u8> {
    let raw = std::fs::read(path).unwrap();
    let mut all = raw.clone();
    if let Ok(doc) = Document::load_mem(&raw) {
        for o in doc.objects.values() {
            if let Object::Stream(s) = o {
                if let Ok(d) = s.decompressed_content() {
                    all.extend_from_slice(&d);
                }
            }
        }
    }
    all
}

fn has(blob: &[u8], needle: &str) -> bool {
    let utf16: Vec<u8> = needle
        .encode_utf16()
        .flat_map(|u| u.to_be_bytes())
        .collect();
    let hex: Vec<u8> = needle
        .bytes()
        .flat_map(|b| format!("{b:02X}").into_bytes())
        .collect();
    [needle.as_bytes().to_vec(), utf16, hex]
        .iter()
        .any(|n| blob.windows(n.len()).any(|w| w == n.as_slice()))
}

fn op(n: &str, o: Vec<Object>) -> Operation {
    Operation::new(n, o)
}
fn lit(s: &str) -> Object {
    Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
}
fn name(n: &str) -> Object {
    Object::Name(n.as_bytes().to_vec())
}
fn streamobj(doc: &mut Document, dict: Dictionary, data: Vec<u8>, compress: bool) -> ObjectId {
    let mut s = Stream::new(dict, data);
    if compress {
        let _ = s.compress();
    }
    doc.add_object(Object::Stream(s))
}

/// PDF con UNA pagina: testo visibile con CF e nome, e copie dei dati in
/// ogni posto nascosto che conosco.
fn pdf_nascosti() -> Vec<u8> {
    let mut doc = Document::with_version("1.4");
    let pages = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let secret_line = format!("CF {} sig. {}", td::CF, td::NOME);
    let ops = vec![
        op("BDC", vec![name("Span"), name("MC0")]),
        op("BT", vec![]),
        op("Tf", vec![name("F1"), Object::Integer(12)]),
        op("Td", vec![Object::Integer(50), Object::Integer(700)]),
        op("Tj", vec![lit(&secret_line)]),
        op("ET", vec![]),
        op("EMC", vec![]),
        op("BT", vec![]),
        op("Tf", vec![name("F1"), Object::Integer(12)]),
        op("Td", vec![Object::Integer(50), Object::Integer(680)]),
        op("Tj", vec![lit(td::TESTO_PUBBLICO)]),
        op("ET", vec![]),
    ];
    let content = Content { operations: ops }.encode().unwrap();
    let content = streamobj(&mut doc, Dictionary::new(), content, true);
    let annot = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "FreeText",
        "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
        "Contents" => lit(&format!("nota {}", td::CF)), "T" => lit(td::NOME),
    });
    let thumb = streamobj(
        &mut doc,
        dictionary! { "Width" => 1, "Height" => 1, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 },
        vec![0],
        false,
    );
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content,
        "Resources" => dictionary! {
            "Font" => dictionary! { "F1" => font },
            "Properties" => dictionary! { "MC0" => dictionary! { "ActualText" => lit(td::NOME), "Alt" => lit(td::CF) } },
        },
        "Annots" => vec![Object::Reference(annot)],
        "Thumb" => thumb,
    });
    doc.objects.insert(
        pages,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }),
    );
    let xmp = streamobj(
        &mut doc,
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        format!(
            "<x:xmpmeta><dc:creator>{}</dc:creator><dc:description>{}</dc:description></x:xmpmeta>",
            td::NOME,
            td::CF
        )
        .into_bytes(),
        false,
    );
    let js = doc.add_object(
        dictionary! { "S" => "JavaScript", "JS" => lit(&format!("app.alert('{}')", td::CF)) },
    );
    let embedded = streamobj(
        &mut doc,
        dictionary! { "Type" => "EmbeddedFile" },
        format!("allegato con {}", td::CF).into_bytes(),
        true,
    );
    let filespec = doc.add_object(dictionary! {
        "Type" => "Filespec", "F" => lit("allegato.txt"), "UF" => lit(&format!("{}.txt", td::NOME)),
        "EF" => dictionary! { "F" => embedded },
    });
    let outline_item =
        doc.add_object(dictionary! { "Title" => lit(&format!("Capitolo {}", td::NOME)) });
    let outlines = doc.add_object(dictionary! { "Type" => "Outlines", "First" => outline_item, "Last" => outline_item, "Count" => 1 });
    let field = doc.add_object(dictionary! { "FT" => "Tx", "T" => lit("cf"), "V" => lit(td::CF) });
    let catalog = doc.add_object(dictionary! {
        "Type" => "Catalog", "Pages" => pages, "Metadata" => xmp, "Outlines" => outlines,
        "AcroForm" => dictionary! { "Fields" => vec![Object::Reference(field)] },
        "Names" => dictionary! {
            "JavaScript" => dictionary! { "Names" => vec![lit("j"), Object::Reference(js)] },
            "EmbeddedFiles" => dictionary! { "Names" => vec![lit("a"), Object::Reference(filespec)] },
        },
        "OpenAction" => dictionary! { "S" => "JavaScript", "JS" => lit(td::CF) },
        "Lang" => lit("it-IT"),
    });
    let info = doc.add_object(dictionary! {
        "Author" => lit(td::NOME), "Title" => lit(&format!("Fattura {}", td::CF)), "Subject" => lit(td::TEL),
    });
    // oggetto orfano: nessun riferimento lo raggiunge
    doc.add_object(dictionary! { "Orfano" => lit(&format!("{} {}", td::NOME, td::CF)) });
    doc.trailer.set("Root", catalog);
    doc.trailer.set("Info", info);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn pdf_nessun_dato_in_posti_nascosti() {
    let d = tmp("pdf_nascosti");
    let p = d.join("n.pdf");
    let bytes = pdf_nascosti();
    // il file di partenza contiene davvero i dati (altrimenti il test non prova nulla)
    assert!(has(&pdf_blob_from(&bytes), td::CF));
    std::fs::write(&p, &bytes).unwrap();
    let (rep, res) = run(&p).expect("copia non creata");
    assert!(rep.findings.iter().any(|f| f.kind == Kind::CodiceFiscale));
    assert!(rep.findings.iter().any(|f| f.kind == Kind::Nome));
    let blob = pdf_blob(&res.output);
    for v in [td::CF, td::NOME, "RSSMRA", "Rossi", td::TEL] {
        assert!(!has(&blob, v), "ancora recuperabile: {v}");
    }
    assert!(
        has(&blob, td::TESTO_PUBBLICO),
        "il testo pubblico deve restare"
    );
    let doc = Document::load(&res.output).unwrap();
    assert!(doc.trailer.get(b"Info").is_err(), "Info rimasto");
    for k in ["Names", "Outlines", "AcroForm", "Metadata", "OpenAction"] {
        let cat = doc.catalog().unwrap();
        assert!(cat.get(k.as_bytes()).is_err(), "catalogo conserva {k}");
    }
    // il numero di oggetti non include l'orfano
    assert!(!doc
        .objects
        .values()
        .any(|o| matches!(o, Object::Dictionary(d) if d.has(b"Orfano"))));
}

fn pdf_blob_from(bytes: &[u8]) -> Vec<u8> {
    let mut all = bytes.to_vec();
    if let Ok(doc) = Document::load_mem(bytes) {
        for o in doc.objects.values() {
            if let Object::Stream(s) = o {
                if let Ok(d) = s.decompressed_content() {
                    all.extend_from_slice(&d);
                }
            }
        }
    }
    all
}

/// Aggiunge un aggiornamento incrementale che SOSTITUISCE il contenuto della
/// pagina (come fa chi "cancella" un dato salvando in modo incrementale): la
/// versione vecchia con il dato resta nel file.
fn append_incremental(base: &[u8], obj_id: u32, new_body: &[u8], root: u32, size: u32) -> Vec<u8> {
    let text = String::from_utf8_lossy(base).to_string();
    let sx = text.rfind("startxref").unwrap();
    let prev: u64 = text[sx + 9..]
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let mut out = base.to_vec();
    let off = out.len();
    out.extend_from_slice(format!("\n{obj_id} 0 obj\n").as_bytes());
    out.extend_from_slice(new_body);
    out.extend_from_slice(b"\nendobj\n");
    let xref_off = out.len();
    out.extend_from_slice(
        format!("xref\n{obj_id} 1\n{off:010} 00000 n \ntrailer\n<< /Size {size} /Root {root} 0 R /Prev {prev} >>\nstartxref\n{xref_off}\n%%EOF\n").as_bytes(),
    );
    out
}

#[test]
fn pdf_vecchia_revisione_non_sopravvive() {
    // v1: pagina con il dato in chiaro (stream non compresso, ben visibile nel file)
    let mut doc = Document::with_version("1.4");
    let pages = doc.new_object_id();
    let font = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let ops = vec![
        op("BT", vec![]),
        op("Tf", vec![name("F1"), Object::Integer(12)]),
        op("Td", vec![Object::Integer(50), Object::Integer(700)]),
        op(
            "Tj",
            vec![lit(&format!(
                "Vecchio dato {} qui",
                td::IBAN.replace(' ', "")
            ))],
        ),
        op("ET", vec![]),
    ];
    let content = streamobj(
        &mut doc,
        Dictionary::new(),
        Content { operations: ops }.encode().unwrap(),
        false,
    );
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content, "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut v1 = Vec::new();
    doc.save_to(&mut v1).unwrap();
    assert!(has(&v1, td::PIVA) || has(&v1, "IT60X0542811101000000123456"));
    // v2 incrementale: il contenuto vivo ora ha solo un testo pubblico
    let new_ops = vec![
        op("BT", vec![]),
        op("Tf", vec![name("F1"), Object::Integer(12)]),
        op("Td", vec![Object::Integer(50), Object::Integer(700)]),
        op("Tj", vec![lit(td::TESTO_PUBBLICO)]),
        op("ET", vec![]),
    ];
    let enc = Content {
        operations: new_ops,
    }
    .encode()
    .unwrap();
    let mut body = format!("<< /Length {} >>\nstream\n", enc.len()).into_bytes();
    body.extend_from_slice(&enc);
    body.extend_from_slice(b"\nendstream");
    let size = doc.max_id + 1;
    let v2 = append_incremental(&v1, content.0, &body, catalog.0, size);
    let d = tmp("incr");
    let p = d.join("inc.pdf");
    std::fs::write(&p, &v2).unwrap();
    // il dato vivo non c'e': nessun trovato, ma la copia deve comunque perdere la vecchia revisione
    let rep = scan(&p).unwrap();
    assert!(rep.findings.iter().all(|f| f.kind != Kind::Iban));
    let res = logica::apply(&p, &rep, &opts(), &AtomicBool::new(false), &mut |_| {}).unwrap();
    let blob = pdf_blob(&res.output);
    assert!(
        !has(&blob, "IT60X0542811101000000123456"),
        "vecchia revisione ancora nel file"
    );
    assert!(has(&blob, td::TESTO_PUBBLICO));
}

#[test]
fn pdf_cifrato_o_danneggiato_errore_chiaro() {
    let d = tmp("cifrato");
    let p = d.join("c.pdf");
    // trailer con /Encrypt: deve essere rifiutato con un messaggio, mai un panic ne' una copia
    let mut doc = Document::with_version("1.4");
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 10.into(), 10.into()] });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    let enc = doc.add_object(dictionary! {
        "Filter" => "Standard", "V" => 1, "R" => 2, "P" => -4,
        "O" => Object::String(vec![1; 32], StringFormat::Literal),
        "U" => Object::String(vec![2; 32], StringFormat::Literal),
    });
    doc.trailer.set("Root", catalog);
    doc.trailer.set("Encrypt", enc);
    doc.trailer.set(
        "ID",
        vec![
            Object::String(vec![7; 16], StringFormat::Literal),
            Object::String(vec![7; 16], StringFormat::Literal),
        ],
    );
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    std::fs::write(&p, out).unwrap();
    let e = scan(&p).expect_err("PDF cifrato accettato");
    assert!(!e.to_string().is_empty());
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    // troncato a meta'
    let good = td::pdf_fattura();
    std::fs::write(&p, &good[..good.len() / 2]).unwrap();
    let _ = scan(&p); // non deve andare in panic
}

#[test]
fn pdf_ostili_non_bloccano_ne_esauriscono_la_memoria() {
    let d = tmp("ostili");
    // pagina enorme (20000 x 20000 pt) con testo
    let mut doc = Document::with_version("1.4");
    let pages = doc.new_object_id();
    let font = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let ops = vec![
        op("BT", vec![]),
        op("Tf", vec![name("F1"), Object::Integer(12)]),
        op("Td", vec![Object::Integer(50), Object::Integer(700)]),
        op("Tj", vec![lit(&format!("CF {}", td::CF))]),
        op("ET", vec![]),
    ];
    let content = streamobj(
        &mut doc,
        Dictionary::new(),
        Content { operations: ops }.encode().unwrap(),
        true,
    );
    // stream-bomba: 64 MB di zeri compressi, usato come Form XObject richiamato 50 volte
    let bomb = streamobj(
        &mut doc,
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 1.into(), 1.into()] },
        vec![b' '; 64 * 1024 * 1024],
        true,
    );
    let mut ops2 = Vec::new();
    for _ in 0..50 {
        ops2.push(op("Do", vec![name("Bm")]));
    }
    let content2 = streamobj(
        &mut doc,
        Dictionary::new(),
        Content { operations: ops2 }.encode().unwrap(),
        true,
    );
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 20000.into(), 20000.into()],
        "Contents" => vec![Object::Reference(content), Object::Reference(content2)],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font }, "XObject" => dictionary! { "Bm" => bomb } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let p = d.join("grande.pdf");
    doc.save(&p).unwrap();
    let t = std::time::Instant::now();
    let r = run(&p);
    assert!(
        t.elapsed().as_secs() < 60,
        "troppo lento: {:?}",
        t.elapsed()
    );
    if let Ok((_, res)) = r {
        assert!(!has(&pdf_blob(&res.output), td::CF));
    }
}

#[test]
fn pdf_albero_pagine_circolare_non_va_in_loop() {
    let d = tmp("circ");
    let mut doc = Document::with_version("1.4");
    let a = doc.new_object_id();
    let b = doc.new_object_id();
    doc.objects.insert(a, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(b)], "Count" => 1, "Parent" => b }));
    doc.objects.insert(b, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(a)], "Count" => 1, "Parent" => a }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => a });
    doc.trailer.set("Root", catalog);
    let p = d.join("c.pdf");
    doc.save(&p).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let pc = p.clone();
    std::thread::spawn(move || {
        let _ = tx.send(scan(&pc).is_ok());
    });
    rx.recv_timeout(std::time::Duration::from_secs(30))
        .expect("loop infinito su albero pagine circolare");
}

// ------------------------------------------------------------------ DOCX

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn docx_with(document_body: &str, extra: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>{document_body}</w:body></w:document>"#
    );
    let mut e: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", CT.as_bytes().to_vec()),
        ("_rels/.rels", RELS.as_bytes().to_vec()),
        ("word/document.xml", doc.into_bytes()),
    ];
    e.extend(extra);
    td::zip_bytes(&e)
}

fn zip_entries(path: &Path) -> Vec<(String, Vec<u8>)> {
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

fn zip_text(path: &Path) -> String {
    zip_entries(path)
        .iter()
        .map(|(n, b)| format!("{n}\n{}", String::from_utf8_lossy(b)))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn docx_dati_in_ogni_parte_nascosta() {
    let cf = td::CF;
    let (a, b) = cf.split_at(7);
    let body = format!(
        r#"<w:p><w:r><w:t>Sig. {nome}</w:t></w:r><w:r><w:t xml:space="preserve"> CF </w:t></w:r><w:r><w:t>{a}</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>{b}</w:t></w:r></w:p>
<w:p><w:ins w:id="1" w:author="{nome}" w:date="2024-01-01T00:00:00Z"><w:r><w:t>Inserito {iban}</w:t></w:r></w:ins><w:del w:id="2" w:author="x" w:date="2024-01-01T00:00:00Z"><w:r><w:delText>{cf}</w:delText></w:r></w:del></w:p>
<w:p><w:fldSimple w:instr="MERGEFIELD {email}"><w:r><w:t>{email}</w:t></w:r></w:fldSimple></w:p>
<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> HYPERLINK "mailto:{email}" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:sdt><w:sdtPr><w:alias w:val="{nome}"/><w:tag w:val="{cf}"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>Campo {tel}</w:t></w:r></w:p></w:sdtContent></w:sdt>
<w:p><w:r><w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml"><v:textbox><w:txbxContent><w:p><w:r><w:t>Casella di testo {targa}</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>
<w:p><w:r><w:t>{pubblico}</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:endnoteReference w:id="2"/></w:r></w:p>"#,
        nome = td::NOME,
        iban = td::IBAN,
        email = td::EMAIL,
        tel = td::TEL,
        targa = td::TARGA,
        pubblico = td::TESTO_PUBBLICO,
    );
    let note = |tag: &str| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:{tag}s {NS}><w:{tag} w:id="2"><w:p><w:r><w:t>Nota di {nome}, CF {cf}</w:t></w:r></w:p></w:{tag}></w:{tag}s>"#,
            nome = td::NOME,
        )
        .into_bytes()
    };
    let png = td::immagine_png();
    let bytes = docx_with(
        &body,
        vec![
            ("word/footnotes.xml", note("footnote")),
            ("word/endnotes.xml", note("endnote")),
            ("word/header2.xml", format!(r#"<w:hdr {NS}><w:p><w:r><w:t>Studio {}</w:t></w:r></w:p></w:hdr>"#, td::EMAIL).into_bytes()),
            ("word/comments.xml", format!(r#"<w:comments {NS}><w:comment w:id="0"><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:comment></w:comments>"#, td::CF).into_bytes()),
            ("word/commentsExtended.xml", b"<w15:commentsEx xmlns:w15=\"x\"/>".to_vec()),
            ("word/glossary/document.xml", format!(r#"<w:glossaryDocument {NS}><w:docParts><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:docParts></w:glossaryDocument>"#, td::CF).into_bytes()),
            ("docProps/core.xml", format!(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator>{}</dc:creator><cp:keywords>{}</cp:keywords></cp:coreProperties>"#, td::NOME, td::CF).into_bytes()),
            ("docProps/app.xml", format!(r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Company>{}</Company><Manager>{}</Manager></Properties>"#, td::NOME, td::CF).into_bytes()),
            ("docProps/custom.xml", format!(r#"<Properties><property name="x"><lpwstr>{}</lpwstr></property></Properties>"#, td::CF).into_bytes()),
            ("docProps/thumbnail.jpeg", td::immagine_jpg_con_exif()),
            ("customXml/item1.xml", format!("<r>{}</r>", td::CF).into_bytes()),
            ("word/media/image1.png", png),
        ],
    );
    let d = tmp("docx_nascosti");
    let p = d.join("n.docx");
    std::fs::write(&p, &bytes).unwrap();
    let before = zip_text(&p);
    assert!(
        before.contains(td::CF) && before.contains("delText"),
        "il file di partenza deve avere i dati"
    );
    let (rep, res) = run(&p).expect("copia non creata");
    assert!(
        rep.findings
            .iter()
            .any(|f| f.kind == Kind::CodiceFiscale && f.text == td::CF),
        "CF diviso in run non trovato"
    );
    let after = zip_text(&res.output);
    for v in [
        td::CF,
        td::NOME,
        "Rossi",
        td::EMAIL,
        td::TEL,
        td::TARGA,
        "IT60X054",
        "RSSMRA",
    ] {
        assert!(!after.contains(v), "ancora recuperabile nel DOCX: {v}");
    }
    assert!(after.contains(td::TESTO_PUBBLICO));
    let names: Vec<String> = zip_entries(&res.output).into_iter().map(|e| e.0).collect();
    for bad in [
        "comments",
        "glossary",
        "customXml",
        "thumbnail",
        "custom.xml",
    ] {
        assert!(
            !names.iter().any(|n| n.contains(bad)),
            "parte rimasta: {bad}"
        );
    }
}

#[test]
fn docx_nomi_nello_zip_e_cdata() {
    // il dato dentro CDATA e il dato nel NOME di una parte non devono sopravvivere in silenzio
    let body = format!(
        r#"<w:p><w:r><w:t><![CDATA[CF {}]]></w:t></w:r></w:p>"#,
        td::CF
    );
    let bytes = docx_with(&body, vec![]);
    let d = tmp("docx_cdata");
    let p = d.join("c.docx");
    std::fs::write(&p, &bytes).unwrap();
    if let Ok((_, res)) = run(&p) {
        assert!(
            !zip_text(&res.output).contains(td::CF),
            "CDATA non oscurato"
        );
    }
    let leftovers: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("anonimizzato"))
        .collect();
    for l in leftovers {
        assert!(!zip_text(&l.path()).contains(td::CF));
    }

    let bytes = docx_with(
        "<w:p><w:r><w:t>CF RSSMRA85T10A562S</w:t></w:r></w:p>",
        vec![("word/media/RSSMRA85T10A562S.png", td::immagine_png())],
    );
    let p = d.join("nome.docx");
    std::fs::write(&p, &bytes).unwrap();
    if let Ok((_, res)) = run(&p) {
        let names: Vec<String> = zip_entries(&res.output).into_iter().map(|e| e.0).collect();
        assert!(
            !names.iter().any(|n| n.contains(td::CF)),
            "nome di parte con il CF rimasto: {names:?}"
        );
    }
}

#[test]
fn docx_voci_duplicate_nello_zip() {
    // due voci word/document.xml: la seconda non deve passare intatta
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default();
    let doc = |t: &str| {
        format!(
            r#"<?xml version="1.0"?><w:document {NS}><w:body><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:body></w:document>"#
        )
    };
    for (n, data) in [
        ("[Content_Types].xml", CT.to_string()),
        ("word/document.xml", doc("pubblico")),
        ("word/document.xmX", doc(&format!("CF {}", td::CF))),
    ] {
        w.start_file(n, opt).unwrap();
        w.write_all(data.as_bytes()).unwrap();
    }
    let mut bytes = w.finish().unwrap().into_inner();
    // la libreria rifiuta i duplicati: rinomina la seconda voce nei byte (intestazioni locale e centrale)
    let (from, to) = (b"word/document.xmX", b"word/document.xml");
    for i in 0..bytes.len() - from.len() {
        if &bytes[i..i + from.len()] == from {
            bytes[i..i + from.len()].copy_from_slice(to);
        }
    }
    let d = tmp("docx_dup");
    let p = d.join("dup.docx");
    std::fs::write(&p, &bytes).unwrap();
    if let Ok((_, res)) = run(&p) {
        assert!(!zip_text(&res.output).contains(td::CF));
    }
}

#[test]
fn docx_xml_profondo_e_entita_rifiutati() {
    let d = tmp("docx_xml");
    let deep = format!("{}{}", "<w:p>".repeat(20000), "</w:p>".repeat(20000));
    let ent = "<w:p><w:r><w:t>&lol9;</w:t></w:r></w:p>";
    for (n, body) in [("deep.docx", deep.as_str()), ("ent.docx", ent)] {
        let p = d.join(n);
        std::fs::write(&p, docx_with(body, vec![])).unwrap();
        assert!(scan(&p).is_err(), "{n} accettato");
    }
}

#[test]
fn docx_protetto_da_password_messaggio_chiaro() {
    // un .docx cifrato e' un contenitore OLE (D0 CF 11 E0), non uno ZIP
    let d = tmp("docx_pwd");
    let p = d.join("p.docx");
    let mut b = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    b.extend_from_slice(&[0u8; 600]);
    std::fs::write(&p, b).unwrap();
    let e = scan(&p).expect_err("OLE accettato");
    let m = e.to_string().to_lowercase();
    assert!(
        m.contains("password") || m.contains("protett"),
        "messaggio poco utile: {m}"
    );
}

// --------------------------------------------------------------- immagini

fn png_chunk(ty: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = (data.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(ty);
    v.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(ty);
    crc.update(data);
    v.extend_from_slice(&crc.sum().to_be_bytes());
    v
}

#[test]
fn png_con_chunk_di_testo_e_dati_dopo_iend() {
    use anonimizza::logica::immagine::strip_metadata;
    let base = td::immagine_png();
    // inserisce tEXt, un chunk privato e dati dopo IEND
    let mut png = base[..8].to_vec();
    png.extend_from_slice(&base[8..8 + 25]); // IHDR
    png.extend_from_slice(&png_chunk(
        b"tEXt",
        format!("Author\0{}", td::NOME).as_bytes(),
    ));
    png.extend_from_slice(&png_chunk(
        b"prVt",
        format!("privato {}", td::CF).as_bytes(),
    ));
    png.extend_from_slice(&png_chunk(b"iCCP", format!("{}\0\0", td::NOME).as_bytes()));
    png.extend_from_slice(&base[8 + 25..]);
    png.extend_from_slice(format!("CODA {}", td::CF).as_bytes());
    let clean = strip_metadata(&png);
    let s = String::from_utf8_lossy(&clean);
    for v in [td::NOME, td::CF, "CODA"] {
        assert!(!s.contains(v), "PNG: resta {v}");
    }
    assert!(logica::immagine::decode(&clean).is_ok());
}

#[test]
fn jpeg_con_commento_e_dati_dopo_eoi() {
    use anonimizza::logica::immagine::strip_metadata;
    let base = td::immagine_jpg_con_exif();
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xFE];
    let com = format!("Autore {}", td::NOME);
    jpg.extend_from_slice(&((com.len() + 2) as u16).to_be_bytes());
    jpg.extend_from_slice(com.as_bytes());
    jpg.extend_from_slice(&base[2..]);
    jpg.extend_from_slice(format!("CODA {}", td::CF).as_bytes());
    let clean = strip_metadata(&jpg);
    let s = String::from_utf8_lossy(&clean);
    for v in [td::NOME, td::CF, "CODA", "GPS"] {
        assert!(!s.contains(v), "JPEG: resta {v}");
    }
    assert!(logica::immagine::decode(&clean).is_ok());
}

fn finding_pixels(rect: [u32; 4]) -> Finding {
    Finding {
        kind: Kind::CodiceFiscale,
        text: td::CF.to_string(),
        before: String::new(),
        after: String::new(),
        page: 1,
        loc: Loc::Pixels { rect },
        include: true,
    }
}

#[test]
fn immagine_pixel_annerito_e_metadati_assenti() {
    let d = tmp("img");
    for (n, bytes) in [
        ("a.png", td::immagine_png()),
        ("a.jpg", td::immagine_jpg_con_exif()),
    ] {
        let p = d.join(n);
        std::fs::write(&p, &bytes).unwrap();
        let rect = [10, 10, 120, 40];
        let rep = ScanReport {
            findings: vec![finding_pixels(rect)],
            pages: 1,
            ..Default::default()
        };
        let res = logica::apply(&p, &rep, &opts(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let out = std::fs::read(&res.output).unwrap();
        for v in ["GPS", "Exif", "XMP", "tEXt", "iTXt", "eXIf", "Comment"] {
            assert!(!String::from_utf8_lossy(&out).contains(v), "{n}: resta {v}");
        }
        let img = logica::immagine::decode(&out).unwrap().to_rgb8();
        let (mut max, mut cnt) = (0u8, 0u32);
        for y in 12..38 {
            for x in 12..118 {
                max = max.max(img.get_pixel(x, y)[0]);
                cnt += 1;
            }
        }
        assert!(cnt > 0 && max < 30, "{n}: pixel non annerito (max {max})");
        assert_eq!(std::fs::read(&p).unwrap(), bytes, "originale modificato");
    }
}

#[test]
fn immagini_con_dimensioni_assurde_rifiutate_subito() {
    let d = tmp("img_big");
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&100_000u32.to_be_bytes());
    ihdr.extend_from_slice(&100_000u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0, 0, 0, 1]));
    png.extend_from_slice(&png_chunk(b"IEND", &[]));
    let p = d.join("big.png");
    std::fs::write(&p, &png).unwrap();
    let t = std::time::Instant::now();
    let e = scan(&p);
    assert!(t.elapsed().as_secs() < 5);
    // senza OCR non decodifica nemmeno: se decodifica deve rifiutare
    if let Err(e) = e {
        assert!(!e.to_string().is_empty());
    }
    let img = logica::immagine::decode(&png);
    assert!(img.is_err(), "immagine 100000x100000 decodificata");
}

// ------------------------------------------------------------ nomi e file

#[test]
fn percorso_con_accenti_spazi_e_collisioni() {
    let d = tmp("nomi").join("Ufficio Città è 5 - Perché");
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("Fattura n° 5 àèì.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    let (_, r1) = run(&p).unwrap();
    assert_eq!(
        r1.output.file_name().unwrap().to_string_lossy(),
        "Fattura n° 5 àèì_anonimizzato.pdf"
    );
    // una copia gia' esistente (di altri) non viene toccata
    let mine = std::fs::read(&r1.output).unwrap();
    let (_, r2) = run(&p).unwrap();
    let (_, r3) = run(&p).unwrap();
    assert!(r2
        .output
        .to_string_lossy()
        .ends_with("_anonimizzato (2).pdf"));
    assert!(r3
        .output
        .to_string_lossy()
        .ends_with("_anonimizzato (3).pdf"));
    assert_eq!(std::fs::read(&r1.output).unwrap(), mine);
    // file gia' anonimizzato: nessun dato trovato, nessun errore
    let rep = scan(&r1.output).unwrap();
    assert!(rep
        .findings
        .iter()
        .all(|f| f.kind == Kind::Importo || !f.include || f.kind == Kind::Telefono));
    let before = std::fs::read(&p).unwrap();
    assert_eq!(before, td::pdf_fattura());
    // nessun file temporaneo rimasto
    for e in std::fs::read_dir(&d).unwrap() {
        let n = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(
            !n.ends_with(".parte") && !n.ends_with(".tmp"),
            "residuo: {n}"
        );
    }
}

#[cfg(windows)]
#[test]
fn file_aperto_da_altro_programma_errore_chiaro() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = tmp("bloccato");
    let p = d.join("b.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    // accesso esclusivo: share_mode(0), come Word/Excel con un file aperto in scrittura
    let _lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&p)
        .unwrap();
    let e = scan(&p).expect_err("file bloccato accettato");
    assert!(!e.to_string().is_empty());
    assert_eq!(
        std::fs::read_dir(&d).unwrap().count(),
        1,
        "creato un file di uscita"
    );
}

// ------------------------------------------------------- privacy e log

#[test]
fn impostazioni_e_journal_senza_dati_personali() {
    let d = tmp("privacy");
    std::env::set_var("ANONIMIZZA_APPDATA", &d);
    let mut s = anonimizza::settings::Settings {
        nomi: td::NOME.to_string(),
        ..Default::default()
    };
    anonimizza::settings::save(&s).unwrap();
    let cfg = std::fs::read_to_string(anonimizza::settings::settings_path()).unwrap();
    assert!(!cfg.contains("Rossi"), "nome salvato senza consenso: {cfg}");
    s.ricorda_nomi = true;
    anonimizza::settings::save(&s).unwrap();
    assert!(
        std::fs::read_to_string(anonimizza::settings::settings_path())
            .unwrap()
            .contains("Rossi")
    );
    s.ricorda_nomi = false;
    anonimizza::settings::save(&s).unwrap();
    assert!(
        !std::fs::read_to_string(anonimizza::settings::settings_path())
            .unwrap()
            .contains("Rossi"),
        "nome rimasto dopo la disattivazione"
    );
    // journal: solo percorsi
    let work = tmp("privacy_work");
    let p = work.join("f.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    let (_, res) = run(&p).unwrap();
    anonimizza::journal::record("anonimizzazione", std::slice::from_ref(&res.output)).unwrap();
    let j = std::fs::read_to_string(anonimizza::journal::journal_path()).unwrap();
    for v in [td::CF, td::NOME, td::IBAN, td::EMAIL, "Rossi"] {
        assert!(!j.contains(v), "journal contiene {v}");
    }
    // nessun residuo nella cartella dei dati
    for e in std::fs::read_dir(&d).unwrap() {
        let n = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(!n.ends_with(".tmp"), "residuo {n}");
    }
}

#[test]
fn undo_non_cancella_file_non_creati_dal_programma() {
    let d = tmp("undo");
    std::env::set_var("ANONIMIZZA_APPDATA", &d);
    let innocent = d.join("documento_importante.docx");
    std::fs::write(&innocent, b"da non cancellare").unwrap();
    anonimizza::journal::record("anonimizzazione", std::slice::from_ref(&innocent)).unwrap();
    let _ = anonimizza::journal::undo_last();
    assert!(
        innocent.exists(),
        "undo ha cancellato un file che non e' una copia anonimizzata"
    );
}

// ------------------------------------------------------------ rilevamento

#[test]
fn rilevamento_non_ha_tempi_esplosivi() {
    let det = opts().detector().unwrap();
    let t = std::time::Instant::now();
    let hostile = [
        "via a ".repeat(200_000),
        "0".repeat(2_000_000),
        "a@".repeat(500_000),
        "IT60 ".repeat(300_000),
        " 12 34 56 78 ".repeat(150_000),
    ];
    for h in &hostile {
        let _ = det.find(h);
    }
    assert!(
        t.elapsed().as_secs() < 60,
        "rilevamento troppo lento: {:?}",
        t.elapsed()
    );
}

#[test]
fn elenco_nomi_enorme_non_manda_in_panico() {
    let names: Vec<String> = (0..20_000).map(|i| format!("Nome{i} Cognome{i}")).collect();
    let r = anonimizza::logica::rilevamento::Detector::new(&[Kind::Nome], &names);
    if let Ok(d) = r {
        let _ = d.find("Nome5 Cognome5");
    }
}

// ------------------------------------------------------------------ CLI

#[test]
fn cli_solo_elenco_non_apre_finestre_e_maschera() {
    let d = tmp("cli");
    let p = d.join("f.pdf");
    std::fs::write(&p, td::pdf_fattura()).unwrap();
    // ANONIMIZZA_CLI=1 forza la modalita' testuale: mai finestra
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_anonimizza"))
        .arg(&p)
        .arg("--solo-elenco")
        .env("ANONIMIZZA_CLI", "1")
        .env("ANONIMIZZA_APPDATA", d.join("appdata"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{text}");
    assert!(
        !text.contains(td::CF) && !text.contains(td::IBAN) && !text.contains(td::EMAIL),
        "dati in chiaro nell'output: {text}"
    );
    assert_eq!(
        std::fs::read_dir(&d)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_file())
            .count(),
        1
    );
}

/// Regressione: dopo che un thread di lavoro termina, l'OCR deve funzionare
/// ancora in un nuovo thread (prima: ACCESS_VIOLATION alla seconda analisi).
#[test]
fn ocr_sopravvive_alla_fine_dei_thread_di_lavoro() {
    if anonimizza::docengine::ocr::ocr_status().is_err() {
        return;
    }
    let img = image::DynamicImage::ImageRgb8(td::immagine_rgb()).to_rgba8();
    for _ in 0..3 {
        let i = img.clone();
        std::thread::spawn(move || {
            let _ = anonimizza::docengine::ocr::ocr_status();
            anonimizza::docengine::ocr::recognize(&i).unwrap();
        })
        .join()
        .expect("OCR fallito dopo la fine di un thread");
    }
}
