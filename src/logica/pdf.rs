//! PDF: ricerca dei dati nel testo e nelle scansioni, rimozione reale dei
//! glifi dal content stream, annerimento delle immagini, pulizia dei
//! metadati e verifica sul file prodotto.

use super::rilevamento::{normalize, Detector};
use super::{Finding, Loc, ScanReport, Warning};
use crate::docengine::fonts::MAX_STREAM;
use crate::docengine::pdf_text;
use crate::logica::immagine;
use anyhow::{bail, Context, Result};
use image::{DynamicImage, RgbImage};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAX_FILE: u64 = 500 * 1024 * 1024;
pub const MAX_PAGES: usize = 3000;

pub fn load(path: &Path) -> Result<Document> {
    let len = std::fs::metadata(path)
        .with_context(|| format!("lettura {}", path.display()))?
        .len();
    if len > MAX_FILE {
        bail!("il PDF è troppo grande (oltre 500 MB)");
    }
    let bytes = std::fs::read(path)?;
    load_mem(&bytes)
}

pub fn load_mem(bytes: &[u8]) -> Result<Document> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        let m = e.to_string().to_lowercase();
        if m.contains("crypt") || m.contains("password") || m.contains("decrypt") {
            anyhow::anyhow!("il PDF è protetto da password: toglila con il programma che lo ha creato e riprova")
        } else {
            anyhow::anyhow!("il PDF è danneggiato o non è un PDF valido")
        }
    })?;
    if doc.is_encrypted() {
        bail!("il PDF è protetto da password: toglila con il programma che lo ha creato e riprova");
    }
    if doc.get_pages().len() > MAX_PAGES {
        bail!("il PDF ha troppe pagine (oltre {MAX_PAGES})");
    }
    Ok(doc)
}

fn rect_area(b: &[f64; 4]) -> f64 {
    ((b[2] - b[0]) * (b[3] - b[1])).max(0.0)
}

/// Decodifica un'immagine PDF (JPEG o Flate 8 bit RGB/grigio).
pub fn decode_image(doc: &Document, id: ObjectId) -> Option<DynamicImage> {
    let Ok(Object::Stream(s)) = doc.get_object(id) else {
        return None;
    };
    let filter = match s.dict.get(b"Filter").ok()? {
        Object::Name(n) => n.clone(),
        Object::Array(a) if a.len() == 1 => a[0].as_name().ok()?.to_vec(),
        _ => return None,
    };
    if filter == b"DCTDecode" {
        return immagine::decode(&s.content).ok();
    }
    if filter != b"FlateDecode" {
        return None;
    }
    let w = s.dict.get(b"Width").ok()?.as_i64().ok()? as u32;
    let h = s.dict.get(b"Height").ok()?.as_i64().ok()? as u32;
    if (w as u64) * (h as u64) > immagine::MAX_PIXELS
        || s.dict.get(b"BitsPerComponent").ok()?.as_i64().ok()? != 8
    {
        return None;
    }
    if s.dict.has(b"Decode") || s.dict.has(b"DecodeParms") && !decode_parms_trivial(&s.dict) {
        return None;
    }
    let comps = match s.dict.get(b"ColorSpace").ok()? {
        Object::Name(n) if n == b"DeviceRGB" => 3,
        Object::Name(n) if n == b"DeviceGray" => 1,
        _ => return None,
    };
    let raw = s.decompressed_content_with_limit(MAX_STREAM * 4).ok()?;
    if raw.len() != (w as usize) * (h as usize) * comps {
        return None;
    }
    if comps == 3 {
        RgbImage::from_raw(w, h, raw).map(DynamicImage::ImageRgb8)
    } else {
        image::GrayImage::from_raw(w, h, raw).map(DynamicImage::ImageLuma8)
    }
}

