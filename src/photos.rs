//! Association photo ↔ élève d'après le nom du fichier.
use crate::model::{Id, Student};
use crate::text::tokens;
use serde_bytes::ByteBuf;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
pub enum Match {
    One(Id),
    Ambiguous,
    None,
}

pub fn match_file(stem: &str, students: &[Student]) -> Match {
    let file = tokens(stem);
    let joined = file.concat();
    let mut hits = vec![];
    for s in students {
        let (l, f) = (tokens(&s.last), tokens(&s.first));
        if l.is_empty() && f.is_empty() {
            continue;
        }
        let exact = joined == [l.concat(), f.concat()].concat() || joined == [f.concat(), l.concat()].concat();
        // Sinon, tout le nom doit figurer dans le fichier, et le reste ne peut être qu'un
        // numéro, une date ou une classe : un mot de trop peut désigner quelqu'un d'autre.
        let mut rest = file.clone();
        let all = l.iter().chain(&f).all(|t| match rest.iter().position(|r| r == t) {
            Some(i) => {
                rest.remove(i);
                true
            }
            None => false,
        });
        if exact || (all && rest.iter().all(|r| r.chars().any(|c| c.is_ascii_digit()))) {
            hits.push(s.id);
        }
    }
    match hits[..] {
        [] => Match::None,
        [id] => Match::One(id),
        _ => Match::Ambiguous,
    }
}

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["jpg", "jpeg", "png", "webp", "bmp"].contains(&e.to_lowercase().as_str())
    })
}

/// Recadre au format portrait 3:4 (haut de l'image privilégié) et réduit à 240 × 320.
pub fn shrink(bytes: &[u8]) -> Result<Arc<ByteBuf>, String> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    let err = |e: image::ImageError| format!("image illisible ({e})");
    let mut dec = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(err)?;
    let orientation = dec.orientation().map_err(err)?;
    let mut img = DynamicImage::from_decoder(dec).map_err(err)?;
    img.apply_orientation(orientation);
    portrait(img)
}

/// Même recadrage pour une image déjà décodée.
pub fn portrait(img: image::DynamicImage) -> Result<Arc<ByteBuf>, String> {
    use image::imageops::FilterType;
    let (w, h) = (img.width(), img.height());
    let (cw, ch) = if w * 4 > h * 3 { ((h * 3 / 4).max(1), h) } else { (w, (w * 4 / 3).clamp(1, h)) };
    let img = img
        .crop_imm((w - cw) / 2, (h - ch) / 4, cw, ch)
        .resize_exact(240, 320, FilterType::Triangle)
        .to_rgb8();
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&img).map_err(|e| e.to_string())?;
    Ok(Arc::new(ByteBuf::from(out)))
}

#[derive(Default)]
pub struct Loaded {
    pub photos: Vec<(Id, Arc<ByteBuf>)>,
    pub problems: Vec<String>,
}

/// Fichiers ou dossiers (un seul niveau de sous-dossiers, par exemple un par classe).
pub fn load(paths: &[PathBuf], students: &[Student]) -> Loaded {
    let list = |d: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect()
    };
    let mut files = vec![];
    for p in paths {
        if p.is_dir() {
            for q in list(p) {
                if q.is_dir() { files.extend(list(&q)) } else { files.push(q) }
            }
        } else {
            files.push(p.clone());
        }
    }
    files.retain(|f| is_image(f));
    files.sort();
    let mut out = Loaded::default();
    if files.is_empty() {
        out.problems.push("Aucune image (jpg, png, webp, bmp) trouvée.".into());
    }
    for f in files {
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match match_file(&f.file_stem().unwrap_or_default().to_string_lossy(), students) {
            Match::None => out.problems.push(format!("{name} : aucun élève à ce nom")),
            Match::Ambiguous => out.problems.push(format!("{name} : plusieurs élèves possibles")),
            Match::One(id) if out.photos.iter().any(|p| p.0 == id) => {
                out.problems.push(format!("{name} : cet élève a déjà une photo dans ce lot"))
            }
            Match::One(id) => match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| shrink(&b)) {
                Ok(p) => out.photos.push((id, p)),
                Err(e) => out.problems.push(format!("{name} : {e}")),
            },
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(id: Id, last: &str, first: &str) -> Student {
        Student { id, last: last.into(), first: first.into(), ..Default::default() }
    }

    #[test]
    fn association_par_nom() {
        let v = [s(1, "DURAND-PETIT", "Léa"), s(2, "MARTIN", "Tom"), s(3, "MARTIN", "Tom"), s(4, "LE GALL", "Zoé")];
        assert_eq!(match_file("durand_petit.lea", &v), Match::One(1));
        assert_eq!(match_file("DURANDPETIT Le\u{301}a", &v), Match::One(1));
        assert_eq!(match_file("4A - Zoé LE GALL 2024", &v), Match::One(4));
        assert_eq!(match_file("LEGALL_Zoe", &v), Match::One(4));
        assert_eq!(match_file("MARTIN Tom", &v), Match::Ambiguous);
        assert_eq!(match_file("LE GALL Zoé Marie", &v), Match::None);
        assert_eq!(match_file("DURAND Léa", &v), Match::None);
    }

    #[test]
    fn photo_reduite_et_fichier_abime_signale() {
        let mut png = vec![];
        image::RgbImage::new(900, 700)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let out = image::load_from_memory(&shrink(&png).unwrap()).unwrap();
        assert_eq!((out.width(), out.height()), (240, 320));
        assert!(shrink(b"pas une image").is_err());
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("4A")).unwrap();
        std::fs::write(d.path().join("4A/MARTIN Tom.PNG"), &png).unwrap();
        std::fs::write(d.path().join("Inconnu.png"), &png).unwrap();
        let l = load(&[d.path().into()], &[s(2, "MARTIN", "Tom")]);
        assert_eq!((l.photos.len(), l.problems.len()), (1, 1));
    }
}
