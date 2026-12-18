//! Palette e stile Apple/Figma: pannelli grigio chiarissimo, schede bianche
//! arrotondate, un solo accento blu, stesso aspetto in chiaro e scuro.

use eframe::egui::{self, Color32, RichText};

#[derive(Clone, Copy)]
pub struct Palette {
    pub panel: Color32,
    pub card: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub btn: Color32,
    pub hair: Color32,
    pub green: Color32,
    pub green_bg: Color32,
    pub red: Color32,
    pub red_bg: Color32,
    pub orange: Color32,
    pub orange_bg: Color32,
    pub blue_bg: Color32,
    pub grey_bg: Color32,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        let c = |r: u8, g: u8, b: u8| Color32::from_rgb(r, g, b);
        if dark {
            Self {
                panel: c(0x1c, 0x1c, 0x1e),
                card: c(0x2c, 0x2c, 0x2e),
                text: c(0xf5, 0xf5, 0xf7),
                dim: c(0x98, 0x98, 0x9d),
                accent: c(0x0a, 0x84, 0xff),
                btn: c(0x3a, 0x3a, 0x3c),
                hair: c(0x3a, 0x3a, 0x3c),
                green: c(0x4c, 0xd9, 0x74),
                green_bg: c(0x1f, 0x4a, 0x2a),
                red: c(0xff, 0x8a, 0x84),
                red_bg: c(0x5a, 0x23, 0x23),
                orange: c(0xff, 0xb3, 0x40),
                orange_bg: c(0x4a, 0x38, 0x1a),
                blue_bg: c(0x1a, 0x3a, 0x5c),
                grey_bg: c(0x3a, 0x3a, 0x3c),
            }
        } else {
            Self {
                panel: c(0xf5, 0xf5, 0xf7),
                card: c(0xff, 0xff, 0xff),
                text: c(0x1d, 0x1d, 0x1f),
                dim: c(0x6e, 0x6e, 0x73),
                accent: c(0x00, 0x71, 0xe3),
                btn: c(0xe8, 0xe8, 0xed),
                hair: c(0xe3, 0xe3, 0xe8),
                green: c(0x1a, 0x7f, 0x37),
                green_bg: c(0xcf, 0xf1, 0xd8),
                red: c(0xc4, 0x1d, 0x2a),
                red_bg: c(0xff, 0xd9, 0xd5),
                orange: c(0xa8, 0x5a, 0x00),
                orange_bg: c(0xff, 0xf3, 0xdc),
                blue_bg: c(0xdc, 0xeb, 0xfb),
                grey_bg: c(0xe8, 0xe8, 0xed),
            }
        }
    }

    /// Il celeste del tema scuro non regge il testo bianco: bottone sempre blu pieno.
    pub fn accent_button(&self) -> Color32 {
        Color32::from_rgb(0x00, 0x71, 0xe3)
    }
}

pub fn style(ctx: &egui::Context, dark: bool) {
    let pal = Palette::new(dark);
    let (btn_h, btn_a) = if dark {
        (
            Color32::from_rgb(0x48, 0x48, 0x4a),
            Color32::from_rgb(0x54, 0x54, 0x56),
        )
    } else {
        (
            Color32::from_rgb(0xdd, 0xdd, 0xe3),
            Color32::from_rgb(0xd2, 0xd2, 0xd9),
        )
    };
    let edge = if dark {
        Color32::from_rgb(0x63, 0x63, 0x66)
    } else {
        Color32::from_rgb(0xd1, 0xd1, 0xd6)
    };
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = pal.panel;
        v.window_fill = pal.card;
        v.extreme_bg_color = pal.card;
        v.faint_bg_color = pal.panel;
        v.window_stroke = egui::Stroke::new(1.0_f32, pal.hair);
        v.selection.bg_fill = pal.accent_button();
        v.hyperlink_color = pal.accent;
        let r = egui::Rounding::same(9.0);
        for (w, fill) in [
            (&mut v.widgets.inactive, pal.btn),
            (&mut v.widgets.hovered, btn_h),
            (&mut v.widgets.active, btn_a),
        ] {
            w.rounding = r;
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = egui::Stroke::new(1.0_f32, edge);
            w.fg_stroke = egui::Stroke::new(1.0_f32, pal.text);
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.rounding = r;
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, pal.hair);
        v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, pal.text);
        v.window_rounding = egui::Rounding::same(14.0);
        v.menu_rounding = egui::Rounding::same(10.0);
        let shadow = egui::epaint::Shadow {
            offset: egui::vec2(0.0, 8.0),
            blur: 24.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if dark { 110 } else { 38 }),
        };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.animation_time = 0.1;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
    });
}

/// Scheda bianca arrotondata con bordo sottile.
pub fn card(pal: &Palette, margin: egui::Margin) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.card)
        .stroke(egui::Stroke::new(1.0_f32, pal.hair))
        .rounding(14.0)
        .inner_margin(margin)
}

/// Etichetta a capsula (testo + sfondo tenue): il significato resta nel testo.
pub fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::none()
        .fill(bg)
        .rounding(10.0)
        .inner_margin(egui::Margin::symmetric(9.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.5).strong().color(fg));
        });
}

/// Pulsante primario a capsula con l'accento blu.
pub fn primary(pal: &Palette, text: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.to_string())
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(pal.accent_button())
    .rounding(16.0)
    .min_size(egui::vec2(0.0, 32.0))
}
