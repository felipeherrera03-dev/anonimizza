//! Finestra principale (egui/eframe), sobria, usabile da tastiera.
//!
//! Flusso: aggiungi file (trascina, Ctrl+O) → analisi automatica → elenco dei
//! trovati con casella per ognuno → "Crea copie anonimizzate" (Ctrl+Invio).
//! Il lavoro gira in un thread separato e si annulla con Esc.

use crate::i18n::{t, tf};
use crate::logica::{self, rilevamento::Kind, ApplyResult, Finding, Loc, Options, ScanReport};
use crate::settings::{self, Settings};
mod palette;

use eframe::egui::{self, Color32, RichText};
use palette::{card, pill, primary, style, Palette};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

enum State {
    Waiting,
    Scanning,
    Ready,
    Applying,
    Done(PathBuf, usize),
    Failed(String),
}

struct Entry {
    path: PathBuf,
    state: State,
    report: Option<ScanReport>,
    progress: f64,
}

enum Event {
    Progress(usize, f64),
    Scanned(usize, Result<ScanReport, String>),
    Applied(usize, Result<ApplyResult, String>),
    Idle,
}

pub struct App {
    entries: Vec<Entry>,
    selected: usize,
    settings: Settings,
    cancel: Arc<AtomicBool>,
    rx: Option<Receiver<Event>>,
    pipe_rx: Option<Receiver<PathBuf>>,
    running: bool,
    status: String,
    show_about: bool,
    show_settings: bool,
    needs_rescan: bool,
    preview: Option<(usize, egui::TextureHandle, [u32; 2])>,
    ocr_status: Result<String, String>,
    outputs: Vec<PathBuf>,
    last_dark: Option<bool>,
}

fn kind_label(k: Kind) -> String {
    t(k.key())
}

impl App {
    fn new(pipe_rx: Option<Receiver<PathBuf>>, initial: Vec<PathBuf>) -> App {
        let mut app = App {
            entries: Vec::new(),
            selected: 0,
            settings: settings::load(),
            cancel: Arc::new(AtomicBool::new(false)),
            rx: None,
            pipe_rx,
            running: false,
            status: t("intro"),
            show_about: false,
            show_settings: true,
            needs_rescan: false,
            preview: None,
            ocr_status: crate::docengine::ocr::ocr_status().map_err(|e| e.to_string()),
            outputs: Vec::new(),
            last_dark: None,
        };
        app.add_files(initial);
        app
    }

    fn options(&self) -> Options {
        Options {
            kinds: self.settings.kinds(),
            names: self.settings.names(),
            use_ocr: self.ocr_status.is_ok(),
        }
    }

    fn add_files(&mut self, files: Vec<PathBuf>) {
        for f in files {
            if !f.is_file() || self.entries.iter().any(|e| e.path == f) {
                continue;
            }
            self.entries.push(Entry {
                path: f,
                state: State::Waiting,
                report: None,
                progress: 0.0,
            });
        }
        self.start_scan();
    }

