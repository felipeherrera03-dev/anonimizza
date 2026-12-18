//! Logica di Anonimizza, senza dipendenze da egui: rilevamento, oscuramento
//! reale (PDF, DOCX, immagini), verifica della copia e nomi di output.

pub mod docx;
pub mod immagine;
pub mod pdf;
pub mod rilevamento;

use anyhow::{bail, Context, Result};
use rilevamento::{Detector, Kind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Pdf,
    Docx,
    Png,
    Jpeg,
}

impl FileKind {
    pub fn ext(self) -> &'static str {
        match self {
            FileKind::Pdf => "pdf",
            FileKind::Docx => "docx",
            FileKind::Png => "png",
            FileKind::Jpeg => "jpg",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Loc {
    PdfText {
        page: u32,
        g0: usize,
        g1: usize,
    },
    PdfImage {
        obj: lopdf::ObjectId,
        rect: [u32; 4],
    },
    Docx {
        part: String,
        para: usize,
        c0: usize,
        c1: usize,
    },
    DocxImage {
        part: String,
        rect: [u32; 4],
    },
    Pixels {
        rect: [u32; 4],
    },
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub kind: Kind,
    pub text: String,
    pub before: String,
    pub after: String,
    pub page: u32,
    pub loc: Loc,
    pub include: bool,
}

#[derive(Debug, Clone)]
pub struct Warning {
    pub key: String,
    pub arg: String,
}

impl Warning {
    pub fn new(key: &str, arg: &str) -> Warning {
        Warning {
            key: key.to_string(),
            arg: arg.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    pub findings: Vec<Finding>,
    pub warnings: Vec<Warning>,
    pub pages: u32,
    /// Se vero la copia non sarebbe affidabile (es. font illeggibili): niente output.
    pub blocking: bool,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub kinds: Vec<Kind>,
    pub names: Vec<String>,
    pub use_ocr: bool,
}

impl Options {
    pub fn detector(&self) -> Result<Detector> {
        Detector::new(&self.kinds, &self.names)
            .map_err(|_| anyhow::anyhow!("elenco dei nomi non utilizzabile"))
    }
}

#[derive(Debug, Clone)]
pub struct ApplyResult {
    pub output: PathBuf,
    pub redacted: usize,
}

pub const MAX_INPUT: u64 = 500 * 1024 * 1024;

/// Tipo dalla firma binaria, mai dall'estensione.
pub fn detect_kind(path: &Path) -> Result<FileKind> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| open_error(&e, path))?;
    let len = f.metadata()?.len();
    if len == 0 {
        bail!("il file è vuoto");
    }
    if len > MAX_INPUT {
        bail!("il file è troppo grande (oltre 500 MB)");
    }
    let mut head = [0u8; 1024];
    let n = f.read(&mut head)?;
    let h = &head[..n];
    if h.windows(5).any(|w| w == b"%PDF-") {
        Ok(FileKind::Pdf)
    } else if h.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        bail!("il file è protetto da password o è in un formato vecchio (.doc): toglila o salvalo come DOCX e riprova")
    } else if h.starts_with(b"PK\x03\x04") {
        Ok(FileKind::Docx)
    } else {
        match immagine::sniff(h) {
            Some(immagine::Format::Png) => Ok(FileKind::Png),
            Some(immagine::Format::Jpeg) => Ok(FileKind::Jpeg),
            None => bail!("formato non supportato: uso PDF, DOCX, PNG e JPG"),
        }
    }
}

fn open_error(e: &std::io::Error, path: &Path) -> anyhow::Error {
    // 32/33: un altro programma tiene il file bloccato
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
        return anyhow::anyhow!(
            "il file è aperto in un altro programma: chiudilo e riprova ({})",
            path.display()
        );
    }
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => anyhow::anyhow!(
            "il file è aperto in un altro programma o non hai i permessi: chiudilo e riprova ({})",
            path.display()
        ),
        std::io::ErrorKind::NotFound => anyhow::anyhow!("file non trovato: {}", path.display()),
        _ => anyhow::anyhow!("impossibile aprire il file ({}): {e}", path.display()),
    }
}

pub fn scan(
    path: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<ScanReport> {
    let det = opts.detector()?;
    match detect_kind(path)? {
        FileKind::Pdf => pdf::scan(path, &det, opts.use_ocr, cancel, progress),
        FileKind::Docx => docx::scan(path, &det, opts.use_ocr, cancel, progress),
        k @ (FileKind::Png | FileKind::Jpeg) => scan_image(path, k, &det, opts.use_ocr, progress),
    }
}

fn scan_image(
    path: &Path,
    _k: FileKind,
    det: &Detector,
    use_ocr: bool,
    progress: &mut dyn FnMut(f64),
) -> Result<ScanReport> {
    let bytes = std::fs::read(path).map_err(|e| open_error(&e, path))?;
    let img = immagine::decode(&bytes)?;
    let mut report = ScanReport {
        pages: 1,
        ..Default::default()
    };
    progress(20.0);
    if !use_ocr || crate::docengine::ocr::ocr_status().is_err() {
        report.warnings.push(Warning::new("w_img_no_ocr", ""));
        return Ok(report);
    }
    for h in immagine::ocr_hits(&img, det)? {
        report.findings.push(Finding {
            kind: h.kind,
            text: h.text,
            before: String::new(),
            after: String::new(),
            page: 1,
            loc: Loc::Pixels { rect: h.rect },
            include: true,
        });
    }
    progress(100.0);
    Ok(report)
}

/// Nome sicuro per il file di output, riservato con creazione esclusiva.
pub fn reserve_output(input: &Path, kind: FileKind) -> Result<PathBuf> {
    let parent = input
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stem = clean_name(input.file_stem().and_then(|s| s.to_str()).unwrap_or("file"));
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}_anonimizzato.{}", kind.ext())
        } else {
            format!("{stem}_anonimizzato ({n}).{}", kind.ext())
        };
        let cand = parent.join(name);
        if cand.as_os_str().len() > 240 {
            bail!("il percorso è troppo lungo (oltre 240 caratteri): sposta il file in una cartella più corta");
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&cand)
        {
            Ok(_) => return Ok(cand),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(open_error(&e, &cand)),
        }
    }
    bail!("troppe copie con lo stesso nome")
}

