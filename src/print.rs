//! Trombinoscope imprimable des futures classes. Ne contient jamais de tag, de maîtrise,
//! de lien ni de motif : ce document circule.
use crate::model::*;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use krilla::Document;

const REGULAR: &[u8] = include_bytes!("../assets/Atkinson-400.ttf");
const BOLD: &[u8] = include_bytes!("../assets/Atkinson-700.ttf");
const W: f32 = 595.0;
const H: f32 = 842.0;
const MARGIN: f32 = 36.0;
const COLUMNS: usize = 6;
const ROWS: usize = 6;
const TOP: f32 = 96.0;
const PHOTO: (f32, f32) = (57.0, 76.0);

struct Face {
    font: Font,
    metrics: ttf_parser::Face<'static>,
}

impl Face {
    fn new(data: &'static [u8]) -> Self {
        Self {
            font: Font::new(data.into(), 0).expect("police embarquée"),
            metrics: ttf_parser::Face::parse(data, 0).expect("police embarquée"),
        }
    }
    fn width(&self, s: &str, size: f32) -> f32 {
        let units: u32 = s
            .chars()
            .filter_map(|c| self.metrics.glyph_hor_advance(self.metrics.glyph_index(c)?))
            .map(u32::from)
            .sum();
        units as f32 * size / self.metrics.units_per_em() as f32
    }
    /// Coupe avec « … » ce qui dépasse la largeur.
    fn fit(&self, s: &str, size: f32, max: f32) -> String {
        if self.width(s, size) <= max {
            return s.to_owned();
        }
        let mut t: Vec<char> = s.chars().collect();
        while t.pop().is_some() {
            let cut = format!("{}…", t.iter().collect::<String>().trim_end());
            if self.width(&cut, size) <= max {
                return cut;
            }
        }
        String::new()
    }
}

fn ink(s: &mut Surface, r: u8, g: u8, b: u8) {
    s.set_fill(Some(Fill { paint: rgb::Color::new(r, g, b).into(), ..Default::default() }));
}

fn text(s: &mut Surface, f: &Face, x: f32, y: f32, size: f32, t: &str) {
    if !t.is_empty() {
        s.draw_text(Point::from_xy(x, y), f.font.clone(), size, t, false, TextDirection::Auto);
    }
}

