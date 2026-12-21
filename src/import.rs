//! Import d'une liste d'élèves (CSV Pronote ou tableau collé).
use crate::model::{Gender, Id, Project, Student};
use crate::text::{norm, tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Ignore,
    FullName,
    Last,
    First,
    Gender,
    Birth,
    Origin,
    Tags,
}

impl Field {
    pub const ALL: [(Field, &'static str); 8] = [
        (Field::Ignore, "Ignorer"),
        (Field::FullName, "Nom et prénom"),
        (Field::Last, "Nom"),
        (Field::First, "Prénom"),
        (Field::Gender, "Sexe"),
        (Field::Birth, "Date de naissance"),
        (Field::Origin, "Classe actuelle"),
        (Field::Tags, "Tags"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|f| f.0 == self).unwrap().1
    }
}

pub fn decode(bytes: &[u8]) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    /// Nombre de lignes à passer : en-têtes et éventuel titre au-dessus.
    pub skip: usize,
    pub fields: Vec<Field>,
}

fn guess_field(h: &str) -> Field {
    let n = norm(h);
    let t = tokens(h);
    let has = |w: &str| t.iter().any(|x| x == w);
    if n.contains("responsable") || has("mere") || has("pere") {
        Field::Ignore
    } else if (has("nom") && has("prenom")) || n == "eleve" || n == "eleves" {
        Field::FullName
    } else if n == "nom" || n == "nom de famille" || n == "nom eleve" || n == "nom de l eleve" {
        Field::Last
    } else if n == "prenom" || n == "prenoms" || n == "prenom eleve" || n == "prenom de l eleve" {
        Field::First
    } else if n == "sexe" || n == "genre" || n == "s" || n == "civilite" {
        Field::Gender
    } else if n == "ne le" || n == "nee le" || n == "ne e le" || n.contains("naissance") && !has("lieu") && !has("ville") && !has("pays") {
        Field::Birth
    } else if n == "classe" || n == "classes" || n == "division" || n == "classe actuelle" {
        Field::Origin
    } else if n == "tags" || n == "tag" {
        Field::Tags
    } else {
        Field::Ignore
    }
}

pub fn parse(text: &str) -> Table {
    let text = text.trim_start_matches('\u{feff}');
    let head: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(10).collect();
    let score = |d: char| head.iter().map(|l| l.matches(d).count()).sum::<usize>();
    let delimiter = ['\t', ';', ','].into_iter().rev().max_by_key(|d| {
        // Une tabulation ou un point-virgule l'emporte sur des virgules présentes dans le texte.
        let s = score(*d);
        if *d == ',' { s } else { s * 3 }
    });
    let rows: Vec<Vec<String>> = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter.unwrap_or(';') as u8)
        .from_reader(text.as_bytes())
        .records()
        .filter_map(Result::ok)
        .map(|r| r.iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).collect())
        .filter(|r: &Vec<String>| r.iter().any(|c| !c.is_empty()))
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let hits = |r: &Vec<String>| r.iter().filter(|c| guess_field(c) != Field::Ignore).count();
    let header = (0..rows.len().min(10)).rev().max_by_key(|i| hits(&rows[*i])).filter(|i| hits(&rows[*i]) > 0);
    let mut fields = vec![Field::Ignore; width];
    if let Some(h) = header {
        for (i, c) in rows[h].iter().enumerate() {
            let f = guess_field(c);
            if f == Field::Tags || !fields.contains(&f) {
                fields[i] = f;
            }
        }
    } else if width == 1 {
        fields[0] = Field::FullName;
    }
    Table { rows, skip: header.map_or(0, |h| h + 1), fields }
}

/// « DE LA TOUR Jean-Marc » → (« DE LA TOUR », « Jean-Marc ») : Pronote met le nom en capitales.
pub fn split_name(full: &str) -> (String, String) {
    let words: Vec<&str> = full.split_whitespace().collect();
    let caps = |w: &str| w.chars().any(char::is_alphabetic) && !w.chars().any(char::is_lowercase);
    let mut n = words.iter().take_while(|w| caps(w)).count();
    if n == 0 && words.last().is_some_and(|w| caps(w)) {
        // « Jean DUPONT »
        let k = words.iter().take_while(|w| !caps(w)).count();
        return (words[k..].join(" "), words[..k].join(" "));
    }
    if n == words.len() || n == 0 {
        n = 1.min(words.len());
    }
    (words[..n].join(" "), words[n..].join(" "))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub added: usize,
    pub updated: usize,
    pub duplicates: usize,
    /// Numéros (à partir de 1) des lignes sans nom, donc ignorées.
    pub nameless: Vec<usize>,
}

fn gender(s: &str) -> Option<Gender> {
    match norm(s).as_str() {
        "f" | "fille" | "feminin" | "mme" | "mlle" | "femme" | "2" => Some(Gender::F),
        "g" | "m" | "h" | "garcon" | "masculin" | "homme" | "1" => Some(Gender::G),
        _ => None,
    }
}

pub fn has_name(fields: &[Field]) -> bool {
    fields.iter().any(|f| matches!(f, Field::FullName | Field::Last))
}

