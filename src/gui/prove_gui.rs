//! Prove della finestra senza finestra: eventi finti dentro `egui::Context::run`.
use super::*;
use egui::{pos2, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape};

struct H {
    ctx: egui::Context,
    app: App,
    t: f64,
    size: egui::Vec2,
    seen: Vec<(String, Rect, Rect)>,
}

impl H {
    fn new() -> H {
        let mut h = H { ctx: egui::Context::default(), app: App::new(None, Vec::new()), t: 0.0, size: egui::vec2(720.0, 520.0), seen: Vec::new() };
        h.frames(3);
        h
    }
    fn raw(&mut self, events: Vec<Event>, modifiers: Modifiers, dropped: Vec<PathBuf>) {
        self.t += 0.05;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.t),
            events,
            modifiers,
            dropped_files: dropped
                .into_iter()
                .map(|p| egui::DroppedFile { path: Some(p), ..Default::default() })
                .collect(),
            ..Default::default()
        };
        let app = &mut self.app;
        let out = self.ctx.run(input, |c| app.ui(c));
        self.seen.clear();
        for s in out.shapes {
            collect(&s.shape, s.clip_rect, &mut self.seen);
        }
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.raw(Vec::new(), Modifiers::NONE, Vec::new());
        }
    }
    fn drop_files(&mut self, f: &[PathBuf]) {
        self.raw(Vec::new(), Modifiers::NONE, f.to_vec());
        self.frames(1);
    }
    fn wait(&mut self) {
        for _ in 0..3000 {
            self.frames(1);
            if !self.app.running {
                self.frames(2);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("lavoro non finito");
    }
    /// Rettangolo di un testo visibile per intero (etichetta esatta).
    fn find(&self, label: &str) -> Option<Rect> {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), self.size);
        self.seen
            .iter()
            .find(|(t, r, clip)| t == label && screen.contains_rect(*r) && clip.expand(1.0).contains_rect(*r))
            .map(|x| x.1)
    }
    fn click_at(&mut self, p: Pos2, button: PointerButton) {
        let ev = |pressed| Event::PointerButton { pos: p, button, pressed, modifiers: Modifiers::NONE };
        self.raw(vec![Event::PointerMoved(p)], Modifiers::NONE, Vec::new());
        self.raw(vec![ev(true)], Modifiers::NONE, Vec::new());
        self.raw(vec![ev(false)], Modifiers::NONE, Vec::new());
        self.frames(2);
        // lontano dal doppio clic successivo
        self.t += 1.0;
    }
    fn click(&mut self, label: &str) {
        let r = self.find(label).unwrap_or_else(|| panic!("«{label}» non visibile: {:?}", self.texts()));
        self.click_at(r.center(), PointerButton::Primary);
    }
    fn key(&mut self, key: Key, m: Modifiers) {
        let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m };
        self.raw(vec![ev(true)], m, Vec::new());
        self.raw(vec![ev(false)], m, Vec::new());
        self.frames(2);
    }
    #[allow(dead_code)]
    fn type_text(&mut self, s: &str) {
        self.raw(vec![Event::Text(s.into())], Modifiers::NONE, Vec::new());
        self.frames(2);
    }
    fn texts(&self) -> Vec<&str> {
        self.seen.iter().map(|x| x.0.as_str()).collect()
    }
}

fn collect(s: &Shape, clip: Rect, out: &mut Vec<(String, Rect, Rect)>) {
    match s {
        Shape::Text(t) => out.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()), clip)),
        Shape::Vec(v) => v.iter().for_each(|s| collect(s, clip, out)),
        _ => {}
    }
}

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("{n}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Clic veri sulla finestra, senza aprirla. Un test solo: la cartella delle
/// impostazioni è una variabile d'ambiente, condivisa da tutto il processo.
#[test]
fn clicks_from_a_user() {
    let _env = crate::settings::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = dir("anonimizza_gui");
    std::env::set_var("ANONIMIZZA_APPDATA", d.join("appdata"));
    // i file di prova si generano qui: in una copia pulita del codice non esistono
    crate::testdata_gen::write_all(&d.join("sorgenti")).unwrap();
    let testo = d.join("sorgenti/pdf_fattura.pdf");
    let (a, b) = (d.join("perché a.pdf"), d.join("b.pdf"));
    std::fs::copy(&testo, &a).unwrap();
    std::fs::copy(&testo, &b).unwrap();
    let copia = d.join("perché a_anonimizzato.pdf");

    let mut h = H::new();
    // alla dimensione di apertura le opzioni si vedono tutte
    assert!(h.find("Ricorda i nomi").is_some());
    assert!(h.seen.iter().any(|x| x.0.starts_with("Leggo anche") && h.find(&x.0).is_some()));
    // in finestra minima il messaggio in basso va a capo e resta leggibile
    h.size = egui::vec2(560.0, 400.0);
    h.frames(3);
    assert!(h.find(&h.app.status.clone()).is_some(), "{:?}", h.texts());
    h.size = egui::vec2(720.0, 520.0);
    h.frames(3);
    h.drop_files(std::slice::from_ref(&a));
    // trascinato mentre il primo è in analisi: non deve restare "In attesa"
    h.drop_files(std::slice::from_ref(&b));
    h.wait();
    h.wait();
    assert!(h.app.entries.iter().all(|e| matches!(e.state, State::Ready)));

    // nomi scritti dopo: niente copie finché non si rianalizza
    h.click("Mario Rossi");
    h.type_text("Zorblax Quux");
    h.click("Crea copie anonimizzate");
    h.key(Key::Enter, Modifiers::COMMAND);
    h.wait();
    assert!(!copia.exists());
    h.click("Rianalizza");
    h.wait();

    // tutto escluso: Ctrl+Invio non crea una copia identica all'originale
    h.click("Escludi tutti");
    h.key(Key::Enter, Modifiers::COMMAND);
    h.wait();
    assert!(!copia.exists());
    h.click("Includi tutti");
    h.click("Crea copie anonimizzate");
    h.click("Crea copie anonimizzate");
    h.wait();
    assert!(copia.exists());
    assert!(!d.join("perché a_anonimizzato (2).pdf").exists());

    // copia aperta altrove: errore comprensibile, e resta a video
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _aperta = std::fs::OpenOptions::new().read(true).share_mode(1).open(&copia).unwrap();
        h.click("Annulla ultima operazione");
        h.wait();
        assert!(h.app.status.contains("aperto in un altro programma"), "{}", h.app.status);
    }
    h.click("Annulla ultima operazione");
    h.wait();
    assert!(!copia.exists());
    assert!(h.app.status.starts_with("Copie eliminate"), "{}", h.app.status);
    // prima ancora: la copia dell'altro file, fatta con Ctrl+Invio
    h.click("Annulla ultima operazione");
    h.click("Annulla ultima operazione");
    assert_eq!(h.app.status, "Niente da annullare.");
    let _ = std::fs::remove_dir_all(&d);
}

/// Un simbolo senza disegno nel font compare come quadratino.
#[test]
fn every_text_has_its_glyphs() {
    let ctx = egui::Context::default();
    let _ = ctx.run(RawInput::default(), |_| {});
    let testi: std::collections::HashMap<String, String> =
        serde_json::from_str(include_str!("../i18n/it.json")).unwrap();
    for (k, v) in testi {
        for c in v.chars().filter(|c| !c.is_control()) {
            assert!(ctx.fonts(|f| f.has_glyph(&egui::FontId::default(), c)), "{k}: {c:?}");
        }
    }
}