    fn start_scan(&mut self) {
        if self.running {
            return;
        }
        // Impostazioni cambiate: anche i file già analizzati vanno rivisti.
        if self.needs_rescan {
            self.reset_entries();
        }
        let todo: Vec<(usize, PathBuf)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.state, State::Waiting))
            .map(|(i, e)| (i, e.path.clone()))
            .collect();
        if todo.is_empty() {
            return;
        }
        let opts = self.options();
        let (tx, rx) = channel();
        self.cancel.store(false, Ordering::Relaxed);
        let cancel = self.cancel.clone();
        self.rx = Some(rx);
        self.running = true;
        self.needs_rescan = false;
        self.status = t("scanning");
        for (i, _) in &todo {
            self.entries[*i].state = State::Scanning;
        }
        std::thread::spawn(move || {
            for (i, path) in todo {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(Event::Scanned(i, Err(t("err_cancelled"))));
                    continue;
                }
                let txp = tx.clone();
                let r = logica::scan(&path, &opts, &cancel, &mut |p| {
                    let _ = txp.send(Event::Progress(i, p));
                });
                let _ = tx.send(Event::Scanned(i, r.map_err(|e| format!("{e:#}"))));
            }
            let _ = tx.send(Event::Idle);
        });
    }

    fn rescan_all(&mut self) {
        if self.running {
            return;
        }
        self.reset_entries();
        self.start_scan();
    }

    fn reset_entries(&mut self) {
        self.needs_rescan = false;
        for e in self.entries.iter_mut() {
            if !matches!(e.state, State::Done(..)) {
                e.state = State::Waiting;
                e.report = None;
            }
        }
    }

    fn start_apply(&mut self) {
        // con le impostazioni cambiate l'elenco è vecchio (es. nomi appena scritti)
        if self.running || self.needs_rescan {
            return;
        }
        let jobs: Vec<(usize, PathBuf, ScanReport)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.state, State::Ready))
            .filter_map(|(i, e)| e.report.clone().map(|r| (i, e.path.clone(), r)))
            .filter(|(_, _, r)| !r.blocking && r.findings.iter().any(|f| f.include))
            .collect();
        if jobs.is_empty() {
            return;
        }
        let opts = self.options();
        let (tx, rx) = channel();
        self.cancel.store(false, Ordering::Relaxed);
        let cancel = self.cancel.clone();
        self.rx = Some(rx);
        self.running = true;
        self.status = t("applying");
        for (i, _, _) in &jobs {
            self.entries[*i].state = State::Applying;
            self.entries[*i].progress = 0.0;
        }
        std::thread::spawn(move || {
            for (i, path, rep) in jobs {
                let txp = tx.clone();
                let r = logica::apply(&path, &rep, &opts, &cancel, &mut |p| {
                    let _ = txp.send(Event::Progress(i, p));
                });
                let _ = tx.send(Event::Applied(i, r.map_err(|e| format!("{e:#}"))));
            }
            let _ = tx.send(Event::Idle);
        });
    }

    fn poll(&mut self) {
        let mut evs = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(e) = rx.try_recv() {
                evs.push(e);
            }
        }
        for e in evs {
            match e {
                Event::Progress(i, p) => {
                    if let Some(en) = self.entries.get_mut(i) {
                        en.progress = p;
                    }
                }
                Event::Scanned(i, r) => {
                    if let Some(en) = self.entries.get_mut(i) {
                        match r {
                            Ok(rep) => {
                                en.report = Some(rep);
                                en.state = State::Ready;
                            }
                            Err(m) => en.state = State::Failed(m),
                        }
                    }
                }
                Event::Applied(i, r) => {
                    if let Some(en) = self.entries.get_mut(i) {
                        match r {
                            Ok(res) => {
                                self.outputs.push(res.output.clone());
                                en.state = State::Done(res.output, res.redacted);
                            }
                            Err(m) => {
                                en.state = State::Failed(m);
                            }
                        }
                    }
                }
                Event::Idle => {
                    self.running = false;
                    self.rx = None;
                    if !self.outputs.is_empty() {
                        let _ = crate::journal::record("anonimizzazione", &self.outputs);
                        self.outputs.clear();
                    }
                    let done = self
                        .entries
                        .iter()
                        .filter(|e| matches!(e.state, State::Done(..)))
                        .count();
                    self.status = if self.cancel.load(Ordering::Relaxed) {
                        t("err_cancelled")
                    } else if done > 0 {
                        tf("done_n", &[&done.to_string()])
                    } else {
                        t("ready")
                    };
                    // file aggiunti mentre si lavorava
                    self.start_scan();
                }
            }
        }
    }

    fn load_preview(&mut self, ctx: &egui::Context) {
        let Some(e) = self.entries.get(self.selected) else {
            self.preview = None;
            return;
        };
        if matches!(&self.preview, Some((i, _, _)) if *i == self.selected) {
            return;
        }
        self.preview = None;
        let is_img = matches!(
            logica::detect_kind(&e.path),
            Ok(logica::FileKind::Png | logica::FileKind::Jpeg)
        );
        if !is_img {
            return;
        }
        let Ok(bytes) = std::fs::read(&e.path) else {
            return;
        };
        let Ok(img) = logica::immagine::decode(&bytes) else {
            return;
        };
        let (w, h) = (img.width(), img.height());
        let small = if w.max(h) > 1400 {
            img.resize(1400, 1400, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let rgba = small.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        let tex = ctx.load_texture("preview", ci, egui::TextureOptions::LINEAR);
        self.preview = Some((self.selected, tex, [w, h]));
    }

    fn ui_files(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        ui.label(RichText::new(t("files")).size(17.0).strong());
        ui.add_space(4.0);
        let mut remove: Option<usize> = None;
        let mut select: Option<usize> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, e) in self.entries.iter().enumerate() {
                let name = e
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let n = e
                    .report
                    .as_ref()
                    .map(|r| r.findings.iter().filter(|f| f.include).count());
                let (badge, fg, bg) = match &e.state {
                    State::Waiting => (t("st_waiting"), pal.dim, pal.grey_bg),
                    State::Scanning => (t("st_scanning"), pal.accent, pal.blue_bg),
                    State::Ready => (
                        tf("found_n", &[&n.unwrap_or(0).to_string()]),
                        pal.accent,
                        pal.blue_bg,
                    ),
                    State::Applying => (t("st_applying"), pal.accent, pal.blue_bg),
                    State::Done(..) => (t("st_done"), pal.green, pal.green_bg),
                    State::Failed(_) => (t("st_failed"), pal.red, pal.red_bg),
                };
                let stroke = if self.selected == i {
                    egui::Stroke::new(2.0_f32, pal.accent)
                } else {
                    egui::Stroke::new(1.0_f32, pal.hair)
                };
                let fr = egui::Frame::none()
                    .fill(pal.card)
                    .stroke(stroke)
                    .rounding(12.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(&name).size(14.0).strong().color(pal.text),
                            )
                            .truncate(),
                        );
                        pill(ui, &badge, fg, bg);
                        if matches!(e.state, State::Scanning | State::Applying) {
                            ui.add(
                                egui::ProgressBar::new((e.progress / 100.0) as f32)
                                    .desired_height(4.0),
                            );
                        }
                    });
                let r = ui.interact(
                    fr.response.rect,
                    ui.id().with(("file", i)),
                    egui::Sense::click(),
                );
                if r.clicked() {
                    select = Some(i);
                }
                r.context_menu(|ui| {
                    if ui.button(t("remove")).clicked() {
                        remove = Some(i);
                        ui.close_menu();
                    }
                });
                ui.add_space(2.0);
            }
        });
        if let Some(i) = select {
            self.selected = i;
        }
        if let Some(i) = remove {
            if !self.running {
                self.entries.remove(i);
                self.selected = self.selected.min(self.entries.len().saturating_sub(1));
                self.preview = None;
            }
        }
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut remember = false;
        egui::CollapsingHeader::new(t("what_to_find"))
            .default_open(self.show_settings)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let s = &mut self.settings;
                    changed |= ui.checkbox(&mut s.cf, t("kind_cf")).changed();
                    changed |= ui.checkbox(&mut s.piva, t("kind_piva")).changed();
                    changed |= ui.checkbox(&mut s.iban, t("kind_iban")).changed();
                    changed |= ui.checkbox(&mut s.email, t("kind_email")).changed();
                    changed |= ui.checkbox(&mut s.tel, t("kind_tel")).changed();
                    changed |= ui.checkbox(&mut s.addr, t("kind_addr")).changed();
                    changed |= ui.checkbox(&mut s.targa, t("kind_targa")).changed();
                    changed |= ui.checkbox(&mut s.importi, t("kind_importo")).changed();
                });
                ui.label(t("names_label"));
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut self.settings.nomi)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text(t("names_hint")),
                    )
                    .changed();
                remember |= ui
                    .checkbox(&mut self.settings.ricorda_nomi, t("remember_names"))
                    .on_hover_text(t("remember_names_tip"))
                    .changed();
                match &self.ocr_status {
                    Ok(l) => ui.label(RichText::new(tf("ocr_ok", &[l])).weak()),
                    Err(_) => ui.label(
                        RichText::new(t("ocr_missing"))
                            .color(Palette::new(ui.visuals().dark_mode).orange),
                    ),
                };
            });
        if changed || remember {
            let _ = settings::save(&self.settings);
        }
        self.needs_rescan |= changed;
    }

    fn ui_findings(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let Some(entry) = self.entries.get_mut(self.selected) else {
            return;
        };
        match &entry.state {
            State::Failed(m) => {
                ui.colored_label(pal.red, format!("{}: {m}", t("error")));
                return;
            }
            State::Done(out, n) => {
                ui.label(tf(
                    "done_file",
                    &[&n.to_string(), &out.display().to_string()],
                ));
                if ui.button(t("show_folder")).clicked() {
                    let _ = std::process::Command::new("explorer")
                        .arg(format!("/select,{}", out.display()))
                        .spawn();
                }
                return;
            }
            State::Waiting | State::Scanning | State::Applying => {
                ui.label(t("working"));
                return;
            }
            State::Ready => {}
        }
        let Some(rep) = entry.report.as_mut() else {
            return;
        };
        for w in &rep.warnings {
            ui.colored_label(pal.orange, tf(&w.key, &[&w.arg]));
        }
        if rep.blocking {
            ui.colored_label(pal.red, t("blocking"));
        }
        ui.horizontal(|ui| {
            ui.label(tf("found_n", &[&rep.findings.len().to_string()]));
            if ui.button(t("select_all")).clicked() {
                rep.findings.iter_mut().for_each(|f| f.include = true);
            }
            if ui.button(t("select_none")).clicked() {
                rep.findings.iter_mut().for_each(|f| f.include = false);
            }
        });
        if rep.findings.is_empty() {
            ui.label(t("nothing_found"));
        }
        let preview = self
            .preview
            .as_ref()
            .filter(|(i, _, _)| *i == self.selected)
            .map(|(_, tex, dim)| (tex.clone(), *dim));
        let mut show_preview: Option<(egui::TextureHandle, [u32; 2])> = preview;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some((tex, dim)) = show_preview.take() {
                    let maxw = ui.available_width().min(520.0);
                    let scale = maxw / dim[0] as f32;
                    let size = egui::vec2(maxw, dim[1] as f32 * scale);
                    let r = ui.image((tex.id(), size));
                    for f in &rep.findings {
                        if let Loc::Pixels { rect } = &f.loc {
                            let rr = egui::Rect::from_min_max(
                                r.rect.min
                                    + egui::vec2(rect[0] as f32 * scale, rect[1] as f32 * scale),
                                r.rect.min
                                    + egui::vec2(rect[2] as f32 * scale, rect[3] as f32 * scale),
                            );
                            let col = if f.include { pal.red } else { Color32::GRAY };
                            if f.include {
                                ui.painter()
                                    .rect_filled(rr, 0.0, Color32::from_black_alpha(215));
                            }
                            ui.painter()
                                .rect_stroke(rr, 0.0, egui::Stroke::new(1.5_f32, col));
                        }
                    }
                    ui.add_space(6.0);
                }
                egui::Grid::new("findings")
                    .num_columns(4)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new(t("col_include")).strong());
                        ui.label(RichText::new(t("col_kind")).strong());
                        ui.label(RichText::new(t("col_text")).strong());
                        ui.label(RichText::new(t("col_page")).strong());
                        ui.end_row();
                        for f in rep.findings.iter_mut() {
                            row(ui, f, pal);
                        }
                    });
            });
    }
}

