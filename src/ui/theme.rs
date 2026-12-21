use eframe::egui::{self, Color32, CornerRadius, FontData, FontFamily, FontId, Stroke, vec2};
use std::sync::Arc;

// Bureau gris-bleu, cartes blanches, encre violette, marge rouge de cahier.
pub const DESK: Color32 = Color32::from_rgb(222, 229, 236);
pub const COLUMN: Color32 = Color32::from_rgb(241, 244, 248);
pub const CARD: Color32 = Color32::WHITE;
pub const INK: Color32 = Color32::from_rgb(33, 35, 56);
pub const MUTED: Color32 = Color32::from_rgb(92, 99, 118);
pub const LINE: Color32 = Color32::from_rgb(200, 208, 219);
pub const ACCENT: Color32 = Color32::from_rgb(80, 62, 170);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(226, 221, 248);
pub const ALERT: Color32 = Color32::from_rgb(190, 32, 62);
pub const ALERT_SOFT: Color32 = Color32::from_rgb(253, 229, 233);

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn title(s: impl Into<String>) -> egui::RichText {
    egui::RichText::new(s).font(bold(21.0))
}
pub fn strong(s: impl Into<String>) -> egui::RichText {
    egui::RichText::new(s).font(bold(14.5))
}
pub fn muted(s: impl Into<String>) -> egui::RichText {
    egui::RichText::new(s).color(MUTED)
}

/// Bouton de l'action principale.
pub fn primary(s: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(s).font(bold(14.5)).color(Color32::WHITE)).fill(ACCENT)
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
/// Encre lisible sur une couleur de tag quelconque.
pub fn on(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 150.0 { INK } else { Color32::WHITE }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "atk".into(),
        Arc::new(FontData::from_static(include_bytes!("../../assets/Atkinson-400.ttf"))),
    );
    fonts.font_data.insert(
        "atk-b".into(),
        Arc::new(FontData::from_static(include_bytes!("../../assets/Atkinson-700.ttf"))),
    );
    let prop = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    let mut b = prop.clone();
    prop.insert(0, "atk".into());
    b.insert(0, "atk-b".into());
    fonts.families.insert(FontFamily::Name("bold".into()), b);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, regular(14.5));
        s.text_styles.insert(Button, regular(14.5));
        s.text_styles.insert(Small, regular(12.0));
        s.text_styles.insert(Heading, bold(21.0));
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.interact_size.y = 28.0;
        let v = &mut s.visuals;
        *v = egui::Visuals::light();
        v.override_text_color = Some(INK);
        v.panel_fill = DESK;
        v.window_fill = Color32::WHITE;
        v.window_corner_radius = CornerRadius::same(10);
        v.selection.bg_fill = ACCENT_SOFT;
        v.selection.stroke = Stroke::new(1.5, ACCENT);
        v.hyperlink_color = ACCENT;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(6);
        }
        v.widgets.inactive.weak_bg_fill = Color32::WHITE;
        v.widgets.inactive.bg_fill = Color32::from_rgb(214, 220, 230);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(240, 237, 252);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    });
}
