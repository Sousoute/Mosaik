//! Lecture d'un trombinoscope Pronote imprimé en PDF depuis le navigateur :
//! une grille de photos, le nom sous chacune, et « Classe : … » en tête.
use crate::photos;
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{Affine, BezPath, Point, Rect};
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageData, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt, font::GlyphRun, interpret_page,
};
use serde_bytes::ByteBuf;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Entry {
    /// Tel qu'imprimé, « NOM Prénom » ; se termine par « … » si Pronote l'a coupé.
    pub name: String,
    pub class: String,
    pub photo: Option<Arc<ByteBuf>>,
}

pub fn is_cut(name: &str) -> bool {
    name.contains('…')
}

struct Glyph {
    x: f64,
    y: f64,
    size: f64,
    text: String,
}
struct Picture {
    rect: Rect,
    key: u128,
    image: image::DynamicImage,
}
#[derive(Clone, Debug)]
struct Line {
    x: f64,
    y: f64,
    size: f64,
    text: String,
}

/// Note ce qui est dessiné et où, au lieu de l'afficher. Les pages sont mises bout à bout.
#[derive(Default)]
struct Reader {
    top: f64,
    glyphs: Vec<Glyph>,
    pictures: Vec<Picture>,
}

impl<'a> Device<'a> for Reader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let text = match g.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => continue,
            };
            let t = props.transform * g.transform();
            let p = t * Point::ZERO;
            // Un cadratin vaut 1000 unités.
            let size = (t * Point::new(0.0, 1000.0)).distance(p);
            self.glyphs.push(Glyph { x: p.x, y: p.y + self.top, size, text });
        }
    }

    fn draw_image(&mut self, img: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let Image::Raster(r) = img else { return };
        let key = r.cache_key();
        r.with_rgba(
            |data, _| {
                let (w, h) = (data.width(), data.height());
                let rect = props.transform.transform_rect_bbox(Rect::new(0.0, 0.0, w as f64, h as f64));
                // Écarte icônes, bandeaux et images de fond.
                let ratio = rect.height() / rect.width();
                if !(20.0..=220.0).contains(&rect.width()) || !(0.95..=1.8).contains(&ratio) {
                    return;
                }
                let image = match data {
                    ImageData::Rgb(d) => image::RgbImage::from_raw(w, h, d.data).map(Into::into),
                    ImageData::Luma(d) => image::GrayImage::from_raw(w, h, d.data).map(Into::into),
                };
                if let Some(image) = image {
                    let rect = rect + hayro_interpret::kurbo::Vec2::new(0.0, self.top);
                    self.pictures.push(Picture { rect, key, image });
                }
            },
            None,
        );
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Assemble les caractères en lignes ; un grand blanc ou le début d'une colonne sépare.
fn lines(mut glyphs: Vec<Glyph>, columns: &[f64]) -> Vec<Line> {
    glyphs.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Vec<Glyph>> = vec![];
    for g in glyphs {
        match rows.last_mut() {
            Some(r) if (g.y - r[0].y).abs() < 1.0 => r.push(g),
            _ => rows.push(vec![g]),
        }
    }
    let mut out: Vec<Line> = vec![];
    for mut row in rows {
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut last = f64::NEG_INFINITY;
        for g in row {
            let gap = g.x - last;
            let starts = columns.iter().any(|c| (g.x - c).abs() < 1.0);
            // Au milieu d'un mot, deux lettres se suivent de moins d'un cadratin : une adresse en pied
            // de page qui croise une colonne n'est donc pas coupée pour former un faux nom.
            if gap > g.size * 1.5 || (starts && gap > g.size * 1.05) {
                out.push(Line { x: g.x, y: g.y, size: g.size, text: String::new() });
            }
            last = g.x;
            out.last_mut().unwrap().text += &g.text;
        }
    }
    for l in &mut out {
        l.text = l.text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    out.retain(|l| !l.text.is_empty());
    out
}

fn class_name(line: &str) -> Option<&str> {
    let (head, tail) = line.split_once(':')?;
    (crate::text::norm(head) == "classe" && !tail.trim().is_empty()).then(|| tail.trim())
}

fn assemble(glyphs: Vec<Glyph>, pictures: Vec<Picture>, pages: &[f64]) -> Vec<Entry> {
    let mut columns: Vec<f64> = vec![];
    for p in &pictures {
        if !columns.iter().any(|c| (c - p.rect.x0).abs() < 2.0) {
            columns.push(p.rect.x0);
        }
    }
    let page = |y: f64| pages.iter().filter(|t| **t <= y).count();
    let copy: Vec<Glyph> = glyphs.iter().map(|g| Glyph { text: g.text.clone(), ..*g }).collect();
    let classes: Vec<(f64, f64, String)> = lines(copy, &[])
        .iter()
        .filter_map(|l| Some((l.y, l.size, class_name(&l.text)?.to_owned())))
        .collect();
    let mut lines = lines(glyphs, &columns);
    lines.retain(|l| {
        columns.iter().any(|c| (l.x - c).abs() < 2.0) && !classes.iter().any(|c| (c.0 - l.y).abs() < 1.0)
    });
    // Taille de caractère des noms : celle des lignes situées juste sous une photo.
    let below = |l: &Line, p: &Picture| {
        (l.x - p.rect.x0).abs() < 2.0 && l.y > p.rect.y1 && l.y - p.rect.y1 < l.size * 2.6 + 6.0
    };
    let mut sizes: Vec<f64> =
        lines.iter().filter(|l| pictures.iter().any(|p| below(l, p))).map(|l| l.size).collect();
    sizes.sort_by(f64::total_cmp);
    let Some(&size) = sizes.get(sizes.len() / 2) else { return vec![] };
    lines.retain(|l| (l.size - size).abs() < size * 0.06);

    // Un nom peut occuper plusieurs lignes serrées dans sa colonne.
    let mut names: Vec<Vec<Line>> = vec![];
    for l in lines {
        match names.iter_mut().rev().find(|n| (n[0].x - l.x).abs() < 2.0) {
            Some(n) if l.y - n.last().unwrap().y < size * 1.6 => n.push(l),
            _ => names.push(vec![l]),
        }
    }
    // Rangées de gauche à droite.
    names.sort_by(|a, b| {
        let (a, b) = (&a[0], &b[0]);
        if (a.y - b.y).abs() < size { a.x.total_cmp(&b.x) } else { a.y.total_cmp(&b.y) }
    });
    names
        .iter()
        .map(|n| {
            let first = &n[0];
            let mut name = String::new();
            for l in n {
                if !name.is_empty() && !name.ends_with('-') {
                    name.push(' ');
                }
                name += &l.text;
            }
            let name = name.replace("...", "…");
            // La photo est juste au-dessus ; un saut de page a pu séparer les deux.
            let photo = pictures
                .iter()
                .filter(|p| (p.rect.x0 - first.x).abs() < 2.0 && p.rect.y1 < first.y)
                .max_by(|a, b| a.rect.y1.total_cmp(&b.rect.y1))
                .filter(|p| {
                    let between = names.iter().any(|m| (m[0].x - first.x).abs() < 2.0 && m[0].y > p.rect.y1 && m[0].y < first.y);
                    below(first, p) || (page(first.y) == page(p.rect.y1 - 1.0) + 1 && !between)
                })
                // La même image pour plusieurs élèves est la silhouette « sans photo ».
                .filter(|p| pictures.iter().filter(|q| q.key == p.key).count() == 1)
                .and_then(|p| photos::portrait(p.image.clone()).ok());
            let class = classes.iter().rfind(|c| c.0 < first.y).map(|c| c.2.clone()).unwrap_or_default();
            Entry { name, class, photo }
        })
        .collect()
}

fn read(data: Vec<u8>) -> Result<Vec<Entry>, String> {
    let pdf = Pdf::new(data).map_err(|_| "PDF illisible ou protégé par un mot de passe".to_owned())?;
    let cache = InterpreterCache::new();
    let mut r = Reader::default();
    let mut pages = vec![];
    for page in pdf.pages().iter() {
        let (w, h) = page.render_dimensions();
        pages.push(r.top);
        let at: Affine = page.initial_transform(true).to_kurbo();
        let mut ctx = Context::new(at, Rect::new(0.0, 0.0, w as f64, h as f64), &cache, page.xref(), InterpreterSettings::default());
        interpret_page(page, &mut ctx, &mut r);
        r.top += h as f64;
    }
    if r.glyphs.is_empty() && !r.pictures.is_empty() {
        return Err("ce PDF est une image (numérisation) : les noms ne peuvent pas être lus".into());
    }
    let v = assemble(r.glyphs, r.pictures, &pages);
    if v.is_empty() { Err("aucune photo avec un nom en dessous n'a été trouvée".into()) } else { Ok(v) }
}

/// Un fichier abîmé ne doit jamais faire tomber l'application.
pub fn load(data: Vec<u8>) -> Result<Vec<Entry>, String> {
    std::panic::catch_unwind(|| read(data)).unwrap_or_else(|_| Err("PDF endommagé".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Produit par tests/trombi.js (élèves inventés). Chaque photo a une couleur propre à son
    /// rang, ce qui permet de vérifier qu'elle est attribuée au bon élève.
    fn check(data: &[u8]) {
        let v = load(data.to_vec()).unwrap();
        let expected: Vec<(&str, &str, i32)> = include_str!("../tests/trombi.txt")
            .lines()
            .map(|l| {
                let c: Vec<&str> = l.split(';').collect();
                (c[0], c[1], c[2].parse().unwrap())
            })
            .collect();
        let got: Vec<(&str, &str)> = v.iter().map(|e| (e.name.as_str(), e.class.as_str())).collect();
        assert_eq!(got, expected.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>());
        for (e, (name, _, rank)) in v.iter().zip(expected) {
            match &e.photo {
                None => assert_eq!(rank, -1, "{name} devrait avoir une photo"),
                Some(p) => {
                    let c = image::load_from_memory(p).unwrap().to_rgb8();
                    let c = c.get_pixel(120, 160).0;
                    let want = [rank * 37 % 256, rank * 91 % 256, rank * 151 % 256];
                    assert!(c.iter().zip(want).all(|(a, b)| (*a as i32 - b).abs() < 12), "{name} : {c:?} {want:?}");
                }
            }
        }
    }

    #[test]
    fn noms_classes_et_photos() {
        check(include_bytes!("../tests/trombi.pdf"));
    }

    #[test]
    fn fichiers_inattendus() {
        assert!(load(b"pas un pdf".to_vec()).is_err());
        let full = include_bytes!("../tests/trombi.pdf");
        let _ = load(full[..full.len() / 2].to_vec());
    }

    /// Diagnostic d'un vrai fichier sans afficher aucun nom :
    /// MOSAIK_PDF=fichier.pdf cargo test diagnostic -- --ignored --nocapture
    #[test]
    #[ignore]
    fn diagnostic() {
        let v = load(std::fs::read(std::env::var("MOSAIK_PDF").unwrap()).unwrap()).unwrap();
        let mask = |s: &str| -> String {
            s.chars().map(|c| if c.is_uppercase() { 'X' } else if c.is_alphabetic() { 'x' } else { c }).collect()
        };
        println!("{} élèves, {} avec photo, {} coupés", v.len(), v.iter().filter(|e| e.photo.is_some()).count(), v.iter().filter(|e| is_cut(&e.name)).count());
        v.iter().for_each(|e| println!("{} | classe {}", mask(&e.name), mask(&e.class)));
    }
}
