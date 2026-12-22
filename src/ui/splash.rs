//! Lancement : des carreaux s'assemblent pour former le mot « Mosaïk », puis tout se fond dans l'accueil.
use super::glass;
use super::theme::INK;
use eframe::egui::emath::Rot2;
use eframe::egui::{self, Color32, ColorImage, Id, Mesh, Order, Pos2, Rect, Sense, TextureHandle, Vec2, pos2, vec2};

/// Côté d'un carreau dans `mot.png`, en pixels.
const CELL: usize = 40;
/// Durées, en secondes : départ du dernier carreau, trajet de chacun, début puis fin du fondu.
const LAST: f32 = 0.55;
const TRIP: f32 = 0.5;
const FADE: f32 = 1.3;
const END: f32 = 1.85;

pub struct Splash {
    word: TextureHandle,
    /// Carreaux qui portent un morceau de lettre : colonne et rang.
    tiles: Vec<(usize, usize)>,
    /// Le chronomètre part à la deuxième image : la première, plus longue, fausserait le mouvement.
    start: Option<f64>,
    frames: u8,
}

/// Le mot, découpé en carreaux aux motifs du fond, et la liste de ceux qui servent.
fn word() -> Option<(ColorImage, Vec<(usize, usize)>)> {
    let mask = image::load_from_memory(include_bytes!("../../assets/mot.png")).ok()?.to_luma8();
    let (w, h) = (mask.width() as usize, mask.height() as usize);
    let mut used = std::collections::BTreeSet::new();
    let mut pixels = vec![Color32::TRANSPARENT; w * h];
    for (k, (m, out)) in mask.pixels().zip(&mut pixels).enumerate() {
        if m.0[0] == 0 {
            continue;
        }
        let (x, y) = (k % w, k / w);
        let (i, j) = (x / CELL, y / CELL);
        used.insert((i, j));
        let (u, v) = (((x % CELL) as f32 + 0.5) / CELL as f32, ((y % CELL) as f32 + 0.5) / CELL as f32);
        let [r, g, b] = glass::motif(i, j, u, v);
        // Un joint transparent sépare les carreaux.
        let joint = (u.min(1.0 - u).min(v).min(1.0 - v) * CELL as f32 - 0.8).clamp(0.0, 1.0);
        *out = Color32::from_rgba_unmultiplied(r, g, b, (m.0[0] as f32 * joint) as u8);
    }
    Some((ColorImage::new([w, h], pixels), used.into_iter().collect()))
}

/// Hasard reproductible entre 0 et 1.
fn chance(i: usize, j: usize, salt: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((h ^ (h >> 12)) & 0xffff) as f32 / 65535.0
}

/// Avancement d'un carreau, de 0 à 1 ; le mot se compose de gauche à droite.
fn trip(t: f32, across: f32, luck: f32) -> f32 {
    ((t - LAST * (0.7 * across + 0.3 * luck)) / TRIP).clamp(0.0, 1.0)
}

/// Opacité : pleine, puis en fondu jusqu'à `end`.
fn veil(t: f32, end: f32) -> f32 {
    let x = ((t - FADE) / (end - FADE)).clamp(0.0, 1.0);
    1.0 - x * x * (3.0 - 2.0 * x)
}

impl Splash {
    pub fn new(ctx: &egui::Context) -> Option<Self> {
        let (img, tiles) = word()?;
        let opt = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        Some(Self { word: ctx.load_texture("mot", img, opt), tiles, start: None, frames: 0 })
    }

