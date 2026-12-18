//! Immagini: limiti prima della decodifica, oscuramento dei pixel,
//! ricodifica senza metadati, ricerca dei dati nelle parole dell'OCR.

use crate::docengine::ocr::{self, OcrLine};
use crate::logica::rilevamento::{Detector, Kind};
use anyhow::{bail, Context, Result};
use image::{DynamicImage, ImageDecoder, ImageEncoder, RgbImage};
use std::io::Cursor;

pub const MAX_PIXELS: u64 = 120_000_000;
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
}

pub fn sniff(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(Format::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else {
        None
    }
}

/// Decodifica con limite sui pixel (letto dall'intestazione) e orientamento EXIF applicato.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    if bytes.len() as u64 > MAX_BYTES {
        bail!("immagine troppo grande");
    }
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("formato immagine non riconosciuto")?;
    let mut dec = reader
        .into_decoder()
        .map_err(|_| anyhow::anyhow!("immagine danneggiata o formato non supportato"))?;
    let (w, h) = dec.dimensions();
    if (w as u64) * (h as u64) > MAX_PIXELS {
        bail!("immagine con troppi pixel ({w}x{h}): rifiutata per sicurezza");
    }
    let orient = dec
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img =
        DynamicImage::from_decoder(dec).map_err(|_| anyhow::anyhow!("immagine danneggiata"))?;
    img.apply_orientation(orient);
    Ok(img)
}

/// Annerisce i riquadri `[x0,y0,x1,y1]` (pixel).
pub fn blacken(img: &mut RgbImage, rects: &[[u32; 4]]) {
    let (w, h) = img.dimensions();
    for r in rects {
        for y in r[1].min(h)..r[3].min(h) {
            for x in r[0].min(w)..r[2].min(w) {
                img.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
    }
}

pub fn encode(img: &RgbImage, fmt: Format) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match fmt {
        Format::Png => {
            image::codecs::png::PngEncoder::new(&mut out).write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
        Format::Jpeg => {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
    }
    Ok(out)
}

/// Rettangoli dei dati trovati nelle parole riconosciute dall'OCR.
#[derive(Debug, Clone)]
pub struct OcrHit {
    pub kind: Kind,
    pub text: String,
    pub rect: [u32; 4],
}

pub fn hits_from_ocr(lines: &[OcrLine], det: &Detector, size: (u32, u32)) -> Vec<OcrHit> {
    let mut out = Vec::new();
    for line in lines {
        let mut text = String::new();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut used: Vec<Option<Kind>> = vec![None; line.words.len()];
        for w in &line.words {
            if !text.is_empty() {
                text.push(' ');
            }
            let s = text.len();
            text.push_str(&repair_cf(&w.text).unwrap_or_else(|| w.text.clone()));
            spans.push((s, text.len()));
        }
        for m in det.find(&text) {
            let ids: Vec<usize> = (0..spans.len())
                .filter(|&i| spans[i].0 < m.end && m.start < spans[i].1)
                .collect();
            if ids.is_empty() {
                continue;
            }
            ids.iter().for_each(|&i| used[i] = Some(m.kind));
            let words = ids.iter().map(|&i| line.words[i].rect);
            out.push(hit(m.kind, &text[m.start..m.end], words, size));
        }
        split_hits(line, det, &mut used, size, &mut out);
    }
    out
}

fn hit(
    kind: Kind,
    text: &str,
    words: impl Iterator<Item = [f64; 4]>,
    size: (u32, u32),
) -> OcrHit {
    let r = words.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, b| {
        [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])]
    });
    let pad = 3.0;
    OcrHit {
        kind,
        text: text.to_string(),
        rect: [
            (r[0] - pad).max(0.0) as u32,
            (r[1] - pad).max(0.0) as u32,
            ((r[2] + pad).ceil() as u32).min(size.0),
            ((r[3] + pad).ceil() as u32).min(size.1),
        ],
    }
}

