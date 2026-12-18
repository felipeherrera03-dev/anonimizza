//! DOCX: ricerca, sostituzione nei run e pulizia del pacchetto.

use super::rilevamento::{normalize, Detector};
use super::{Finding, Loc, ScanReport, Warning};
use crate::docengine::docx::{self, Package};
use crate::logica::immagine;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn is_media_image(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("word/media/")
        && (n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg"))
}

pub fn scan(
    path: &Path,
    det: &Detector,
    use_ocr: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<ScanReport> {
    let pkg = Package::read(path)?;
    let mut report = ScanReport::default();
    let parts: Vec<&String> = pkg
        .entries
        .iter()
        .map(|(n, _)| n)
        .filter(|n| docx::is_text_part(n))
        .collect();
    let images: Vec<&String> = pkg
        .entries
        .iter()
        .map(|(n, _)| n)
        .filter(|n| is_media_image(n))
        .collect();
    let total = (parts.len() + images.len()).max(1);
    for (i, name) in parts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("operazione annullata");
        }
        progress(i as f64 / total as f64 * 100.0);
        let Some(bytes) = pkg.get(name) else { continue };
        for f in docx::scan_part(bytes, det)? {
            report.findings.push(Finding {
                kind: f.kind,
                text: f.text,
                before: f.before,
                after: f.after,
                page: 0,
                loc: Loc::Docx {
                    part: (*name).clone(),
                    para: f.para,
                    c0: f.c0,
                    c1: f.c1,
                },
                include: true,
            });
        }
    }
    let ocr_ok = use_ocr && crate::docengine::ocr::ocr_status().is_ok();
    let mut skipped = 0usize;
    for (i, name) in images.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("operazione annullata");
        }
        progress((parts.len() + i) as f64 / total as f64 * 100.0);
        if !ocr_ok {
            skipped += 1;
            continue;
        }
        let Some(bytes) = pkg.get(name) else { continue };
        let Ok(img) = immagine::decode(bytes) else {
            skipped += 1;
            continue;
        };
        if img.width() < 60 || img.height() < 30 {
            continue;
        }
        match immagine::ocr_hits(&img, det) {
            Ok(hits) => {
                for h in hits {
                    report.findings.push(Finding {
                        kind: h.kind,
                        text: h.text,
                        before: String::new(),
                        after: String::new(),
                        page: 0,
                        loc: Loc::DocxImage {
                            part: (*name).clone(),
                            rect: h.rect,
                        },
                        include: true,
                    });
                }
            }
            Err(_) => skipped += 1,
        }
    }
    if skipped > 0 {
        report
            .warnings
            .push(Warning::new("w_docx_img_no_ocr", &skipped.to_string()));
    }
    for (n, _) in &pkg.entries {
        let l = n.to_lowercase();
        if l.starts_with("word/embeddings/") {
            report.warnings.push(Warning::new("w_docx_embedded", ""));
            break;
        }
    }
    if pkg
        .entries
        .iter()
        .any(|(n, _)| n.to_lowercase().starts_with("word/charts/"))
    {
        report.warnings.push(Warning::new("w_docx_charts", ""));
    }
    progress(100.0);
    Ok(report)
}

pub fn apply(
    path: &Path,
    findings: &[&Finding],
    out: &Path,
    det: &Detector,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<usize> {
    let mut pkg = Package::read(path)?;
    let mut text_sel: BTreeMap<String, Vec<(usize, usize, usize, String)>> = BTreeMap::new();
    let mut img_sel: BTreeMap<String, Vec<[u32; 4]>> = BTreeMap::new();
    for f in findings {
        match &f.loc {
            Loc::Docx { part, para, c0, c1 } => {
                text_sel
                    .entry(part.clone())
                    .or_default()
                    .push((*para, *c0, *c1, f.text.clone()))
            }
            Loc::DocxImage { part, rect } => img_sel.entry(part.clone()).or_default().push(*rect),
            _ => {}
        }
    }
    let names: Vec<String> = pkg.entries.iter().map(|(n, _)| n.clone()).collect();
    let total = names.len().max(1);
    for (i, name) in names.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("operazione annullata");
        }
        progress(i as f64 / total as f64 * 90.0);
        if docx::is_text_part(name) {
            let sel = text_sel.get(name).cloned().unwrap_or_default();
            let data = pkg.get(name).map(|b| b.to_vec()).unwrap_or_default();
            let new = docx::redact_part(&data, &sel, det)?;
            pkg.set(name, new);
        } else if is_media_image(name) {
            let data = pkg.get(name).map(|b| b.to_vec()).unwrap_or_default();
            let new = match img_sel.get(name) {
                Some(rects) => {
                    let fmt = immagine::sniff(&data).unwrap_or(immagine::Format::Png);
                    let mut rgb = immagine::decode(&data)?.to_rgb8();
                    immagine::blacken(&mut rgb, rects);
                    immagine::encode(&rgb, fmt)?
                }
                None => immagine::strip_metadata(&data),
            };
            pkg.set(name, new);
        }
    }
    docx::sanitize_package(&mut pkg, det)?;
    pkg.write(out)?;
    Ok(findings.len())
}

pub fn verify(out: &Path, needles: &[String]) -> Result<()> {
    let pkg = Package::read(out)?;
    let norm: Vec<String> = needles
        .iter()
        .map(|n| normalize(n))
        .filter(|n| n.chars().count() >= 4)
        .collect();
    let originals: Vec<&String> = needles
        .iter()
        .filter(|n| normalize(n).chars().count() >= 4)
        .collect();
    for (name, data) in &pkg.entries {
        if norm.iter().any(|n| normalize(name).contains(n.as_str())) {
            bail!("verifica fallita: il nome di una parte del file contiene un dato oscurato (copia eliminata)");
        }
        if docx::is_dropped(name) {
            bail!("verifica fallita: parte accessoria ancora presente (copia eliminata)");
        }
        if docx::is_text_part(name) {
            let t = normalize(&docx::part_text(data)?);
            if norm.iter().any(|n| t.contains(n.as_str())) {
                bail!("verifica fallita: del testo oscurato è ancora presente nella copia (copia eliminata)");
            }
            let s = String::from_utf8_lossy(data);
            if s.contains("delText") || s.contains(":del ") || s.contains("commentReference") {
                bail!("verifica fallita: restano revisioni o commenti (copia eliminata)");
            }
        }
        if !(name.to_lowercase().starts_with("word/media/")
            || name.to_lowercase().starts_with("word/embeddings/"))
        {
            let s = String::from_utf8_lossy(data);
            let nospace = |x: &str| x.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            if originals
                .iter()
                .any(|n| s.contains(n.as_str()) || s.contains(&nospace(n)))
            {
                bail!("verifica fallita: dati oscurati ancora presenti nel file (copia eliminata)");
            }
        }
    }
    Ok(())
}