fn decode_parms_trivial(d: &Dictionary) -> bool {
    match d.get(b"DecodeParms") {
        Ok(Object::Dictionary(p)) => {
            p.get(b"Predictor")
                .ok()
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(1)
                <= 1
        }
        _ => false,
    }
}

fn context_of(line: &str, b0: usize, b1: usize) -> (String, String) {
    let before: String = line[..b0]
        .chars()
        .rev()
        .take(30)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let after: String = line[b1..].chars().take(30).collect();
    (before, after)
}

pub fn scan(
    path: &Path,
    det: &Detector,
    use_ocr: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<ScanReport> {
    let doc = load(path)?;
    let pages = doc.get_pages();
    let total = pages.len().max(1);
    let ocr_ok = use_ocr && crate::docengine::ocr::ocr_status().is_ok();
    let mut report = ScanReport {
        pages: pages.len() as u32,
        ..Default::default()
    };
    let mut ocr_done: HashSet<ObjectId> = HashSet::new();
    for (idx, (pno, pid)) in pages.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("operazione annullata");
        }
        progress(idx as f64 / total as f64 * 100.0);
        let ps = pdf_text::scan_page(&doc, *pid)?;
        if ps.unmapped >= 5 && ps.unmapped * 10 > ps.glyphs.len() {
            report.blocking = true;
            report
                .warnings
                .push(Warning::new("w_pdf_font", &pno.to_string()));
        }
        for line in ps.lines() {
            for m in det.find(&line.text) {
                let gl = line.glyphs_in(m.start, m.end);
                let (Some(g0), Some(g1)) = (gl.first(), gl.last()) else {
                    continue;
                };
                let (before, after) = context_of(&line.text, m.start, m.end);
                report.findings.push(Finding {
                    kind: m.kind,
                    text: line.text[m.start..m.end].to_string(),
                    before,
                    after,
                    page: *pno,
                    loc: Loc::PdfText {
                        page: *pno,
                        g0: *g0,
                        g1: *g1,
                    },
                    include: true,
                });
            }
        }
        // Immagini grandi (scansioni) o qualunque immagine se la pagina non ha testo.
        let pb = ps.page_box;
        let parea = rect_area(&pb).max(1.0);
        let few_text = ps.visible_chars() < 20;
        for im in &ps.images {
            let frac = rect_area(&im.bbox) / parea;
            if !(frac >= 0.25 || (few_text && frac >= 0.05)) || ocr_done.contains(&im.id) {
                continue;
            }
            ocr_done.insert(im.id);
            if !ocr_ok {
                report
                    .warnings
                    .push(Warning::new("w_pdf_img_no_ocr", &pno.to_string()));
                continue;
            }
            let Some(img) = decode_image(&doc, im.id) else {
                report
                    .warnings
                    .push(Warning::new("w_pdf_img_format", &pno.to_string()));
                continue;
            };
            match immagine::ocr_hits(&img, det) {
                Ok(hits) => {
                    for h in hits {
                        report.findings.push(Finding {
                            kind: h.kind,
                            text: h.text,
                            before: String::new(),
                            after: String::new(),
                            page: *pno,
                            loc: Loc::PdfImage {
                                obj: im.id,
                                rect: h.rect,
                            },
                            include: true,
                        });
                    }
                }
                Err(_) => report
                    .warnings
                    .push(Warning::new("w_pdf_img_no_ocr", &pno.to_string())),
            }
        }
    }
    progress(100.0);
    Ok(report)
}

struct Plan {
    page: ObjectId,
    ops: Vec<(usize, Vec<lopdf::content::Operation>)>,
    stream_ids: Vec<Option<ObjectId>>,
    rects: Vec<[f64; 4]>,
    unbalanced_q: usize,
}