/// L'OCR spezza spesso un codice in più parole ("RSSMRA80A01 H501 U") o
/// scambia lettere e cifre: riprova unendo parole vicine e correggendo gli
/// scambi, e accetta solo se l'insieme intero è un dato valido.
fn split_hits(
    line: &OcrLine,
    det: &Detector,
    used: &mut [Option<Kind>],
    size: (u32, u32),
    out: &mut Vec<OcrHit>,
) {
    let upper = line
        .words
        .iter()
        .map(|w| w.text.to_uppercase())
        .collect::<Vec<_>>();
    // Partita IVA e targa hanno poco o nessun controllo: si uniscono parole
    // diverse solo se la riga dice di che cosa si tratta.
    let says = |k: &str| upper.iter().any(|w| w.contains(k));
    let (iva, targa) = (says("IVA"), says("TARGA"));
    for i in 0..upper.len() {
        let mut joined = String::new();
        for j in i..upper.len().min(i + 8) {
            joined.push_str(upper[j].trim_matches(|c: char| !c.is_alphanumeric()));
            if joined.len() > 27 {
                break;
            }
            let one = i == j;
            // un codice fiscale ha 7 cifre: parole di sole lettere messe in fila
            // non diventano un codice per via delle correzioni
            let digits = one || joined.chars().filter(char::is_ascii_digit).count() >= 2;
            let candidates = [
                digits.then(|| (Kind::CodiceFiscale, joined.clone())),
                repair_cf(&joined)
                    .filter(|_| digits)
                    .map(|s| (Kind::CodiceFiscale, s)),
                repair_iban(&joined).map(|s| (Kind::Iban, s)),
                repair_piva(&joined)
                    .filter(|_| one || iva)
                    .map(|s| (Kind::PartitaIva, s)),
                repair_targa(&joined)
                    .filter(|_| one || targa)
                    .map(|s| (Kind::Targa, s)),
            ];
            let found = candidates.into_iter().flatten().find(|(kind, s)| {
                det.find(s)
                    .iter()
                    .any(|m| m.kind == *kind && m.start == 0 && m.end == s.len())
            });
            if let Some((kind, s)) = found {
                // già trovato; un dato di altro tipo (es. cifre lette come
                // telefono) invece non deve nascondere il codice intero
                if used[i..=j].contains(&Some(kind)) {
                    break;
                }
                used[i..=j].fill(Some(kind));
                out.push(hit(kind, &s, line.words[i..=j].iter().map(|w| w.rect), size));
                break;
            }
        }
    }
}

fn as_digit(c: char) -> char {
    match c {
        'O' | 'Q' | 'D' => '0',
        'I' | 'L' => '1',
        'Z' => '2',
        'S' => '5',
        'B' => '8',
        'G' => '6',
        x => x,
    }
}

/// IBAN italiano: IT, 2 cifre, 1 lettera, 10 cifre, 12 caratteri liberi.
fn repair_iban(w: &str) -> Option<String> {
    let c: Vec<char> = w.chars().collect();
    if c.len() != 27 || !w.is_ascii() || !matches!(c[0], 'I' | '1' | 'L') || c[1] != 'T' {
        return None;
    }
    let fixed: String = c
        .iter()
        .enumerate()
        .map(|(i, &ch)| match i {
            0 => 'I',
            // nel conto (ultimi 12) l'unico scambio sicuro è la O per lo zero
            2 | 3 | 5..=14 => as_digit(ch),
            15.. if ch == 'O' => '0',
            _ => ch,
        })
        .collect();
    crate::logica::rilevamento::valid_iban(&fixed).then_some(fixed)
}

/// Partita IVA: 11 cifre, di cui al massimo 3 lette come lettere.
fn repair_piva(w: &str) -> Option<String> {
    if !w.is_ascii() || w.len() != 11 || w.chars().filter(char::is_ascii_digit).count() < 8 {
        return None;
    }
    Some(w.chars().map(as_digit).collect())
}

