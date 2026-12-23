use eframe::egui::{self, Color32, CornerRadius, FontData, FontFamily, FontId, Stroke, vec2};
use std::sync::Arc;

// Vitrail : encre marine sur verre clair, rouge réservé aux alertes et aux erreurs.
pub const INK: Color32 = Color32::from_rgb(12, 34, 56);
pub const MUTED: Color32 = Color32::from_rgb(44, 66, 88);
pub const ACCENT: Color32 = Color32::from_rgb(23, 80, 140);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(200, 222, 243);
pub const ALERT: Color32 = Color32::from_rgb(163, 24, 47);
pub const GOOD: Color32 = Color32::from_rgb(10, 92, 56);
/// Fond et encre des quatre paliers de maîtrise, de l'ambre au bleu : aucun ne se confond avec le
/// rouge des alertes, y compris pour un œil daltonien.
pub const RAMP: [(Color32, Color32); 4] = [
    (Color32::from_rgb(232, 138, 10), INK),
    (Color32::from_rgb(252, 212, 138), INK),
    (Color32::from_rgb(109, 179, 230), INK),
    (Color32::from_rgb(23, 80, 140), Color32::WHITE),
];
/// Encre très diluée : fond des boutons, sur le verre comme sur le blanc.
pub fn tint(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(12, 34, 56, alpha)
}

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
    egui::Button::new(egui::RichText::new(s).font(bold(14.5)).color(Color32::WHITE)).fill(INK)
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
    super::glass::install(ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, regular(14.5));
        s.text_styles.insert(Button, regular(14.5));
        s.text_styles.insert(Small, regular(12.0));
        s.text_styles.insert(Heading, bold(21.0));
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.menu_margin = egui::Margin::same(8);
        s.animation_time = 0.16;
        let v = &mut s.visuals;
        *v = egui::Visuals::light();
        v.override_text_color = Some(INK);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(250, 252, 254);
        v.window_stroke = Stroke::new(1.0, Color32::WHITE);
        v.window_corner_radius = CornerRadius::same(18);
        v.menu_corner_radius = CornerRadius::same(16);
        v.extreme_bg_color = Color32::from_rgb(232, 238, 244);
        let shadow = egui::Shadow { offset: [0, 10], blur: 34, spread: 0, color: tint(70) };
        (v.window_shadow, v.popup_shadow) = (shadow, shadow);
        v.selection.bg_fill = ACCENT_SOFT;
        v.selection.stroke = Stroke::new(1.5, ACCENT);
        v.hyperlink_color = ACCENT;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(15);
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.0;
        }
        v.widgets.inactive.weak_bg_fill = tint(20);
        v.widgets.inactive.bg_fill = tint(40);
        v.widgets.hovered.weak_bg_fill = tint(42);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.weak_bg_fill = tint(64);
        v.widgets.open.weak_bg_fill = tint(42);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(c: Color32) -> [f32; 3] {
        [c.r(), c.g(), c.b()].map(|v| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    }
    fn dot(m: [f32; 3], c: [f32; 3]) -> f32 {
        m.iter().zip(c).map(|(a, b)| a * b).sum()
    }
    /// Couleur perçue (CIE Lab) après simulation d'une vision des couleurs.
    fn seen(c: Color32, view: [[f32; 3]; 3]) -> [f32; 3] {
        let l = linear(c);
        let l = view.map(|m| dot(m, l).clamp(0.0, 1.0));
        let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
        let (x, y, z) = (f(dot([0.4124, 0.3576, 0.1805], l) / 0.9505), f(dot([0.2126, 0.7152, 0.0722], l)), f(dot([0.0193, 0.1192, 0.9505], l) / 1.089));
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    }

    #[test]
    fn la_maitrise_ne_ressemble_jamais_a_une_alerte() {
        // Vision ordinaire, deutéranopie, protanopie (Machado et al., 2009).
        let views = [
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [[0.367, 0.861, -0.228], [0.280, 0.673, 0.047], [-0.012, 0.043, 0.969]],
            [[0.152, 1.053, -0.205], [0.115, 0.786, 0.099], [-0.004, -0.048, 1.052]],
        ];
        let gap = |a: Color32, b: Color32, v| seen(a, v).iter().zip(seen(b, v)).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt();
        for v in views {
            for (i, (fill, _)) in RAMP.iter().enumerate() {
                assert!(gap(*fill, ALERT, v) > 35.0, "palier {} et alerte : {}", i + 1, gap(*fill, ALERT, v));
                for (other, _) in &RAMP[i + 1..] {
                    assert!(gap(*fill, *other, v) > 25.0, "paliers proches : {fill:?} {other:?}");
                }
            }
        }
        for (fill, ink) in RAMP {
            let lum = |c| dot([0.2126, 0.7152, 0.0722], linear(c));
            let (a, b) = (lum(fill).max(lum(ink)), lum(fill).min(lum(ink)));
            assert!((a + 0.05) / (b + 0.05) >= 4.5, "chiffre illisible sur {fill:?}");
        }
    }
}
