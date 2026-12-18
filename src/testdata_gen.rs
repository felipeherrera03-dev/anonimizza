//! Generatore dei file di prova. Tutti i dati personali sono FINTI e
//! costruiti qui (codici con checksum valido ma inesistenti): niente
//! documenti reali. Usato da `genera_testdata` e dai test.

use crate::docengine::fonts::HELV;
use image::RgbImage;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::io::Write;
use std::path::Path;

pub const NOME: &str = "Mario Rossi";
pub const CF: &str = "RSSMRA85T10A562S";
pub const PIVA: &str = "12345678903";
pub const IBAN: &str = "IT60 X054 2811 1010 0000 0123 456";
pub const EMAIL: &str = "mario.rossi@example.it";
pub const TEL: &str = "333 1234567";
pub const INDIRIZZO: &str = "Via Giuseppe Garibaldi, 45/A, 20121 Milano (MI)";
pub const TARGA: &str = "AB123CD";
pub const TESTO_PUBBLICO: &str = "Grazie per la fiducia accordata";

// ------------------------------------------------------------ font 5x7

fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ',' => [0, 0, 0, 0, 0x0C, 0x04, 0x08],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        ':' => [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        _ => [0; 7],
    }
}

/// Immagine bianca con righe di testo. Usa Arial di Windows se presente
/// (l'OCR legge meglio), altrimenti il font 5x7 a blocchi.
pub fn render_text(lines: &[&str], scale: u32, width: u32, height: u32) -> RgbImage {
    if let Some(img) = render_ttf(lines, scale, width, height) {
        return img;
    }
    render_blocks(lines, scale, width, height)
}

fn render_ttf(lines: &[&str], scale: u32, width: u32, height: u32) -> Option<RgbImage> {
    use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
    let data = std::fs::read(r"C:\Windows\Fonts\arial.ttf").ok()?;
    let font = FontRef::try_from_slice(&data).ok()?;
    let px = PxScale::from(8.0 * scale as f32);
    let sf = font.as_scaled(px);
    let mut img = RgbImage::from_pixel(width, height, image::Rgb([255, 255, 255]));
    let mut y = 3.0 * scale as f32 + sf.ascent();
    for line in lines {
        let mut x = 3.0 * scale as f32;
        for ch in line.chars() {
            let id = font.glyph_id(ch);
            let g = id.with_scale_and_position(px, point(x, y));
            x += sf.h_advance(id);
            if let Some(o) = font.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, c| {
                    let (ix, iy) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
                    if ix >= 0 && iy >= 0 && (ix as u32) < width && (iy as u32) < height {
                        let v = (255.0 - c * 235.0) as u8;
                        let p = img.get_pixel_mut(ix as u32, iy as u32);
                        let v = v.min(p[0]);
                        *p = image::Rgb([v, v, v]);
                    }
                });
            }
        }
        y += 12.0 * scale as f32;
    }
    Some(img)
}

fn render_blocks(lines: &[&str], scale: u32, width: u32, height: u32) -> RgbImage {
    let mut img = RgbImage::from_pixel(width, height, image::Rgb([255, 255, 255]));
    let mut y0 = 3 * scale;
    for line in lines {
        let mut x0 = 3 * scale;
        for ch in line.chars() {
            let g = glyph(ch);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..5u32 {
                    if bits & (1 << (4 - col)) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let (x, y) = (x0 + col * scale + dx, y0 + row as u32 * scale + dy);
                                if x < width && y < height {
                                    img.put_pixel(x, y, image::Rgb([20, 20, 20]));
                                }
                            }
                        }
                    }
                }
            }
            x0 += 6 * scale;
        }
        y0 += 12 * scale;
    }
    img
}

fn righe_documento() -> Vec<String> {
    vec![
        "DOCUMENTO DI IDENTITA".to_string(),
        format!("INTESTATARIO {}", NOME.to_uppercase()),
        format!("CODICE FISCALE {CF}"),
        format!("IBAN {}", IBAN.replace(' ', "")),
        format!("EMAIL {EMAIL}"),
        format!("TEL {TEL}"),
        TESTO_PUBBLICO.to_uppercase(),
    ]
}

pub fn immagine_rgb() -> RgbImage {
    let righe = righe_documento();
    let refs: Vec<&str> = righe.iter().map(|s| s.as_str()).collect();
    render_text(&refs, 6, 1600, 12 * 6 * 8 + 60)
}