fn row(ui: &mut egui::Ui, f: &mut Finding, pal: &Palette) {
    ui.checkbox(&mut f.include, "")
        .on_hover_text(t("include_tip"));
    pill(ui, &kind_label(f.kind), pal.accent, pal.blue_bg);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if !f.before.is_empty() {
            ui.label(RichText::new(&f.before).weak());
        }
        let shown = if f.include {
            RichText::new(&f.text)
                .strong()
                .background_color(pal.orange_bg)
                .color(pal.orange)
        } else {
            RichText::new(&f.text).strikethrough().weak()
        };
        ui.label(shown);
        if !f.after.is_empty() {
            ui.label(RichText::new(&f.after).weak());
        }
    });
    ui.label(if f.page > 0 {
        f.page.to_string()
    } else {
        "-".to_string()
    });
    ui.end_row();
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ui(ctx);
    }
}

impl App {
    /// Un fotogramma, senza `eframe::Frame`: lo usano anche le prove senza finestra.
    fn ui(&mut self, ctx: &egui::Context) {
        self.poll();
        if let Some(rx) = &self.pipe_rx {
            let mut fs = Vec::new();
            while let Ok(p) = rx.try_recv() {
                fs.push(p);
            }
            if !fs.is_empty() {
                self.add_files(fs);
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_files(dropped);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.pick_files();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)) {
            self.start_apply();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            if self.show_about {
                self.show_about = false;
            } else if self.running {
                self.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.load_preview(ctx);
        if self.running {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        let dark = ctx.style().visuals.dark_mode;
        if self.last_dark != Some(dark) {
            self.last_dark = Some(dark);
            style(ctx, dark);
        }
        let pal = Palette::new(dark);
        let margin = |l: f32, t: f32, r: f32, b: f32| egui::Margin {
            left: l,
            top: t,
            right: r,
            bottom: b,
        };

        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(margin(16.0, 12.0, 16.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.running,
                            egui::Button::new(t("add_files")).min_size(egui::vec2(0.0, 32.0)),
                        )
                        .on_hover_text("Ctrl+O")
                        .clicked()
                    {
                        self.pick_files();
                    }
                    if ui
                        .add_enabled(
                            !self.running && !self.entries.is_empty(),
                            egui::Button::new(t("rescan")).min_size(egui::vec2(0.0, 32.0)),
                        )
                        .clicked()
                    {
                        self.rescan_all();
                    }
                    if ui
                        .add_enabled(
                            !self.running,
                            egui::Button::new(t("undo_last")).min_size(egui::vec2(0.0, 32.0)),
                        )
                        .on_hover_text(t("undo_tip"))
                        .clicked()
                    {
                        self.status = match crate::journal::undo_last() {
                            Ok(v) if v.is_empty() => t("undo_none"),
                            Ok(v) => tf("undo_done", &[&v.len().to_string()]),
                            Err(e) => format!("{}: {e}", t("error")),
                        };
                        // il messaggio resta a video: niente nuova analisi
                        for e in self.entries.iter_mut() {
                            if matches!(&e.state, State::Done(out, _) if !out.exists()) {
                                e.state = State::Ready;
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(t("about")).min_size(egui::vec2(0.0, 32.0)))
                            .clicked()
                        {
                            self.show_about = true;
                        }
                    });
                });
                ui.add_space(6.0);
                card(&pal, egui::Margin::symmetric(14.0, 6.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // in finestra piccola le opzioni scorrono e non coprono l'elenco
                    egui::ScrollArea::vertical()
                        .max_height((ctx.screen_rect().height() - 320.0).max(90.0))
                        .min_scrolled_height((ctx.screen_rect().height() - 320.0).max(90.0))
                        .show(ui, |ui| self.ui_settings(ui));
                });
                if self.needs_rescan {
                    ui.add_space(4.0);
                    ui.label(RichText::new(t("rescan_needed")).color(pal.orange));
                }
            });

        egui::TopBottomPanel::bottom("bottom")
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(margin(16.0, 8.0, 16.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let can_apply = !self.running
                        && !self.needs_rescan
                        && self.entries.iter().any(|e| {
                            matches!(e.state, State::Ready)
                                && e.report.as_ref().is_some_and(|r| {
                                    !r.blocking && r.findings.iter().any(|f| f.include)
                                })
                        });
                    if ui
                        .add_enabled(can_apply, primary(&pal, &t("apply")))
                        .on_hover_text("Ctrl+Invio")
                        .clicked()
                    {
                        self.start_apply();
                    }
                    if ui
                        .add_enabled(
                            self.running,
                            egui::Button::new(t("cancel")).min_size(egui::vec2(0.0, 32.0)),
                        )
                        .on_hover_text("Esc")
                        .clicked()
                    {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                });
                ui.add(
                    egui::Label::new(RichText::new(&self.status).size(12.5).color(pal.dim)).wrap(),
                );
            });

