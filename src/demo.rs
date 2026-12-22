//! Élèves inventés, pour essayer l'application sans données réelles.
use crate::{import, model::*};

pub fn project() -> Project {
    let last = ["ARNAUD", "BENALI", "CARON", "DA SILVA", "ESTEVE", "FONTAINE", "GUERIN", "HAMEL", "IBANEZ", "JACQUET", "KONE", "LE GOFF", "MERCIER", "NGUYEN", "OLIVIER", "PEREIRA", "QUENTIN", "ROUSSEL", "SAIDI", "TESSIER", "URBAIN", "VIDAL", "WEBER", "YILMAZ"];
    let first = [("Adèle", 'F'), ("Bilal", 'G'), ("Chloé", 'F'), ("Diego", 'G'), ("Emma", 'F'), ("Félix", 'G'), ("Inès", 'F'), ("Jules", 'G'), ("Kadiatou", 'F'), ("Léo", 'G'), ("Manon", 'F'), ("Noé", 'G'), ("Yasmine", 'F')];
    let mut csv = String::from("Nom;Prénom;Sexe;Classe;Tags\n");
    for i in 0..84usize {
        let (f, g) = first[(i * 5 + i / 13) % 13];
        let mut t = vec![];
        for (n, m, name) in [(0, 6, "Moteur"), (3, 7, "Discret"), (1, 11, "PAP"), (4, 9, "Besoin de cadre"), (2, 8, "À l'aise à l'écrit"), (5, 10, "Latin")] {
            if (i * 7 + i / 4) % m == n % m {
                t.push(name);
            }
        }
        csv += &format!("{};{f};{g};4{};{}\n", last[(i * 11 + i / 24) % 24], ['A', 'B', 'C'][i % 3], t.join(","));
    }
    let mut p = Project::default();
    p.add_level("3e", 3, 28);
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
    }
    let ids: Vec<Id> = l.students.iter().map(|s| s.id).collect();
    let classes: Vec<Id> = l.classes.iter().map(|c| c.id).collect();
    for (i, id) in ids.iter().enumerate().filter(|(i, _)| i % 6 != 5) {
        l.place(&[*id], Some(classes[(i + i / 9) % 3]));
    }
    l.link(&[ids[0], ids[4]], LinkKind::Separate, "Conflit répété cette année");
    l.link(&[ids[1], ids[10]], LinkKind::Together, "");
    p
}