pub fn immagine_png() -> Vec<u8> {
    crate::logica::immagine::encode(&immagine_rgb(), crate::logica::immagine::Format::Png)
        .unwrap_or_default()
}

/// JPEG con un APP1 "EXIF" finto che contiene una posizione GPS finta.
pub fn immagine_jpg_con_exif() -> Vec<u8> {
    let jpg =
        crate::logica::immagine::encode(&immagine_rgb(), crate::logica::immagine::Format::Jpeg)
            .unwrap_or_default();
    let payload = b"Exif\0\0GPSLatitude=45.4642 GPSLongitude=9.1900 Autore=Mario Rossi";
    let len = (payload.len() + 2) as u16;
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(payload);
    out.extend_from_slice(&jpg[2..]);
    out
}

// ---------------------------------------------------------------- PDF

fn op(name: &str, operands: Vec<Object>) -> Operation {
    Operation::new(name, operands)
}
fn s(text: &str) -> Object {
    Object::String(text.as_bytes().to_vec(), StringFormat::Literal)
}
fn name(n: &str) -> Object {
    Object::Name(n.as_bytes().to_vec())
}
fn r(v: f64) -> Object {
    Object::Real(v)
}

fn helvetica(doc: &mut Document) -> ObjectId {
    let widths: Vec<Object> = HELV.iter().map(|w| Object::Integer(*w as i64)).collect();
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding", "FirstChar" => 32, "LastChar" => 126,
        "Widths" => Object::Array(widths),
    })
}

fn stream(doc: &mut Document, dict: Dictionary, ops: Vec<Operation>) -> ObjectId {
    let bytes = Content { operations: ops }.encode().unwrap_or_default();
    let mut st = Stream::new(dict, bytes);
    let _ = st.compress();
    doc.add_object(Object::Stream(st))
}

fn line(x: f64, y: f64, body: Vec<Operation>) -> Vec<Operation> {
    let mut v = vec![
        op("BT", vec![]),
        op("Tf", vec![name("F1"), r(11.0)]),
        op("Td", vec![r(x), r(y)]),
    ];
    v.extend(body);
    v.push(op("ET", vec![]));
    v
}