        egui::SidePanel::left("files")
            .default_width(220.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(margin(16.0, 4.0, 8.0, 8.0)),
            )
            .show(ctx, |ui| self.ui_files(ui, &pal));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(margin(8.0, 4.0, 16.0, 8.0)),
            )
            .show(ctx, |ui| {
                card(&pal, egui::Margin::same(14.0)).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if self.entries.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(t("empty_title")).size(20.0).strong());
                            ui.label(RichText::new(t("empty_body")).color(pal.dim));
                        });
                    } else {
                        self.ui_findings(ui, &pal);
                    }
                });
            });

        if self.show_about {
            egui::Window::new(t("about"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!("Anonimizza {}", env!("CARGO_PKG_VERSION"))).strong(),
                    );
                    ui.label(t("about_body"));
                    ui.label(match &self.ocr_status {
                        Ok(l) => tf("ocr_ok", &[l]),
                        Err(_) => t("ocr_missing"),
                    });
                    if ui.button(t("close")).clicked() {
                        self.show_about = false;
                    }
                });
        }
    }
}

impl App {
    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(t("filter_docs"), &["pdf", "docx", "png", "jpg", "jpeg"])
            .pick_files()
        {
            self.add_files(files);
        }
    }
}

fn setup_style(ctx: &egui::Context) {
    // Segoe UI di sistema, se presente.
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(data));
        if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            f.insert(0, "segoe".into());
        }
        ctx.set_fonts(fonts);
    }
}

