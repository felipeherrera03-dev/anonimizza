//! OCR di sistema (Windows.Media.Ocr): nessun download, nessuna rete.
//! Lingua: italiano se installato, altrimenti le lingue del profilo utente,
//! altrimenti inglese. `ocr_status()` dice quale lingua si userà.

use anyhow::Result;
use image::RgbaImage;

#[derive(Debug, Clone)]
pub struct OcrWord {
    pub text: String,
    /// [x0, y0, x1, y1] in pixel dell'immagine originale.
    pub rect: [f64; 4],
}

#[derive(Debug, Clone, Default)]
pub struct OcrLine {
    pub words: Vec<OcrWord>,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    /// Un thread dedicato tiene vivo l'apartment MTA per tutta la vita del processo.
    /// Senza, quando l'ultimo thread che ha usato WinRT termina (scansione finita),
    /// l'MTA viene smontato e le fabbriche WinRT in cache nella libreria `windows`
    /// puntano a memoria morta: l'analisi successiva va in ACCESS_VIOLATION.
    fn keep_mta_alive() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                // SAFETY: chiamata Win32 senza puntatori; il thread resta in attesa fino alla fine del processo.
                unsafe {
                    let _ = RoInitialize(RO_INIT_MULTITHREADED);
                }
                let _ = tx.send(());
                loop {
                    std::thread::park();
                }
            });
            let _ = rx.recv();
        });
    }

    fn init() {
        keep_mta_alive();
        // SAFETY: chiamata Win32 senza puntatori; l'errore (già inizializzato
        // con altro modello) è ignorabile: i thread di lavoro usano MTA.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    fn engine() -> Result<(OcrEngine, String)> {
        init();
        for tag in ["it-IT", "it"] {
            if let Ok(lang) = Language::CreateLanguage(&HSTRING::from(tag)) {
                if OcrEngine::IsLanguageSupported(&lang).unwrap_or(false) {
                    if let Ok(e) = OcrEngine::TryCreateFromLanguage(&lang) {
                        return Ok((e, "it".into()));
                    }
                }
            }
        }
        if let Ok(e) = OcrEngine::TryCreateFromUserProfileLanguages() {
            return Ok((e, "profilo".into()));
        }
        if let Ok(lang) = Language::CreateLanguage(&HSTRING::from("en-US")) {
            if let Ok(e) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok((e, "en".into()));
            }
        }
        anyhow::bail!("nessuna lingua OCR installata in Windows")
    }

    pub fn status() -> Result<String> {
        engine().map(|(_, l)| l)
    }

    pub fn recognize(img: &RgbaImage) -> Result<Vec<OcrLine>> {
        let (eng, _) = engine()?;
        let max = OcrEngine::MaxImageDimension().unwrap_or(2600).max(1);
        let (w, h) = img.dimensions();
        let scale = (max as f64 / w.max(h) as f64).min(1.0);
        let small;
        let src: &RgbaImage = if scale < 1.0 {
            small = image::imageops::resize(
                img,
                ((w as f64 * scale) as u32).max(1),
                ((h as f64 * scale) as u32).max(1),
                image::imageops::FilterType::Triangle,
            );
            &small
        } else {
            img
        };
        let (sw, sh) = src.dimensions();
        let mut bgra = Vec::with_capacity(src.as_raw().len());
        for p in src.pixels() {
            bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
        let writer = DataWriter::new()?;
        writer.WriteBytes(&bgra)?;
        let buf = writer.DetachBuffer()?;
        let bmp = SoftwareBitmap::CreateCopyFromBuffer(
            &buf,
            BitmapPixelFormat::Bgra8,
            sw as i32,
            sh as i32,
        )?;
        let res = eng.RecognizeAsync(&bmp)?.get()?;
        let mut lines = Vec::new();
        for line in res.Lines()? {
            let mut l = OcrLine::default();
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                let (x, y, ww, hh) = (r.X as f64, r.Y as f64, r.Width as f64, r.Height as f64);
                l.words.push(OcrWord {
                    text: word.Text()?.to_string(),
                    rect: [x / scale, y / scale, (x + ww) / scale, (y + hh) / scale],
                });
            }
            lines.push(l);
        }
        Ok(lines)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn status() -> Result<String> {
        anyhow::bail!("OCR disponibile solo su Windows")
    }
    pub fn recognize(_img: &RgbaImage) -> Result<Vec<OcrLine>> {
        anyhow::bail!("OCR disponibile solo su Windows")
    }
}

/// `Ok(lingua)` se l'OCR di sistema è utilizzabile.
pub fn ocr_status() -> Result<String> {
    imp::status()
}

pub fn recognize(img: &RgbaImage) -> Result<Vec<OcrLine>> {
    imp::recognize(img)
}