/// Rimuove dalle pagine i glifi dei trovati scelti, disegna i riquadri,
/// annerisce le immagini e ripulisce il documento. Scrive in `out`.
pub fn apply(
    path: &Path,
    findings: &[&Finding],
    out: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<usize> {
    let mut doc = load(path)?;
    let pages = doc.get_pages();
    let mut by_page: BTreeMap<u32, Vec<(usize, usize, &Finding)>> = BTreeMap::new();
    let mut by_img: HashMap<ObjectId, Vec<[u32; 4]>> = HashMap::new();
    for f in findings {
        match &f.loc {
            Loc::PdfText { page, g0, g1 } => by_page.entry(*page).or_default().push((*g0, *g1, f)),
            Loc::PdfImage { obj, rect } => by_img.entry(*obj).or_default().push(*rect),
            _ => {}
        }
    }
    let mut plans: Vec<Plan> = Vec::new();
    let total = (by_page.len() + by_img.len()).max(1);
    let mut done = 0usize;
    for (pno, list) in &by_page {
        if cancel.load(Ordering::Relaxed) {
            bail!("operazione annullata");
        }
        let pid = *pages
            .get(pno)
            .context("pagina non trovata: il file è cambiato, rianalizzalo")?;
        let ps = pdf_text::scan_page(&doc, pid)?;
        let mut remove: HashSet<usize> = HashSet::new();
        let mut rects: Vec<[f64; 4]> = Vec::new();
        for (g0, g1, f) in list {
            if *g1 >= ps.glyphs.len() || g0 > g1 {
                bail!("il PDF è cambiato dopo l'analisi: rianalizza il file");
            }
            let got: String = ps.glyphs[*g0..=*g1]
                .iter()
                .map(|g| g.text.as_str())
                .collect();
            if normalize(&got) != normalize(&f.text) {
                bail!("il PDF è cambiato dopo l'analisi: rianalizza il file");
            }
            let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for (off, g) in ps.glyphs[*g0..=*g1].iter().enumerate() {
                remove.insert(*g0 + off);
                let b = g.bbox;
                r = [
                    r[0].min(b[0]),
                    r[1].min(b[1]),
                    r[2].max(b[2]),
                    r[3].max(b[3]),
                ];
            }
            rects.push([r[0] - 1.0, r[1] - 1.0, r[2] + 1.0, r[3] + 1.0]);
        }
        plans.push(Plan {
            page: pid,
            ops: pdf_text::redact_ops(&ps, &remove),
            stream_ids: ps.streams.iter().map(|s| s.id).collect(),
            rects,
            unbalanced_q: ps.unbalanced_q,
        });
        done += 1;
        progress(done as f64 / total as f64 * 70.0);
    }
    let mut done_forms: HashSet<ObjectId> = HashSet::new();
    for plan in plans {
        for (si, mut ops) in plan.ops {
            if si == 0 {
                ops.extend(pdf_text::black_boxes(&plan.rects, plan.unbalanced_q));
            }
            let bytes = pdf_text::encode_ops(ops)?;
            match plan.stream_ids.get(si).copied().flatten() {
                None => {
                    let mut s = Stream::new(Dictionary::new(), bytes);
                    let _ = s.compress();
                    let id = doc.add_object(Object::Stream(s));
                    doc.get_dictionary_mut(plan.page)?
                        .set("Contents", Object::Reference(id));
                }
                Some(fid) => {
                    if !done_forms.insert(fid) {
                        continue;
                    }
                    if let Ok(Object::Stream(s)) = doc.get_object_mut(fid) {
                        s.dict.remove(b"Filter");
                        s.dict.remove(b"DecodeParms");
                        s.set_content(bytes);
                        let _ = s.compress();
                    }
                }
            }
        }
    }
    let count = findings.len();
    for (id, rects) in &by_img {
        if cancel.load(Ordering::Relaxed) {
            bail!("operazione annullata");
        }
        let img = decode_image(&doc, *id).context("immagine della pagina non decodificabile")?;
        let mut rgb = img.to_rgb8();
        immagine::blacken(&mut rgb, rects);
        let jpg = jpeg(&rgb)?;
        let Ok(Object::Stream(s)) = doc.get_object_mut(*id) else {
            bail!("immagine non trovata");
        };
        for k in [
            &b"Filter"[..],
            b"DecodeParms",
            b"Decode",
            b"Metadata",
            b"Intent",
            b"Mask",
        ] {
            s.dict.remove(k);
        }
        s.dict.set("Width", rgb.width() as i64);
        s.dict.set("Height", rgb.height() as i64);
        s.dict
            .set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        s.dict.set("BitsPerComponent", 8i64);
        s.dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        s.set_content(jpg);
        done += 1;
        progress(70.0 + done as f64 / total as f64 * 20.0);
    }
    sanitize(&mut doc);
    doc.prune_objects();
    let file = std::fs::File::create(out)?;
    let mut w = std::io::BufWriter::new(file);
    doc.save_to(&mut w)
        .map_err(|_| anyhow::anyhow!("scrittura del PDF non riuscita"))?;
    use std::io::Write;
    w.flush()?;
    w.get_ref().sync_all()?;
    progress(95.0);
    Ok(count)
}

fn jpeg(img: &RgbImage) -> Result<Vec<u8>> {
    immagine::encode(img, immagine::Format::Jpeg)
}

const CATALOG_DROP: [&[u8]; 14] = [
    b"Metadata",
    b"StructTreeRoot",
    b"MarkInfo",
    b"Names",
    b"OpenAction",
    b"AA",
    b"AcroForm",
    b"Outlines",
    b"Threads",
    b"PieceInfo",
    b"URI",
    b"SpiderInfo",
    b"Perms",
    b"Collection",
];
const OBJ_DROP: [&[u8]; 7] = [
    b"Metadata",
    b"Thumb",
    b"PieceInfo",
    b"Annots",
    b"AA",
    b"B",
    b"AF",
];

fn strip_alt_dict(d: &mut Dictionary, depth: usize) {
    d.remove(b"ActualText");
    d.remove(b"Alt");
    if depth > 16 {
        return;
    }
    for (_, v) in d.iter_mut() {
        strip_alt(v, depth + 1);
    }
}

fn strip_alt(o: &mut Object, depth: usize) {
    match o {
        Object::Dictionary(d) => strip_alt_dict(d, depth),
        Object::Array(a) if depth <= 16 => a.iter_mut().for_each(|x| strip_alt(x, depth + 1)),
        _ => {}
    }
}

/// Toglie metadati, miniature, annotazioni, moduli, allegati e script.
pub fn sanitize(doc: &mut Document) {
    doc.trailer.remove(b"Info");
    doc.trailer.remove(b"Prev");
    if let Ok(root) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
        if let Ok(cat) = doc.get_dictionary_mut(root) {
            for k in CATALOG_DROP {
                cat.remove(k);
            }
        }
    }
    for obj in doc.objects.values_mut() {
        // testo alternativo nascosto anche nelle risorse /Properties (dizionari annidati)
        match obj {
            Object::Dictionary(d) => strip_alt_dict(d, 0),
            Object::Stream(s) => strip_alt_dict(&mut s.dict, 0),
            _ => {}
        }
        let dict = match obj {
            Object::Dictionary(d) => Some(d),
            Object::Stream(s) => Some(&mut s.dict),
            _ => None,
        };
        if let Some(d) = dict {
            if d.get(b"Type").ok().and_then(|t| t.as_name().ok()) == Some(b"Page")
                || d.has(b"Contents")
                || d.has(b"Thumb")
                || d.has(b"Metadata")
                || d.has(b"PieceInfo")
            {
                for k in OBJ_DROP {
                    d.remove(k);
                }
            }
        }
    }
}

