use crate::model::{Gender, Level, Tag};

/// CSV pour tableur français : UTF-8 avec BOM, points-virgules.
pub fn csv(level: &Level, tags: &[Tag], with_tags: bool) -> String {
    let mut w = csv::WriterBuilder::new().delimiter(b';').from_writer(vec![]);
    let mut head = vec!["Classe future", "Nom", "Prénom", "Sexe", "Né(e) le", "Classe actuelle"];
    if with_tags {
        head.extend(["Maîtrise", "Tags", "Présence"]);
    }
    // Un tableur exécuterait une cellule commençant par = + - @.
    let safe = |s: &str| if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_owned() };
    w.write_record(&head).unwrap();
    let mut rows = |class: Option<u64>, name: &str| {
        for s in level.students.iter().filter(|s| level.scenario().placement.get(&s.id).copied() == class) {
            let sex = match s.gender {
                Some(Gender::F) => "F",
                Some(Gender::G) => "G",
                None => "",
            };
            let mut r = vec![safe(name), safe(&s.last), safe(&s.first), sex.into(), safe(&s.birth), safe(&s.origin)];
            if with_tags {
                let names: Vec<&str> =
                    tags.iter().filter(|t| s.tags.contains(&t.id)).map(|t| t.name.as_str()).collect();
                r.push(s.grade.map_or(String::new(), |g| g.to_string()));
                r.push(safe(&names.join(", ")));
                r.push(s.doubt.map_or("", |d| d.label()).into());
            }
            w.write_record(&r).unwrap();
        }
    };
    for c in &level.classes {
        rows(Some(c.id), &c.name);
    }
    rows(None, "À placer");
    format!("\u{feff}{}", String::from_utf8(w.into_inner().unwrap()).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{import, model::Project};
    #[test]
    fn export_par_classe_relisible() {
        let mut p = Project::default();
        p.add_level("3e", 2, 28);
        import::apply(&mut p, 0, &import::parse("Nom;Prénom;Tags\nA;Léa;PAP\nB;=1+1;\n"));
        let (b, c) = (p.levels[0].students[1].id, p.levels[0].classes[0].id);
        p.levels[0].place(&[b], Some(c));
        p.levels[0].students[0].doubt = Some(crate::model::Doubt::MayLeave);
        let out = csv(&p.levels[0], &p.tags, true);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[1], "3eA;B;'=1+1;;;;;;");
        assert_eq!(lines[2], "À placer;A;Léa;;;;;PAP;Départ possible");
        assert!(!csv(&p.levels[0], &p.tags, false).contains("PAP"));
        assert!(!csv(&p.levels[0], &p.tags, false).contains("Départ"));
        let back = import::parse(&out);
        assert!(import::has_name(&back.fields));
    }
}
