//! Tableau comparatif des classes, et effet d'un déplacement calculé avant de lâcher la carte.
use super::board::{Focus, describe};
use super::theme::*;
use crate::model::*;
use eframe::egui::Color32;

/// Effectif, et écart en élèves s'il mérite d'être signalé.
pub type Cell = (usize, Option<i32>);

pub struct Row {
    pub name: String,
    pub color: Color32,
    pub focus: Option<Focus>,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tone {
    Bad,
    Good,
    Plain,
}

/// Lignes du tableau. Elles ne dépendent que des élèves, jamais de leur placement : le tableau
/// garde donc sa hauteur pendant qu'on déplace une carte.
pub fn rows(level: &Level, alerts: &[Alert], tags: &[Tag]) -> Vec<Row> {
    let stats = level.stats(level.scenario(), tags);
    let row = |name: &str, color: Color32, focus: Option<Focus>, count: &dyn Fn(Id, &Stats) -> usize, gap: &dyn Fn(&Alert) -> Option<i32>| Row {
        name: name.into(),
        color,
        focus,
        cells: level.classes.iter().map(|c| (count(c.id, &stats[&c.id]), alerts.iter().filter(|a| a.class() == Some(c.id)).find_map(gap))).collect(),
    };
    let none = Color32::TRANSPARENT;
    let some = |f: &dyn Fn(&Student) -> bool| level.students.iter().any(f);
    let mut v = vec![];
    if some(&|s| s.gender.is_some()) {
        v.push(row("Filles", none, None, &|_, s| s.f, &|a| if let Alert::Girls { gap, .. } = a { Some(*gap) } else { None }));
    }
    if some(&|s| s.grade.is_some()) {
        for (i, name) in GRADES.iter().enumerate() {
            let g = i as u8 + 1;
            v.push(row(name, RAMP[i].0, Some(Focus::Grade(g)), &|_, s| s.grades[i], &|a| match a {
                Alert::Grade { grade, gap, .. } if *grade == g => Some(*gap),
                _ => None,
            }));
        }
    }
    if some(&|s| needs(s, tags) >= CUMUL) {
        v.push(row("Besoins cumulés", none, Some(Focus::Cumul), &|_, s| s.cumul, &|a| if let Alert::Cumul { gap, .. } = a { Some(*gap) } else { None }));
    }
    if some(&|s| !s.origin.is_empty()) {
        let n = |c: Id| alerts.iter().filter(|a| matches!(a, Alert::Alone { class, .. } if *class == c)).count();
        v.push(row("Élèves isolés", none, Some(Focus::Alone), &|c, _| n(c), &|a| matches!(a, Alert::Alone { .. }).then_some(0)));
    }
    if some(&|s| s.doubt.is_some()) {
        v.push(row("Incertains", none, Some(Focus::Doubt), &|_, s| s.doubt, &|_| None));
    }
    for t in tags.iter().filter(|t| some(&|s| s.tags.contains(&t.id))) {
        v.push(row(&t.name, rgb(t.color), Some(Focus::Tag(t.id)), &|_, s| s.tags.get(&t.id).copied().unwrap_or(0), &|a| match a {
            Alert::Tag { tag, gap, .. } if *tag == t.id => Some(*gap),
            _ => None,
        }));
    }
    v
}

/// Une case du tableau s'améliore-t-elle ? Seuls comptent les écarts signalés : les autres
/// varient à chaque déplacement sans rien vouloir dire.
pub fn verdict(was: Cell, now: Cell, focus: Option<Focus>) -> (Tone, &'static str) {
    if focus == Some(Focus::Alone) {
        return match now.0.cmp(&was.0) {
            std::cmp::Ordering::Greater => (Tone::Bad, ""),
            std::cmp::Ordering::Less => (Tone::Good, ""),
            _ => (Tone::Plain, ""),
        };
    }
    match (was.1.map(i32::abs), now.1.map(i32::abs)) {
        (None, Some(_)) => (Tone::Bad, "nouvel écart"),
        (Some(_), None) => (Tone::Good, "écart résolu"),
        (Some(a), Some(b)) if b > a => (Tone::Bad, "écart aggravé"),
        (Some(a), Some(b)) if b < a => (Tone::Good, "écart réduit"),
        _ => (Tone::Plain, ""),
    }
}

pub struct Preview {
    pub head: String,
    pub lines: Vec<(Tone, String)>,
    /// Tableau tel qu'il serait ; vide si les données sont masquées.
    pub rows: Vec<Row>,
}

/// Lignes montrées près de la carte : au-delà, on ne lit plus en déplaçant.
const MOST: usize = 6;

pub fn preview(level: &Level, tags: &[Tag], threshold: u32, ids: &[Id], class: Option<Id>, hide: bool) -> Option<Preview> {
    let mut then = level.clone();
    let kept = then.place(ids, class);
    let (was, now) = (&level.scenario().placement, &then.scenario().placement);
    if kept == 0 && was == now {
        return None;
    }
    let head = match class.and_then(|c| level.classes.iter().find(|x| x.id == c)) {
        Some(c) => format!("{} : {} / {}", c.name, now.values().filter(|x| **x == c.id).count(), c.capacity),
        None => "À placer".into(),
    };
    let mut lines = vec![];
    if kept > 0 {
        lines.push((Tone::Bad, if kept == 1 { "Élève verrouillé : restera en place".into() } else { format!("{kept} élèves verrouillés resteront en place") }));
    }
    if hide || was == now {
        return Some(Preview { head, lines, rows: vec![] });
    }
    let (old, new) = (level.alerts(level.scenario(), tags, threshold), then.alerts(then.scenario(), tags, threshold));
    let (before, after) = (rows(level, &old, tags), rows(&then, &new, tags));
    if old.len() != new.len() {
        let tone = if new.len() > old.len() { Tone::Bad } else { Tone::Good };
        lines.push((tone, format!("Points à regarder : de {} à {}", old.len(), new.len())));
    }
    // « À séparer de X » se lit plus vite que le lien entier, sauf si les deux élèves bougent.
    let link = |l: &Link, ok: bool| {
        let other = match (ids.contains(&l.a), ids.contains(&l.b)) {
            (true, false) => level.student(l.b),
            (false, true) => level.student(l.a),
            _ => None,
        };
        let Some(o) = other else { return if ok { format!("Lien respecté : {}", describe(level, l)) } else { describe(level, l) } };
        let how = match (l.kind, ok) {
            (LinkKind::Separate, true) => "Séparé de",
            (LinkKind::Separate, false) => "À séparer de",
            (LinkKind::Together, true) => "Réuni avec",
            (LinkKind::Together, false) => "À garder avec",
        };
        format!("{how} {}", o.name())
    };
    let mut more = vec![];
    for a in &new {
        match a {
            Alert::Link(l) if !old.contains(a) => more.push((Tone::Bad, link(l, false))),
            Alert::Over { class: c, by } if Some(*c) == class => more.push((Tone::Bad, format!("Effectif dépassé de {by}"))),
            _ => {}
        }
    }
    for a in &old {
        if let Alert::Link(l) = a
            && !new.contains(a)
        {
            more.push((Tone::Good, link(l, true)));
        }
    }
    for (i, c) in level.classes.iter().enumerate() {
        let target = Some(c.id) == class;
        if !target && !ids.iter().any(|id| was.get(id) == Some(&c.id)) {
            continue;
        }
        for (b, a) in before.iter().zip(&after) {
            let (b, n) = (b.cells[i], a.cells[i]);
            let (tone, why) = verdict(b, n, a.focus);
            // De la classe quittée, on ne dit que ce qui compte.
            if tone == Tone::Plain && (!target || b.0 == n.0) {
                continue;
            }
            let name = if matches!(a.focus, Some(Focus::Grade(_))) { format!("Maîtrise {}", a.name.to_lowercase()) } else { a.name.clone() };
            let from = if target { String::new() } else { format!("{}, ", c.name) };
            let count = if b.0 == n.0 { n.0.to_string() } else { format!("de {} à {}", b.0, n.0) };
            more.push((tone, format!("{from}{name} : {count}{}{why}", if why.is_empty() { "" } else { ", " })));
        }
    }
    // Le tri est stable : liens et effectif restent en tête de leur groupe.
    more.sort_by_key(|x| x.0);
    let left = more.len().saturating_sub(MOST);
    lines.extend(more.into_iter().take(MOST));
    if left > 0 {
        lines.push((Tone::Plain, if left == 1 { "et 1 autre changement".into() } else { format!("et {left} autres changements") }));
    }
    Some(Preview { head, lines, rows: after })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deux classes ; `n` filles puis `m` garçons dans chacune.
    fn level(counts: [(usize, usize); 2]) -> (Level, Vec<Tag>) {
        let mut p = Project::default();
        p.add_level("3e", 2, 10);
        let mut id = 1000;
        let l = &mut p.levels[0];
        for (k, (n, m)) in counts.into_iter().enumerate() {
            let class = l.classes[k].id;
            for i in 0..n + m {
                id += 1;
                let gender = Some(if i < n { Gender::F } else { Gender::G });
                l.students.push(Student { id, last: format!("N{id}"), first: "A".into(), gender, ..Default::default() });
                l.place(&[id], Some(class));
            }
        }
        (p.levels.remove(0), p.tags)
    }

    #[test]
    fn annonce_un_ecart_resolu_sans_rien_modifier() {
        let (l, tags) = level([(6, 2), (2, 6)]);
        let before = l.scenario().placement.clone();
        let p = preview(&l, &tags, 2, &[1001], Some(l.classes[1].id), false).unwrap();
        assert_eq!(l.scenario().placement, before);
        assert_eq!(p.head, "3eB : 9 / 10");
        assert!(p.lines.contains(&(Tone::Good, "Points à regarder : de 2 à 0".into())), "{:?}", p.lines);
        assert!(p.lines.contains(&(Tone::Good, "Filles : de 2 à 3, écart résolu".into())), "{:?}", p.lines);
        assert!(p.lines.contains(&(Tone::Good, "3eA, Filles : de 6 à 5, écart résolu".into())), "{:?}", p.lines);
        assert_eq!(p.rows[0].cells.iter().map(|c| c.0).collect::<Vec<_>>(), [5, 3]);
    }

    #[test]
    fn annonce_un_ecart_cree_un_effectif_depasse_et_un_lien() {
        let (mut l, tags) = level([(5, 5), (5, 5)]);
        l.link(&[1011, 1001], LinkKind::Separate, "");
        let p = preview(&l, &tags, 1, &[1011], Some(l.classes[0].id), false).unwrap();
        assert_eq!(p.head, "3eA : 11 / 10");
        assert!(p.lines[0].1.starts_with("Points à regarder : de 0 à "), "{:?}", p.lines);
        for start in ["À séparer de N1001 A", "Effectif dépassé de 1"] {
            assert!(p.lines.iter().any(|x| x.0 == Tone::Bad && x.1.starts_with(start)), "{:?}", p.lines);
        }
        l.place(&[1011], Some(l.classes[0].id));
        let p = preview(&l, &tags, 1, &[1011], Some(l.classes[1].id), false).unwrap();
        assert!(p.lines.contains(&(Tone::Good, "Séparé de N1001 A".into())), "{:?}", p.lines);
    }

    #[test]
    fn se_tait_quand_rien_ne_change_ou_que_les_donnees_sont_masquees() {
        let (mut l, tags) = level([(6, 2), (2, 6)]);
        let (a, b) = (l.classes[0].id, l.classes[1].id);
        assert!(preview(&l, &tags, 2, &[1001], Some(a), false).is_none());
        let p = preview(&l, &tags, 2, &[1001], Some(b), true).unwrap();
        assert!(p.lines.is_empty() && p.rows.is_empty() && p.head == "3eB : 9 / 10");
        l.lock(&[1001], "");
        let p = preview(&l, &tags, 2, &[1001], Some(b), false).unwrap();
        assert_eq!(p.lines, [(Tone::Bad, "Élève verrouillé : restera en place".to_owned())]);
    }

    #[test]
    fn le_tableau_garde_ses_lignes_quel_que_soit_le_placement() {
        let mut p = crate::demo::project();
        let count = |p: &Project| rows(&p.levels[0], &p.levels[0].alerts(p.levels[0].scenario(), &p.tags, 2), &p.tags).len();
        let n = count(&p);
        let ids: Vec<Id> = p.levels[0].students.iter().map(|s| s.id).collect();
        p.levels[0].place(&ids, None);
        assert_eq!(count(&p), n);
    }
}