fn utf16_or_latin1(b: &[u8]) -> String {
    if b.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = b[2..]
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| ((c[0] as u16) << 8) | c[1] as u16)
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        b.iter().map(|c| *c as char).collect()
    }
}

fn needle_variants(n: &str) -> Vec<Vec<u8>> {
    let nospace: String = n.chars().filter(|c| !c.is_whitespace()).collect();
    let mut v = Vec::new();
    for s in [n, nospace.as_str()] {
        let b = s.as_bytes().to_vec();
        let utf16: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        let hex_lo: Vec<u8> = b
            .iter()
            .flat_map(|c| format!("{c:02x}").into_bytes())
            .collect();
        let hex_up: Vec<u8> = b
            .iter()
            .flat_map(|c| format!("{c:02X}").into_bytes())
            .collect();
        let hex16_lo: Vec<u8> = utf16
            .iter()
            .flat_map(|c| format!("{c:02x}").into_bytes())
            .collect();
        let hex16_up: Vec<u8> = utf16
            .iter()
            .flat_map(|c| format!("{c:02X}").into_bytes())
            .collect();
        v.extend([b, utf16, hex_lo, hex_up, hex16_lo, hex16_up]);
    }
    v
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn is_binary_stream(s: &Stream) -> bool {
    let st = s
        .dict
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        .unwrap_or(b"");
    st == b"Image"
        || s.dict.has(b"Length1")
        || matches!(st, b"Type1C" | b"CIDFontType0C" | b"OpenType")
}

/// Rilegge la copia e verifica che nessun valore oscurato sia ancora
/// recuperabile: testo estratto, stream decompressi, stringhe e file grezzo.
pub fn verify(
    out: &Path,
    needles: &[String],
    img_rects: &HashMap<ObjectId, Vec<[u32; 4]>>,
) -> Result<()> {
    let raw = std::fs::read(out)?;
    let doc = load_mem(&raw)?;
    let norm: Vec<String> = needles
        .iter()
        .map(|n| normalize(n))
        .filter(|n| n.chars().count() >= 4)
        .collect();
    let originals: Vec<&String> = needles
        .iter()
        .filter(|n| normalize(n).chars().count() >= 4)
        .collect();
    for (_, pid) in doc.get_pages() {
        let ps = pdf_text::scan_page(&doc, pid)?;
        let t = normalize(&ps.text());
        if norm.iter().any(|n| t.contains(n.as_str())) {
            bail!("verifica fallita: del testo oscurato è ancora presente nella copia (copia eliminata)");
        }
    }
    for n in &originals {
        for v in needle_variants(n) {
            if contains(&raw, &v) {
                bail!("verifica fallita: dati oscurati ancora presenti nel file (copia eliminata)");
            }
        }
    }
    for obj in doc.objects.values() {
        match obj {
            Object::Stream(s) if !is_binary_stream(s) => {
                if let Ok(data) = s.decompressed_content_with_limit(MAX_STREAM) {
                    for n in &originals {
                        if needle_variants(n).iter().any(|v| contains(&data, v)) {
                            bail!("verifica fallita: dati oscurati ancora presenti in uno stream (copia eliminata)");
                        }
                    }
                }
            }
            Object::String(b, _) => {
                let t = normalize(&utf16_or_latin1(b));
                if norm.iter().any(|n| t.contains(n.as_str())) {
                    bail!("verifica fallita: dati oscurati ancora presenti in una stringa del PDF (copia eliminata)");
                }
            }
            _ => {}
        }
    }
    for (id, rects) in img_rects {
        let img = decode_image(&doc, *id)
            .context("verifica: immagine non rileggibile")?
            .to_luma8();
        for r in rects {
            let (mut sum, mut n) = (0u64, 0u64);
            for y in r[1].min(img.height())..r[3].min(img.height()) {
                for x in r[0].min(img.width())..r[2].min(img.width()) {
                    sum += img.get_pixel(x, y)[0] as u64;
                    n += 1;
                }
            }
            if n > 0 && sum / n > 40 {
                bail!("verifica fallita: un riquadro dell'immagine non è nero (copia eliminata)");
            }
        }
    }
    Ok(())
}