/// Fattura finta: Tj, TJ con crenatura, `'`, valori spezzati tra operatori,
/// Form XObject, `/ActualText`, annotazione, Info, XMP e un font Type0.
pub fn pdf_fattura() -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let f1 = helvetica(&mut doc);
    // Form XObject con testo
    let form_ops = line(
        0.0,
        0.0,
        vec![op("Tj", vec![s(&format!("Rif. cliente: {EMAIL}"))])],
    );
    let form_res = dictionary! { "Font" => dictionary! { "F1" => f1 } };
    let form_id = stream(
        &mut doc,
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 400.into(), 20.into()], "Resources" => form_res },
        form_ops,
    );
    let mut ops: Vec<Operation> = Vec::new();
    ops.extend(line(
        50.0,
        790.0,
        vec![op("Tj", vec![s("FATTURA N. 2024/001")])],
    ));
    ops.push(op(
        "BDC",
        vec![
            name("Span"),
            Object::Dictionary(dictionary! { "ActualText" => Object::string_literal(NOME) }),
        ],
    ));
    ops.extend(line(
        50.0,
        760.0,
        vec![op("Tj", vec![s(&format!("Cliente: {NOME}"))])],
    ));
    ops.push(op("EMC", vec![]));
    // CF spezzato in due elementi TJ con crenatura
    ops.extend(line(
        50.0,
        740.0,
        vec![op(
            "TJ",
            vec![Object::Array(vec![
                s("Codice fiscale: RSSMR"),
                Object::Integer(-30),
                s("A85T10A562S"),
            ])],
        )],
    ));
    ops.extend(line(
        50.0,
        720.0,
        vec![op("Tj", vec![s(&format!("P.IVA {PIVA}"))])],
    ));
    // IBAN spezzato in due operatori Tj
    ops.extend(line(
        50.0,
        700.0,
        vec![
            op("Tj", vec![s("IBAN IT60 X054 2811")]),
            op("Tj", vec![s(" 1010 0000 0123 456")]),
        ],
    ));
    ops.extend(line(
        50.0,
        680.0,
        vec![op("Tj", vec![s(&format!("Email: {EMAIL}"))])],
    ));
    ops.extend(line(
        50.0,
        660.0,
        vec![op("Tj", vec![s(&format!("Tel. {TEL}"))])],
    ));
    ops.extend(line(
        50.0,
        640.0,
        vec![
            op("TL", vec![r(14.0)]),
            op("Tj", vec![s(&format!("Residenza: {INDIRIZZO}"))]),
            op("'", vec![s(&format!("Targa {TARGA}"))]),
        ],
    ));
    ops.extend(line(
        50.0,
        600.0,
        vec![op("Tj", vec![s("Importo totale: EUR 1.250,00")])],
    ));
    ops.extend(line(50.0, 580.0, vec![op("Tj", vec![s(TESTO_PUBBLICO)])]));
    ops.push(op("q", vec![]));
    ops.push(op(
        "cm",
        vec![r(1.0), r(0.0), r(0.0), r(1.0), r(50.0), r(550.0)],
    ));
    ops.push(op("Do", vec![name("Fm1")]));
    ops.push(op("Q", vec![]));
    let content1 = stream(&mut doc, Dictionary::new(), ops);

    // Annotazione con testo personale
    let annot = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Text",
        "Rect" => vec![10.into(), 10.into(), 30.into(), 30.into()],
        "Contents" => Object::string_literal(format!("Nota: {NOME} tel {TEL}")),
    });
    let page1 = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content1,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => f1 }, "XObject" => dictionary! { "Fm1" => form_id } },
        "Annots" => vec![Object::Reference(annot)],
    });

    // Pagina 2: font Type0 Identity-H con ToUnicode (codice = Unicode)
    let cmap = b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n1 beginbfrange <0020> <007E> <0020> endbfrange\nendcmap end end";
    let tounicode = doc.add_object(Object::Stream(Stream::new(
        Dictionary::new(),
        cmap.to_vec(),
    )));
    let cid = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "Arial",
        "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 },
        "DW" => 600,
    });
    let f2 = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "Arial", "Encoding" => "Identity-H",
        "DescendantFonts" => vec![Object::Reference(cid)], "ToUnicode" => tounicode,
    });
    let hex: Vec<u8> = format!("Pagina 2 - CF {CF} font CID")
        .chars()
        .flat_map(|c| [0u8, c as u8])
        .collect();
    let ops2 = vec![
        op("BT", vec![]),
        op("Tf", vec![name("F2"), r(12.0)]),
        op("Td", vec![r(50.0), r(780.0)]),
        op("Tj", vec![Object::String(hex, StringFormat::Hexadecimal)]),
        op("ET", vec![]),
    ];
    let content2 = stream(&mut doc, Dictionary::new(), ops2);
    let page2 = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content2,
        "Resources" => dictionary! { "Font" => dictionary! { "F2" => f2 } },
    });
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! {
        "Type" => "Pages", "Kids" => vec![Object::Reference(page1), Object::Reference(page2)], "Count" => 2,
    }));
    let xmp = format!("<?xpacket begin=''?><x:xmpmeta xmlns:x='adobe:ns:meta/'><dc:creator>{NOME}</dc:creator></x:xmpmeta><?xpacket end='w'?>");
    let meta = doc.add_object(Object::Stream(Stream::new(
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        xmp.into_bytes(),
    )));
    let catalog = doc
        .add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id, "Metadata" => meta });
    let info = doc.add_object(dictionary! {
        "Author" => Object::string_literal(NOME), "Title" => Object::string_literal(format!("Fattura {NOME}")),
        "Producer" => Object::string_literal("Generatore di prova"),
    });
    doc.trailer.set("Root", catalog);
    doc.trailer.set("Info", info);
    let mut out = Vec::new();
    let _ = doc.save_to(&mut out);
    out
}

