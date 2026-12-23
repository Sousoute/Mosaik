//! Élèves inventés, pour essayer l'application sans données réelles.
use crate::{import, model::*};

pub fn project() -> Project {
    let last = ["ARNAUD", "BENALI", "CARON", "DA SILVA", "ESTEVE", "FONTAINE", "GUERIN", "HAMEL", "IBANEZ", "JACQUET", "KONE", "LE GOFF", "MERCIER", "NGUYEN", "OLIVIER", "PEREIRA", "QUENTIN", "ROUSSEL", "SAIDI", "TESSIER", "URBAIN", "VIDAL", "WEBER", "YILMAZ"];
    let first = [("Adèle", 'F'), ("Bilal", 'G'), ("Chloé", 'F'), ("Diego", 'G'), ("Emma", 'F'), ("Félix", 'G'), ("Inès", 'F'), ("Jules", 'G'), ("Kadiatou", 'F'), ("Léo", 'G'), ("Manon", 'F'), ("Noé", 'G'), ("Yasmine", 'F')];
    let mut csv = String::from("Nom;Prénom;Sexe;Classe;Tags\n");
    for i in 0..112usize {
        let (f, g) = first[(i * 5 + i / 13) % 13];
        let mut t = vec![];
        for (n, m, name) in [(0, 6, "Moteur"), (3, 7, "Discret"), (1, 11, "PAP"), (4, 9, "Besoin de cadre"), (2, 8, "À l'aise à l'écrit"), (5, 10, "Latin")] {
            if (i * 7 + i / 4) % m == n % m {
                t.push(name);
            }
        }
        csv += &format!("{};{f};{g};4{};{}\n", last[(i * 11 + i / 24) % 24], ['A', 'B', 'C', 'D'][i % 4], t.join(","));
    }
    let mut p = Project::default();
    p.add_level("3e", 4, 28);
    import::apply(&mut p, 0, &import::parse(&csv));
    if let Some(t) = p.tags.iter_mut().find(|t| t.name == "Latin") {
        t.balance = false;
    }
    for t in p.tags.iter_mut().filter(|t| ["PAP", "Besoin de cadre"].contains(&t.name.as_str())) {
        t.need = true;
    }
    let l = &mut p.levels[0];
    for (i, s) in l.students.iter_mut().enumerate() {
        s.grade = Some([3, 2, 4, 3, 1, 3, 2, 4, 3, 2, 3][(i * 7 + i / 5) % 11]);
        s.photo = crate::photos::portrait(face(i, s.gender == Some(Gender::F))).ok();
    }
    let ids: Vec<Id> = l.students.iter().map(|s| s.id).collect();
    let classes: Vec<Id> = l.classes.iter().map(|c| c.id).collect();
    for (i, id) in ids.iter().enumerate().filter(|(i, _)| i % 14 != 5) {
        l.place(&[*id], Some(classes[(i + i / 14) % 4]));
    }
    l.students[30].doubt = Some(Doubt::MayLeave);
    l.students[31].doubt = Some(Doubt::MayLeave);
    l.students[77].doubt = Some(Doubt::MayCome);
    l.link(&[ids[0], ids[4]], LinkKind::Separate, "Conflit répété cette année");
    l.link(&[ids[1], ids[10]], LinkKind::Together, "");
    p
}

/// Portrait dessiné : personne de réel.
fn face(i: usize, girl: bool) -> image::DynamicImage {
    const SKIN: [u32; 6] = [0xf3cfb3, 0xe8b48f, 0xc98d62, 0x9a6240, 0x6f432b, 0xf6d9c6];
    const HAIR: [u32; 6] = [0x2b1d18, 0x5a3a22, 0x8d5a2b, 0xc98f3f, 0x1c1a1e, 0xa4482a];
    const SHIRT: [u32; 7] = [0xd9503f, 0x2f6db3, 0xf0b43c, 0x3c8a63, 0xf4f1ea, 0x44406b, 0xe58aa0];
    const BACK: [u32; 6] = [0xcfe3ee, 0xf3d9c4, 0xdfe6c8, 0xe6d3e4, 0xcfe6dd, 0xf4e3b2];
    // Mélange simple : chaque trait varie indépendamment des autres.
    let pick = |salt: usize, n: usize| ((i + 1) * [7919, 104_729, 1_299_709, 15_485_863, 32_452_843, 49_979_687][salt] >> 7) % n;
    let (skin, hair, shirt, back) = (SKIN[pick(0, 6)], HAIR[pick(1, 6)], SHIRT[pick(2, 7)], BACK[pick(3, 6)]);
    let style = if girl { 1 + pick(4, 4) } else { [0, 0, 0, 3][pick(4, 4)] };
    let part = pick(5, 3) as f32 * 3.0 - 3.0;
    let oval = |x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0;
    let color = |x: f32, y: f32| {
        let head = oval(x, y, 30.0, 34.0, 12.0, 14.5);
        let fringe = head && y < 27.0 + ((x - 30.0 - part) / 5.0).powi(2) - 2.5;
        if head && !fringe {
            let eye = oval(x, y, 25.0, 35.0, 1.1, 1.5) || oval(x, y, 35.0, 35.0, 1.1, 1.5);
            let smile = (oval(x, y, 30.0, 40.0, 4.2, 3.6)) && !oval(x, y, 30.0, 38.8, 4.6, 3.6) && y > 40.5;
            return if eye || smile { 0x2a1c18 } else { skin };
        }
        if oval(x, y, 30.0, 32.0, 13.0, 15.0) && y < 30.0 {
            return hair;
        }
        if (x - 30.0).abs() < 5.0 && (40.0..54.0).contains(&y) && !(y > 51.0 && (x - 30.0).abs() > 54.0 - y) {
            return skin;
        }
        if oval(x, y, 30.0, 82.0, 25.0, 32.0) {
            return shirt;
        }
        let behind = match style {
            1 => oval(x, y, 30.0, 32.0, 17.5, 18.0) || (32.0..62.0).contains(&y) && (x - 30.0).abs() < 17.5,
            2 => oval(x, y, 30.0, 32.0, 17.0, 17.5) || (32.0..47.0).contains(&y) && (x - 30.0).abs() < 17.0,
            3 => oval(x, y, 30.0, 29.0, 21.0, 20.0),
            4 => oval(x, y, 30.0, 14.0, 7.0, 7.0),
            _ => false,
        };
        if behind { hair } else { back }
    };
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(120, 160, |px, py| {
        let mut sum = [0u32; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let c = color((px as f32 + dx) / 2.0, (py as f32 + dy) / 2.0);
            (0..3).for_each(|k| sum[k] += c >> (16 - 8 * k) & 255);
        }
        image::Rgb(sum.map(|v| (v / 4) as u8))
    }))
}