    /// Dessine par-dessus l'application ; faux quand c'est fini.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let now = ctx.input(|i| i.time);
        self.frames = self.frames.saturating_add(1);
        if self.frames <= 2 {
            self.start = Some(now);
        }
        let mut t = (now - self.start.unwrap_or(now)) as f32;
        // Un clic ou une touche, et l'on passe au fondu.
        let skip = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::PointerButton { pressed: true, .. })));
        if skip && t < FADE {
            t = FADE;
            self.start = Some(now - FADE as f64);
        }
        if t >= END {
            ctx.request_repaint();
            return false;
        }
        let screen = ctx.content_rect();
        let id = Id::unique("lancement");
        // Peint sans passer par la zone ci-dessous : egui la garde invisible à la première image,
        // et l'accueil apparaîtrait un instant avant l'animation.
        let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, id));
        p.rect_filled(screen, 0.0, INK.gamma_multiply(veil(t, END)));
        // Le mot part avant le voile, sinon il se mêle au texte de l'accueil.
        p.add(self.mesh(screen, t, veil(t, FADE + (END - FADE) * 0.6)));
        // Tant que l'accueil est caché, ses boutons ne doivent pas répondre.
        if t < FADE {
            let area = egui::Area::new(id).order(Order::Tooltip).fixed_pos(screen.min).constrain(false).fade_in(false);
            area.show(ctx, |ui| ui.allocate_rect(screen, Sense::click()));
        }
        ctx.request_repaint();
        true
    }

    fn mesh(&self, screen: Rect, t: f32, all: f32) -> Mesh {
        let [w, h] = self.word.resolution().map(|n| n as f32);
        let cell = CELL as f32;
        // Le mot avance à peine vers nous pendant le fondu.
        let k = (screen.width() * 0.62 / w).min(screen.height() * 0.5 / h) * (1.0 + 0.05 * (1.0 - all));
        let origin = screen.center() - vec2(w, h) * k / 2.0;
        let mut mesh = Mesh::with_texture(self.word.id());
        for &(i, j) in &self.tiles {
            let p = trip(t, i as f32 * cell / w, chance(i, j, 1));
            if p == 0.0 {
                continue;
            }
            let back = 1.0 - p;
            let far = back * back * back;
            // Léger dépassement : le carreau se pose, il ne freine pas.
            let size = 1.0 - 2.3 * far + 1.3 * back * back;
            let turn = Rot2::from_angle((chance(i, j, 2) - 0.5) * 4.0 * far);
            let away = Vec2::angled(chance(i, j, 3) * std::f32::consts::TAU) * (90.0 + 160.0 * chance(i, j, 4)) * far;
            let center = origin + vec2(i as f32 + 0.5, j as f32 + 0.5) * cell * k + away;
            let color = Color32::WHITE.gamma_multiply((p * 3.0).min(1.0) * all);
            let first = mesh.vertices.len() as u32;
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let pos: Pos2 = center + turn * (vec2(x - 0.5, y - 0.5) * cell * k * size.max(0.0));
                let uv = pos2((i as f32 + x) * cell / w, (j as f32 + y) * cell / h);
                mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
            }
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first, first + 2, first + 3);
        }
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deux_secondes_au_plus_et_le_mot_complet_avant_le_fondu() {
        const { assert!(END <= 2.0) };
        // Le carreau le plus tardif est posé, et le mot se lit un instant, avant de s'effacer.
        assert_eq!(trip(FADE - 0.2, 1.0, 1.0), 1.0);
        assert_eq!((veil(FADE, END), veil(END, END)), (1.0, 0.0));
        assert_eq!(trip(0.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn l_accueil_est_cache_des_la_premiere_image() {
        let ctx = egui::Context::default();
        let mut splash = Splash::new(&ctx).unwrap();
        for frame in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| assert!(splash.show(ui.ctx())));
            out.textures_delta.clear();
            let screen = ctx.content_rect();
            let hidden = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == INK && r.rect.contains_rect(screen)));
            assert!(hidden, "image {frame}");
        }
    }

    #[test]
    fn le_mot_se_decoupe_en_carreaux_entiers() {
        let (img, tiles) = word().unwrap();
        assert!(img.resolution().iter().all(|n| n % CELL == 0), "{:?}", img.resolution());
        assert!(tiles.len() > 100 && tiles.len() < 400, "{}", tiles.len());
    }
}