/// Targa AA000AA: al massimo un carattere letto male fra le cifre.
fn repair_targa(w: &str) -> Option<String> {
    let c: Vec<char> = w.chars().collect();
    if c.len() != 7 || c[2..5].iter().filter(|x| x.is_ascii_digit()).count() < 2 {
        return None;
    }
    Some(
        c.iter()
            .enumerate()
            .map(|(i, &ch)| match (i, ch) {
                (2..=4, _) => as_digit(ch),
                (_, '8') => 'B',
                (_, '5') => 'S',
                _ => ch,
            })
            .collect(),
    )
}

pub fn ocr_hits(img: &DynamicImage, det: &Detector) -> Result<Vec<OcrHit>> {
    let rgba = img.to_rgba8();
    let lines = ocr::recognize(&rgba)?;
    Ok(hits_from_ocr(&lines, det, (img.width(), img.height())))
}

/// Toglie EXIF/XMP/commenti da JPEG e chunk di testo da PNG senza ricodificare.
pub fn strip_metadata(bytes: &[u8]) -> Vec<u8> {
    match sniff(bytes) {
        Some(Format::Jpeg) => strip_jpeg(bytes),
        Some(Format::Png) => strip_png(bytes),
        None => bytes.to_vec(),
    }
}

fn strip_jpeg(b: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            break;
        }
        let m = b[i + 1];
        if m == 0xDA {
            break; // inizio dati compressi: copia il resto
        }
        let len = ((b[i + 2] as usize) << 8) | b[i + 3] as usize;
        if len < 2 || i + 2 + len > b.len() {
            return b.to_vec();
        }
        let drop = (0xE1..=0xEF).contains(&m) && m != 0xEE || m == 0xFE;
        if !drop {
            out.extend_from_slice(&b[i..i + 2 + len]);
        }
        i += 2 + len;
    }
    // dopo SOS: solo fino a EOI (FF D9); i byte successivi sono dati nascosti
    let tail = &b[i.min(b.len())..];
    let end = tail
        .windows(2)
        .position(|w| w == [0xFF, 0xD9])
        .map_or(tail.len(), |p| p + 2);
    out.extend_from_slice(&tail[..end]);
    out
}