/// Pagina scansionata: solo immagine JPEG (nessun testo), opzionalmente con
/// uno strato di testo invisibile (render mode 3) come nei PDF "ricercabili".
pub fn pdf_scansione(strato_testo: bool) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let righe = righe_documento();
    let refs: Vec<&str> = righe.iter().map(|x| x.as_str()).collect();
    let img = render_text(&refs, 6, 1600, 2264);
    let jpg = crate::logica::immagine::encode(&img, crate::logica::immagine::Format::Jpeg)
        .unwrap_or_default();
    let image_id = doc.add_object(Object::Stream(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 1600, "Height" => 2264,
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
        jpg,
    )));
    let f1 = helvetica(&mut doc);
    let mut ops = vec![
        op("q", vec![]),
        op(
            "cm",
            vec![r(595.0), r(0.0), r(0.0), r(842.0), r(0.0), r(0.0)],
        ),
        op("Do", vec![name("Im1")]),
        op("Q", vec![]),
    ];
    if strato_testo {
        ops.extend(vec![
            op("BT", vec![]),
            op("Tr", vec![Object::Integer(3)]),
            op("Tf", vec![name("F1"), r(10.0)]),
            op("Td", vec![r(20.0), r(700.0)]),
            op(
                "Tj",
                vec![s(&format!(
                    "CODICE FISCALE {CF} strato di testo invisibile della scansione"
                ))],
            ),
            op("ET", vec![]),
        ]);
    }
    let content = stream(&mut doc, Dictionary::new(), ops);
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content,
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => image_id }, "Font" => dictionary! { "F1" => f1 } },
    });
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    let _ = doc.save_to(&mut out);
    out
}

/// PDF con `n` pagine di testo (per la misura delle prestazioni).
pub fn pdf_molte_pagine(n: usize) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let f1 = helvetica(&mut doc);
    let mut kids = Vec::new();
    for p in 0..n {
        let mut ops = Vec::new();
        for k in 0..40 {
            let text = if k % 8 == 0 {
                format!("Pagina {p} riga {k} CF {CF} email {EMAIL}")
            } else {
                format!("Pagina {p} riga {k} testo ordinario di una relazione senza dati sensibili")
            };
            ops.extend(line(
                40.0,
                800.0 - k as f64 * 18.0,
                vec![op("Tj", vec![s(&text)])],
            ));
        }
        let c = stream(&mut doc, Dictionary::new(), ops);
        kids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => c, "Resources" => dictionary! { "Font" => dictionary! { "F1" => f1 } },
        })));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => Object::Array(kids), "Count" => n as i64 },
        ),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    let _ = doc.save_to(&mut out);
    out
}

// --------------------------------------------------------------- DOCX

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;

pub fn zip_bytes(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (n, d) in entries {
        if w.start_file(*n, opt).is_ok() {
            let _ = w.write_all(d);
        }
    }
    w.finish().map(|c| c.into_inner()).unwrap_or_default()
}