pub fn apply(p: &mut Project, level: usize, t: &Table) -> Report {
    let mut rep = Report::default();
    let mut seen: Vec<Id> = vec![];
    let mut seen_rows: Vec<&Vec<String>> = vec![];
    for (i, row) in t.rows.iter().enumerate().skip(t.skip) {
        let mut s = Student::default();
        let mut tags = vec![];
        for (cell, f) in row.iter().zip(&t.fields) {
            let v = cell.clone();
            match f {
                Field::Ignore => {}
                Field::FullName => (s.last, s.first) = split_name(cell),
                Field::Last => s.last = v,
                Field::First => s.first = v,
                Field::Gender => s.gender = gender(cell),
                Field::Birth => s.birth = v,
                Field::Origin => s.origin = v,
                Field::Tags => tags.extend(cell.split([',', ';', '/']).map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned)),
            }
        }
        if s.name().is_empty() {
            rep.nameless.push(i + 1);
            continue;
        }
        if seen_rows.contains(&row) {
            rep.duplicates += 1;
            continue;
        }
        seen_rows.push(row);
        s.tags = tags.iter().map(|n| p.add_tag(n)).collect();

        let key = norm(&s.name());
        let differ = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && a != b;
        let same = p.levels[level].students.iter().position(|e| {
            !seen.contains(&e.id)
                && norm(&e.name()) == key
                && !differ(&e.birth, &s.birth)
                // Sans date de naissance, seule la classe actuelle distingue deux homonymes.
                && ((!e.birth.is_empty() && e.birth == s.birth) || !differ(&e.origin, &s.origin))
        });
        if let Some(k) = same {
            let e = &mut p.levels[level].students[k];
            e.gender = s.gender.or(e.gender);
            if !s.birth.is_empty() {
                e.birth = s.birth;
            }
            if !s.origin.is_empty() {
                e.origin = s.origin;
            }
            e.tags.extend(s.tags);
            seen.push(e.id);
            rep.updated += 1;
        } else {
            s.id = p.new_id();
            seen.push(s.id);
            p.levels[level].students.push(s);
            rep.added += 1;
        }
    }
    p.levels[level].sort();
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::default();
        p.add_level("3e", 2, 28);
        p
    }
    const CSV: &str = "Élèves de 4e\nNom;Prénom;Né(e) le;Sexe;Classe\nDURAND;Léa;01/02/2012;F;4A\n\"LE GALL\";Loïc;03/04/2012;M;4B\n";

    #[test]
    fn windows_1252_garde_les_accents() {
        let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(CSV);
        assert!(std::str::from_utf8(&bytes).is_err());
        assert_eq!(decode(&bytes), CSV);
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(CSV.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&utf16), CSV);
    }

    #[test]
    fn colonnes_reconnues_sous_un_titre() {
        let t = parse(CSV);
        assert_eq!(t.skip, 2);
        assert_eq!(t.fields, [Field::Last, Field::First, Field::Birth, Field::Gender, Field::Origin]);
        let mut p = project();
        assert_eq!(apply(&mut p, 0, &t).added, 2);
        let s = &p.levels[0].students[1];
        assert_eq!((s.last.as_str(), s.first.as_str(), s.gender, s.origin.as_str()), ("LE GALL", "Loïc", Some(Gender::G), "4B"));
    }

    #[test]
    fn collage_avec_tabulations_et_nom_complet() {
        let t = parse("Élève\tClasse\tTags\nDE LA TOUR Jean-Marc\t4A\tPAP, Moteur\n");
        let mut p = project();
        apply(&mut p, 0, &t);
        let s = &p.levels[0].students[0];
        assert_eq!((s.last.as_str(), s.first.as_str(), s.tags.len()), ("DE LA TOUR", "Jean-Marc", 2));
        assert_eq!(split_name("Jean DUPONT"), ("DUPONT".into(), "Jean".into()));
    }

    #[test]
    fn simple_liste_de_noms() {
        let t = parse("DURAND Léa\nMARTIN Tom\n");
        assert_eq!((t.skip, &t.fields[..]), (0, &[Field::FullName][..]));
    }

    #[test]
    fn reimport_sans_doublon_ni_perte() {
        let mut p = project();
        apply(&mut p, 0, &parse(CSV));
        let tag = p.add_tag("PAP");
        let id = p.levels[0].students[0].id;
        let class = p.levels[0].classes[0].id;
        p.levels[0].students[0].tags.insert(tag);
        p.levels[0].place(&[id], Some(class));
        let r = apply(&mut p, 0, &parse(&CSV.replace("4A", "4C")));
        assert_eq!((r.added, r.updated), (0, 2));
        let s = p.levels[0].student(id).unwrap();
        assert!(s.tags.contains(&tag) && s.origin == "4C");
        assert_eq!(p.levels[0].scenario().placement[&id], class);
    }

    #[test]
    fn homonymes_distincts_lignes_identiques_ignorees() {
        let t = parse("Nom;Prénom;Classe\nMARTIN;Léa;4A\nMARTIN;Léa;4B\nMARTIN;Léa;4B\n;;4B\n");
        let mut p = project();
        let r = apply(&mut p, 0, &t);
        assert_eq!((r.added, r.duplicates, r.nameless), (2, 1, vec![5]));
        let r = apply(&mut p, 0, &t);
        assert_eq!((r.added, r.updated), (0, 2));
    }
}