pub fn pdf(l: &Level) -> Result<Vec<u8>, String> {
    let (regular, bold) = (Face::new(REGULAR), Face::new(BOLD));
    let place = &l.scenario().placement;
    let mut sheets: Vec<(&str, Vec<&Student>)> = l
        .classes
        .iter()
        .map(|c| (c.name.as_str(), l.students.iter().filter(|s| place.get(&s.id) == Some(&c.id)).collect()))
        .collect();
    let waiting: Vec<&Student> = l.students.iter().filter(|s| !place.contains_key(&s.id)).collect();
    if !waiting.is_empty() {
        sheets.push(("élèves non placés", waiting));
    }
    sheets.retain(|s| !s.1.is_empty());
    if sheets.is_empty() {
        return Err("Il n'y a aucun élève à imprimer.".into());
    }
    let mut doc = Document::new();
    let cell = ((W - 2.0 * MARGIN) / COLUMNS as f32, (H - TOP - 48.0) / ROWS as f32);
    for (name, students) in &sheets {
        let pages = students.len().div_ceil(COLUMNS * ROWS);
        for (n, group) in students.chunks(COLUMNS * ROWS).enumerate() {
            let mut page = doc.start_page_with(PageSettings::from_wh(W, H).ok_or("format de page")?);
            let mut surface = page.surface();
            let s = &mut surface;
            ink(s, 33, 35, 56);
            text(s, &bold, MARGIN, 52.0, 22.0, &bold.fit(&format!("Classe : {name}"), 22.0, W - 2.0 * MARGIN));
            let count = |g| students.iter().filter(|x| x.gender == Some(g)).count();
            let mut info = format!("{} élèves", students.len());
            if students.iter().all(|x| x.gender.is_some()) {
                info += &format!(" ({} filles, {} garçons)", count(Gender::F), count(Gender::G));
            }
            if pages > 1 {
                info += &format!(", page {} sur {pages}", n + 1);
            }
            ink(s, 92, 99, 118);
            text(s, &regular, MARGIN, 70.0, 11.0, &info);
            text(s, &regular, MARGIN, H - 26.0, 7.0, "Document confidentiel : noms et photos d'élèves mineurs. Ne pas diffuser hors de l'établissement.");
            for (i, x) in group.iter().enumerate() {
                let at = (MARGIN + (i % COLUMNS) as f32 * cell.0, TOP + (i / COLUMNS) as f32 * cell.1);
                let image = x.photo.as_ref().and_then(|p| Image::from_jpeg(p.to_vec().into(), true).ok());
                if let Some(image) = image {
                    s.push_transform(&Transform::from_translate(at.0, at.1));
                    s.draw_image(image, Size::from_wh(PHOTO.0, PHOTO.1).ok_or("photo")?);
                    s.pop();
                } else {
                    let mut b = PathBuilder::new();
                    b.push_rect(Rect::from_xywh(at.0, at.1, PHOTO.0, PHOTO.1).ok_or("cadre")?);
                    ink(s, 226, 230, 238);
                    s.draw_path(&b.finish().ok_or("cadre")?);
                    let ini: String = [&x.first, &x.last].iter().filter_map(|n| n.chars().next()).collect();
                    ink(s, 92, 99, 118);
                    text(s, &bold, at.0 + (PHOTO.0 - bold.width(&ini, 20.0)) / 2.0, at.1 + 45.0, 20.0, &ini);
                }
                let max = cell.0 - 7.0;
                ink(s, 33, 35, 56);
                text(s, &bold, at.0, at.1 + PHOTO.1 + 11.0, 8.5, &bold.fit(&x.last, 8.5, max));
                text(s, &regular, at.0, at.1 + PHOTO.1 + 21.5, 8.5, &regular.fit(&x.first, 8.5, max));
                if !x.origin.is_empty() {
                    ink(s, 92, 99, 118);
                    text(s, &regular, at.0, at.1 + PHOTO.1 + 31.0, 7.0, &regular.fit(&format!("Vient de {}", x.origin), 7.0, max));
                }
            }
            surface.finish();
            page.finish();
        }
    }
    doc.finish().map_err(|e| format!("Impression impossible : {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relu par notre propre lecteur de trombinoscopes : noms, classes et photos concordent.
    #[test]
    fn relisible_et_sans_donnee_sensible() {
        let mut p = Project::default();
        p.add_level("3e", 2, 60);
        let entries = crate::trombi::load(include_bytes!("../tests/trombi.pdf").to_vec()).unwrap();
        crate::import::apply_trombi(&mut p, 0, &entries);
        let tag = p.add_tag("SECRET");
        let l = &mut p.levels[0];
        for s in &mut l.students {
            s.tags.insert(tag);
            s.note = "CONFIDENCE".into();
        }
        let ids: Vec<Id> = l.students.iter().map(|s| s.id).collect();
        let (a, b) = (l.classes[0].id, l.classes[1].id);
        l.place(&ids[..40], Some(a));
        l.place(&ids[40..48], Some(b));
        l.lock(&ids[..1], "MOTIF");
        let data = pdf(l).unwrap();
        if let Ok(f) = std::env::var("MOSAIK_SORTIE") {
            std::fs::write(f, &data).unwrap();
        }
        let back = crate::trombi::load(data).unwrap();
        assert_eq!(back.len(), 50);
        assert_eq!(back.iter().filter(|e| e.class == "3eA").count(), 40);
        assert_eq!(back.iter().filter(|e| e.class == "élèves non placés").count(), 2);
        let first = &l.students[0];
        assert!(back[0].name.starts_with(&first.last) && back[0].photo.is_some() == first.photo.is_some());
        assert!(!back.iter().any(|e| ["SECRET", "CONFIDENCE", "MOTIF"].iter().any(|m| e.name.contains(m))));
        assert!(pdf(&Level { scenarios: vec![Scenario::default()], ..Default::default() }).is_err());
    }
}