fn clean_name(s: &str) -> String {
    let mut t: String = s
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '-' } else { c })
        .collect();
    t = t.trim_end_matches(['.', ' ']).to_string();
    let up = t.to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&up.as_str())
        || (up.len() == 4
            && (up.starts_with("COM") || up.starts_with("LPT"))
            && up.chars().last().is_some_and(|c| c.is_ascii_digit()));
    if t.is_empty() || reserved {
        t = format!("file{t}");
    }
    t
}

/// Applica gli oscuramenti scelti e scrive una COPIA accanto all'originale.
/// Dopo il salvataggio rilegge la copia: se un dato oscurato è ancora
/// recuperabile, la copia viene eliminata e si restituisce un errore.
pub fn apply(
    path: &Path,
    report: &ScanReport,
    opts: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<ApplyResult> {
    if report.blocking {
        bail!("non posso garantire l'oscuramento di questo file (testo non decifrabile): non creo la copia");
    }
    let kind = detect_kind(path)?;
    let det = opts.detector()?;
    let chosen: Vec<&Finding> = report.findings.iter().filter(|f| f.include).collect();
    let excluded_norm: std::collections::HashSet<String> = report
        .findings
        .iter()
        .filter(|f| !f.include)
        .map(|f| rilevamento::normalize(&f.text))
        .collect();
    let mut needles: Vec<String> = chosen
        .iter()
        .filter(|f| !excluded_norm.contains(&rilevamento::normalize(&f.text)))
        .map(|f| f.text.clone())
        .collect();
    needles.sort();
    needles.dedup();
    let out = reserve_output(path, kind)?;
    let tmp = {
        let mut t = out.clone().into_os_string();
        t.push(".parte");
        PathBuf::from(t)
    };
    let result = (|| -> Result<usize> {
        let n = match kind {
            FileKind::Pdf => pdf::apply(path, &chosen, &tmp, cancel, progress)?,
            FileKind::Docx => docx::apply(path, &chosen, &tmp, &det, cancel, progress)?,
            FileKind::Png | FileKind::Jpeg => apply_image(path, kind, &chosen, &tmp)?,
        };
        match kind {
            FileKind::Pdf => {
                let mut img_rects: HashMap<lopdf::ObjectId, Vec<[u32; 4]>> = HashMap::new();
                for f in &chosen {
                    if let Loc::PdfImage { obj, rect } = &f.loc {
                        img_rects.entry(*obj).or_default().push(*rect);
                    }
                }
                pdf::verify(&tmp, &needles, &img_rects)?
            }
            FileKind::Docx => docx::verify(&tmp, &needles)?,
            _ => verify_image(&tmp, &chosen, &needles, &det, opts.use_ocr)?,
        }
        progress(98.0);
        std::fs::rename(&tmp, &out).context("salvataggio della copia non riuscito")?;
        Ok(n)
    })();
    match result {
        Ok(n) => {
            progress(100.0);
            Ok(ApplyResult {
                output: out,
                redacted: n,
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_file(&out);
            Err(e)
        }
    }
}

fn apply_image(path: &Path, kind: FileKind, chosen: &[&Finding], out: &Path) -> Result<usize> {
    let bytes = std::fs::read(path).map_err(|e| open_error(&e, path))?;
    let mut rgb = immagine::decode(&bytes)?.to_rgb8();
    let rects: Vec<[u32; 4]> = chosen
        .iter()
        .filter_map(|f| match f.loc {
            Loc::Pixels { rect } => Some(rect),
            _ => None,
        })
        .collect();
    immagine::blacken(&mut rgb, &rects);
    let fmt = if kind == FileKind::Jpeg {
        immagine::Format::Jpeg
    } else {
        immagine::Format::Png
    };
    let data = immagine::encode(&rgb, fmt)?;
    std::fs::write(out, data)?;
    Ok(rects.len())
}

fn verify_image(
    out: &Path,
    chosen: &[&Finding],
    needles: &[String],
    det: &Detector,
    use_ocr: bool,
) -> Result<()> {
    let img = immagine::decode(&std::fs::read(out)?)?;
    let luma = img.to_luma8();
    for f in chosen {
        if let Loc::Pixels { rect } = f.loc {
            let (mut sum, mut n) = (0u64, 0u64);
            for y in rect[1].min(luma.height())..rect[3].min(luma.height()) {
                for x in rect[0].min(luma.width())..rect[2].min(luma.width()) {
                    sum += luma.get_pixel(x, y)[0] as u64;
                    n += 1;
                }
            }
            if n > 0 && sum / n > 40 {
                bail!("verifica fallita: un riquadro non è nero (copia eliminata)");
            }
        }
    }
    if use_ocr && crate::docengine::ocr::ocr_status().is_ok() && !needles.is_empty() {
        let hits = immagine::ocr_hits(&img, det)?;
        let still: Vec<String> = hits
            .iter()
            .map(|h| rilevamento::normalize(&h.text))
            .collect();
        if needles
            .iter()
            .any(|n| still.contains(&rilevamento::normalize(n)))
        {
            bail!("verifica fallita: l'OCR legge ancora un dato oscurato (copia eliminata)");
        }
    }
    Ok(())
}