fn strip_png(b: &[u8]) -> Vec<u8> {
    let mut out = b[..8.min(b.len())].to_vec();
    let mut i = 8;
    while i + 12 <= b.len() {
        let len = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let end = i + 12 + len;
        if end > b.len() {
            return b.to_vec();
        }
        let ty = &b[i + 4..i + 8];
        // lista bianca: tutto il resto (testo, EXIF, profili, chunk privati) cade
        if matches!(
            ty,
            b"IHDR"
                | b"PLTE"
                | b"IDAT"
                | b"IEND"
                | b"tRNS"
                | b"gAMA"
                | b"cHRM"
                | b"sRGB"
                | b"sBIT"
                | b"bKGD"
        ) {
            out.extend_from_slice(&b[i..end]);
        }
        i = end;
        if ty == b"IEND" {
            break; // niente dati dopo IEND
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &[&str]) -> Vec<OcrLine> {
        let words = words
            .iter()
            .enumerate()
            .map(|(i, w)| crate::docengine::ocr::OcrWord {
                text: w.to_string(),
                rect: [i as f64 * 100.0, 0.0, i as f64 * 100.0 + 90.0, 20.0],
            })
            .collect();
        vec![OcrLine { words }]
    }

    #[test]
    fn codes_split_or_misread_by_ocr() {
        let det = Detector::new(&Kind::ALL, &[]).unwrap();
        let found = |w: &[&str]| -> Vec<(Kind, String)> {
            hits_from_ocr(&line(w), &det, (2000, 100))
                .into_iter()
                .map(|h| (h.kind, h.text))
                .collect()
        };
        // caso reale: Windows spezza il codice fiscale in tre parole
        let h = hits_from_ocr(
            &line(&["Codice", "fiscale", "RSSMRA80A01", "H501", "U"]),
            &det,
            (2000, 100),
        );
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "RSSMRA80A01H501U");
        assert_eq!(h[0].rect, [197, 0, 493, 23]);
        let cf = (Kind::CodiceFiscale, "RSSMRA80A01H501U".to_string());
        assert_eq!(found(&["RSSMRA8OAOI", "H5OIU"]), [cf]);
        let iban = (Kind::Iban, "IT60X0542811101000000123456".to_string());
        assert_eq!(found(&["IBAN", "IT60X05428", "111O1OOOOOO123456"]), [iban]);
        let piva = (Kind::PartitaIva, "12345678903".to_string());
        assert_eq!(found(&["P.IVA", "123456", "789O3"]), [piva]);
        let targa = (Kind::Targa, "AB120CD".to_string());
        assert_eq!(found(&["Targa", "AB12", "OCD"]), [targa]);
        // niente falsi positivi: numeri e parole normali restano tali
        for w in [
            &["al", "250", "km"][..],
            &["ordine", "123456", "78903"],
            &["RSSMRA80A01", "H501", "X"],
            &["SOLIDARIETA", "BIBLIOTECHE"],
            &["RSSMRA", "BOAOIH", "SOIU"],
        ] {
            assert!(found(w).is_empty(), "{w:?} -> {:?}", found(w));
        }
    }

    #[test]
    fn blacken_and_png_roundtrip() {
        let mut img = RgbImage::from_pixel(40, 20, image::Rgb([250, 250, 250]));
        blacken(&mut img, &[[5, 5, 15, 10]]);
        let png = encode(&img, Format::Png).unwrap();
        let back = decode(&png).unwrap().to_rgb8();
        assert_eq!(back.get_pixel(6, 6).0, [0, 0, 0]);
        assert_eq!(back.get_pixel(20, 15).0, [250, 250, 250]);
    }

    #[test]
    fn strip_jpeg_removes_exif() {
        let img = RgbImage::from_pixel(8, 8, image::Rgb([9, 9, 9]));
        let jpg = encode(&img, Format::Jpeg).unwrap();
        // inserisce un APP1 finto con testo dopo SOI
        let mut with = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x0B];
        with.extend_from_slice(b"Exif\0\0GPS");
        with.extend_from_slice(&jpg[2..]);
        assert!(with.windows(3).any(|w| w == b"GPS"));
        let clean = strip_metadata(&with);
        assert!(!clean.windows(3).any(|w| w == b"GPS"));
        assert!(decode(&clean).is_ok());
    }
}

/// L'OCR confonde spesso 0/O, 1/I, 5/S nei codici fiscali: se una parola di
/// 16 caratteri diventa un codice fiscale VALIDO correggendo solo le
/// confusioni tipiche, usa la forma corretta (il controllo di checksum
/// evita le false correzioni).
pub fn repair_cf(w: &str) -> Option<String> {
    use crate::logica::rilevamento::valid_codice_fiscale;
    let c: Vec<char> = w.to_uppercase().chars().collect();
    if c.len() != 16 || valid_codice_fiscale(w) {
        return None;
    }
    const DIGITS: [usize; 7] = [6, 7, 9, 10, 12, 13, 14];
    let fixed: String = c
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            if DIGITS.contains(&i) {
                match ch {
                    'O' | 'Q' | 'D' => '0',
                    'I' | 'L' => '1',
                    'Z' => '2',
                    'S' => '5',
                    'B' => '8',
                    'G' => '6',
                    x => *x,
                }
            } else if matches!(i, 0..=5 | 8 | 11 | 15) {
                match ch {
                    '0' => 'O',
                    '1' => 'I',
                    '5' => 'S',
                    '8' => 'B',
                    x => *x,
                }
            } else {
                *ch
            }
        })
        .collect();
    valid_codice_fiscale(&fixed).then_some(fixed)
}

#[cfg(test)]
mod cf_tests {
    use super::*;

    #[test]
    fn repairs_ocr_confusions_only_when_valid() {
        assert_eq!(
            repair_cf("RSSMRA85TIOA562S").as_deref(),
            Some("RSSMRA85T10A562S")
        );
        assert_eq!(repair_cf("RSSMRA85T10A562S"), None);
        assert_eq!(repair_cf("RSSMRA85TIOA562X"), None);
    }
}
