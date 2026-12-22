//! Effet de verre. Le fond est fixe : il est flouté une seule fois, au démarrage, puis chaque panneau
//! en affiche le morceau situé derrière lui. Aucun calcul de flou pendant l'utilisation.
use eframe::egui::{self, Color32, ColorImage, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureHandle, pos2, vec2};

const COLORS: [[u8; 3]; 8] =
    [[47, 127, 209], [245, 184, 46], [67, 168, 107], [232, 96, 76], [124, 196, 238], [242, 139, 176], [31, 156, 156], [255, 217, 122]];
/// Pour chaque carreau : couleur du fond, puis de la forme (triangle ou quart de disque).
const TILES: [&[u8; 16]; 5] = [
    b"3215632010644601",
    b"5226123046412745",
    b"5057643137404047",
    b"4637644371324607",
    b"0347755130617227",
];
const COLS: usize = 8;
const ROWS: usize = 5;

fn tile(i: usize, j: usize) -> ([u8; 3], [u8; 3], bool) {
    let c = |k: usize| COLORS[(TILES[j][i * 2 + k] - b'0') as usize];
    (c(0), c(1), (i + j) % 2 == 1)
}

/// Couleur du fond en un point (de 0 à 1 dans les deux sens).
fn color_at(u: f32, v: f32) -> [u8; 3] {
    let (x, y) = (u * COLS as f32, v * ROWS as f32);
    let (i, j) = ((x as usize).min(COLS - 1), (y as usize).min(ROWS - 1));
    let (x, y) = (x - i as f32, y - j as f32);
    drawn(tile(i, j), x, y)
}

fn drawn((back, shape, triangle): ([u8; 3], [u8; 3], bool), x: f32, y: f32) -> [u8; 3] {
    let inside = if triangle { x + y <= 1.0 } else { x * x + (1.0 - y) * (1.0 - y) <= 1.0 };
    if inside { shape } else { back }
}

/// Mêmes motifs que le fond, prolongés sans fin : couleur au point (x, y) du carreau (i, j).
pub fn motif(i: usize, j: usize, x: f32, y: f32) -> [u8; 3] {
    let k = (i * 5 + j * 3 + (i * j) % 7) % 8;
    let other = (k + 1 + (i + 2 * j) % 6) % 8;
    drawn((COLORS[k], COLORS[other], (i + j) % 2 == 1), x, y)
}

fn blurred() -> ColorImage {
    const W: usize = 170;
    const H: usize = 105;
    let mut px: Vec<[f32; 3]> =
        (0..W * H).map(|k| color_at(((k % W) as f32 + 0.5) / W as f32, ((k / W) as f32 + 0.5) / H as f32).map(f32::from)).collect();
    // Trois moyennes glissantes dans chaque sens valent un flou gaussien.
    for pass in 0..6 {
        let (step, len) = if pass % 2 == 0 { (1, W) } else { (W, H) };
        let old = px.clone();
        for (k, p) in px.iter_mut().enumerate() {
            let at = if step == 1 { k % W } else { k / W } as i32;
            *p = [0; 3].map(|_: i32| 0.0);
            for d in -3..=3 {
                let q = (at + d).clamp(0, len as i32 - 1);
                let o = old[(k as i32 + (q - at) * step as i32) as usize];
                (0..3).for_each(|c| p[c] += o[c] / 7.0);
            }
        }
    }
    let pixels = px
        .iter()
        .map(|p| {
            let grey = p[0] * 0.3 + p[1] * 0.59 + p[2] * 0.11;
            // Couleurs ravivées, puis voile blanc : le texte foncé reste lisible partout.
            let c = p.map(|v| ((grey + (v - grey) * 1.7).clamp(0.0, 255.0) * 0.30 + 255.0 * 0.70) as u8);
            Color32::from_rgb(c[0], c[1], c[2])
        })
        .collect();
    ColorImage::new([W, H], pixels)
}

fn key() -> egui::Id {
    egui::Id::unique("verre")
}

pub fn install(ctx: &egui::Context) {
    let t = ctx.load_texture("verre", blurred(), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key(), t));
}

pub fn wallpaper(p: &Painter) {
    let r = p.ctx().content_rect();
    let size = vec2(r.width() / COLS as f32, r.height() / ROWS as f32);
    let c = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    for j in 0..ROWS {
        for i in 0..COLS {
            let (back, shape, triangle) = tile(i, j);
            let at = Rect::from_min_size(r.min + vec2(i as f32 * size.x, j as f32 * size.y), size);
            p.rect_filled(at, 0.0, c(back));
            let mut points: Vec<Pos2> = vec![];
            if triangle {
                points.extend([at.left_top(), at.right_top(), at.left_bottom()]);
            } else {
                points.push(at.left_bottom());
                points.extend((0..=24).map(|k| {
                    let a = k as f32 / 24.0 * std::f32::consts::FRAC_PI_2;
                    pos2(at.left() + a.sin() * size.x, at.bottom() - a.cos() * size.y)
                }));
            }
            p.add(Shape::convex_polygon(points, c(shape), Stroke::NONE));
        }
    }
}

/// Panneau de verre ; `glow` de 0 à 1 l'éclaire, par exemple au survol d'une carte déplacée.
pub fn panel(p: &Painter, r: Rect, radius: f32, glow: f32) {
    let Some(t) = p.ctx().data(|d| d.get_temp::<TextureHandle>(key())) else { return };
    let all = p.ctx().content_rect();
    let shade = egui::Shadow { offset: [0, 8], blur: 26, spread: 0, color: Color32::from_rgba_unmultiplied(10, 40, 70, 46 + (glow * 40.0) as u8) };
    p.add(shade.as_shape(r, radius));
    let uv = |q: Pos2| pos2((q.x - all.left()) / all.width(), (q.y - all.top()) / all.height());
    p.add(egui::epaint::RectShape::filled(r, radius, Color32::WHITE).with_texture(t.id(), Rect::from_min_max(uv(r.min), uv(r.max))));
    let light = Color32::from_white_alpha((glow * 120.0) as u8);
    p.rect(r, radius, light, Stroke::new(1.0 + glow * 1.5, Color32::from_white_alpha(215)), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le texte secondaire doit rester lisible (contraste de 4,5) sur tout le verre.
    #[test]
    fn verre_lisible_partout() {
        let lum = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let darkest = blurred().pixels().iter().map(|c| lum(*c)).fold(1.0, f32::min);
        for ink in [super::super::theme::MUTED, super::super::theme::INK, super::super::theme::ALERT] {
            let ratio = (darkest + 0.05) / (lum(ink) + 0.05);
            assert!(ratio >= 4.5, "{ink:?} : {ratio}");
        }
    }
}