fn icon() -> egui::IconData {
    // Quadrato blu con due barre bianche: "testo" oscurato. Monocromatico.
    let n = 32usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let inside = (2..30).contains(&x) && (2..30).contains(&y);
            let bar = (6..26).contains(&x) && ((9..14).contains(&y) || (18..23).contains(&y));
            let c = if !inside {
                [0, 0, 0, 0]
            } else if bar {
                [255, 255, 255, 255]
            } else {
                [0x00, 0x71, 0xE3, 255]
            };
            rgba[(y * n + x) * 4..(y * n + x) * 4 + 4].copy_from_slice(&c);
        }
    }
    egui::IconData {
        rgba,
        width: n as u32,
        height: n as u32,
    }
}

pub fn run(initial_files: Vec<PathBuf>) -> eframe::Result<()> {
    let (pipe_tx, pipe_rx) = channel::<PathBuf>();
    crate::single_instance::spawn_pipe_server(pipe_tx);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 520.0])
            .with_min_inner_size([560.0, 400.0])
            .with_title("Anonimizza")
            .with_icon(icon())
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Anonimizza",
        options,
        Box::new(move |cc| {
            setup_style(&cc.egui_ctx);
            Ok(Box::new(App::new(Some(pipe_rx), initial_files)) as Box<dyn eframe::App>)
        }),
    )
}

#[cfg(test)]
mod prove_gui;