fn docx_base(document_xml: String, extra: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut e: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/><Override PartName="/docProps/custom.xml" ContentType="application/vnd.openxmlformats-officedocument.custom-properties+xml"/></Types>"#.to_vec()),
        ("_rels/.rels", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties" Target="docProps/custom.xml"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail" Target="docProps/thumbnail.jpeg"/></Relationships>"#.to_vec()),
        ("docProps/core.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Contratto {NOME}</dc:title><dc:creator>{NOME}</dc:creator><cp:lastModifiedBy>{NOME}</cp:lastModifiedBy></cp:coreProperties>"#).into_bytes()),
        ("docProps/app.xml", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Company>Rossi SRL</Company></Properties>"#.to_vec()),
        ("docProps/custom.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties"><property name="cliente"><lpwstr>{NOME}</lpwstr></property></Properties>"#).into_bytes()),
        ("docProps/thumbnail.jpeg", crate::logica::immagine::encode(&immagine_rgb(), crate::logica::immagine::Format::Jpeg).unwrap_or_default()),
        ("word/document.xml", document_xml.into_bytes()),
    ];
    e.extend(extra);
    zip_bytes(&e)
}

pub fn docx_contratto() -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>
<w:p><w:r><w:t>CONTRATTO DI PRESTAZIONE</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Il sig. Mario </w:t></w:r><w:r><w:t>Ros</w:t></w:r><w:r><w:t>si</w:t></w:r><w:r><w:t xml:space="preserve">, codice fiscale RSSMRA85</w:t></w:r><w:r><w:t xml:space="preserve">T10A562S, residente in {INDIRIZZO}.</w:t></w:r></w:p>
<w:p><w:ins w:id="1" w:author="{NOME}" w:date="2024-01-01T00:00:00Z"><w:r><w:t>Testo inserito con P.IVA {PIVA}</w:t></w:r></w:ins></w:p>
<w:p><w:del w:id="2" w:author="{NOME}" w:date="2024-01-01T00:00:00Z"><w:r><w:delText>Vecchio IBAN IT60X0542811101000000123456</w:delText></w:r></w:del><w:r><w:t>{TESTO_PUBBLICO}.</w:t></w:r></w:p>
<w:p><w:commentRangeStart w:id="0"/><w:r><w:t xml:space="preserve">Contatto: </w:t></w:r><w:hyperlink r:id="rId5"><w:r><w:t>{EMAIL}</w:t></w:r></w:hyperlink><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Telefono</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>{TEL}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t xml:space="preserve">Importo: </w:t></w:r><w:r><w:t>€ 1.250,00</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>Targa {TARGA}</w:t></w:r></w:p>
<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1000000" cy="500000"/><wp:docPr id="1" name="Immagine Mario Rossi" descr="Foto di Mario Rossi"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="mario_rossi.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId6"/></pic:blipFill><pic:spPr/></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
<w:sdt><w:sdtPr><w:dataBinding w:xpath="/root/email" w:storeItemID="{{00000000-0000-0000-0000-000000000001}}"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>Campo collegato</w:t></w:r></w:p></w:sdtContent></w:sdt>
<w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:footerReference w:type="default" r:id="rId3"/></w:sectPr></w:body></w:document>"#
    );
    docx_base(
        doc,
        vec![
            ("word/header1.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:hdr {NS}><w:p><w:r><w:t>Studio {NOME} - Tel. 02 1234567</w:t></w:r></w:p></w:hdr>"#).into_bytes()),
            ("word/footer1.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:ftr {NS}><w:p><w:r><w:t>Riservato - {EMAIL}</w:t></w:r></w:p></w:ftr>"#).into_bytes()),
            ("word/comments.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:comments {NS}><w:comment w:id="0" w:author="{NOME}"><w:p><w:r><w:t>Verificare IBAN IT60X0542811101000000123456</w:t></w:r></w:p></w:comment></w:comments>"#).into_bytes()),
            ("word/people.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><w15:people xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:person w15:author="{NOME}"/></w15:people>"#).into_bytes()),
            ("word/settings.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:settings {NS}><w:docVars><w:docVar w:name="cliente" w:val="{NOME}"/></w:docVars></w:settings>"#).into_bytes()),
            ("customXml/item1.xml", format!("<root><email>{EMAIL}</email></root>").into_bytes()),
            ("word/media/image1.png", immagine_png()),
            ("word/_rels/document.xml.rels", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/><Relationship Id="rId4" Type="http://schemas.microsoft.com/office/2011/relationships/people" Target="people.xml"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="mailto:{EMAIL}" TargetMode="External"/><Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/></Relationships>"#).into_bytes()),
        ],
    )
}

/// DOCX ostili per i test di sicurezza.
pub fn docx_zip_bomb() -> Vec<u8> {
    let big = vec![b'a'; 300 * 1024 * 1024];
    docx_base(
        "<w:document/>".to_string(),
        vec![("word/media/bomba.bin", big)],
    )
}

pub fn docx_zip_slip() -> Vec<u8> {
    docx_base(
        "<w:document/>".to_string(),
        vec![("../../evil.txt", b"evil".to_vec())],
    )
}

pub fn docx_con_dtd() -> Vec<u8> {
    docx_base(
        r#"<?xml version="1.0"?><!DOCTYPE w:document [<!ENTITY xxe SYSTEM "file:///C:/Windows/win.ini">]><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>&xxe;</w:t></w:r></w:p></w:body></w:document>"#.to_string(),
        vec![],
    )
}

/// Scrive tutti i file di prova in `dir`.
pub fn write_all(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("pdf_fattura.pdf"), pdf_fattura())?;
    std::fs::write(dir.join("pdf_scansione.pdf"), pdf_scansione(false))?;
    std::fs::write(
        dir.join("pdf_scansione_ricercabile.pdf"),
        pdf_scansione(true),
    )?;
    std::fs::write(dir.join("docx_contratto.docx"), docx_contratto())?;
    std::fs::write(dir.join("immagine_documento.png"), immagine_png())?;
    std::fs::write(dir.join("immagine_documento.jpg"), immagine_jpg_con_exif())?;
    Ok(())
}
