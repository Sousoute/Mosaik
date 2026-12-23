//! Données et règles de la répartition. Aucune dépendance à l'interface.
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gender {
    F,
    G,
}

/// L'élève sera peut-être ailleurs à la rentrée (orientation, déménagement), ou peut-être ici.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doubt {
    MayLeave,
    MayCome,
}

impl Doubt {
    pub fn label(self) -> &'static str {
        match self {
            Doubt::MayLeave => "Départ possible",
            Doubt::MayCome => "Arrivée possible",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Student {
    pub id: Id,
    pub last: String,
    pub first: String,
    pub gender: Option<Gender>,
    pub birth: String,
    /// Classe actuelle.
    pub origin: String,
    pub tags: BTreeSet<Id>,
    pub note: String,
    /// Palier de maîtrise, de 1 (insuffisante) à 4 (très bonne).
    pub grade: Option<u8>,
    pub photo: Option<Arc<ByteBuf>>,
    /// Absent si la présence est certaine.
    pub doubt: Option<Doubt>,
}

impl Student {
    pub fn name(&self) -> String {
        format!("{} {}", self.last, self.first).trim().to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: Id,
    pub name: String,
    pub color: [u8; 3],
    /// À répartir également entre les classes. Faux pour une option regroupée (latin, bilangue…).
    pub balance: bool,
    /// Compte dans le cumul des besoins d'un élève.
    #[serde(default)]
    pub need: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassDef {
    pub id: Id,
    pub name: String,
    pub capacity: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkKind {
    Separate,
    Together,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub a: Id,
    pub b: Id,
    pub kind: LinkKind,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub name: String,
    /// élève -> classe ; un élève absent est « à placer ».
    pub placement: BTreeMap<Id, Id>,
    /// Élèves qui ne bougent plus, avec le motif (parfois vide) de la décision.
    #[serde(default)]
    pub locked: BTreeMap<Id, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Level {
    pub name: String,
    pub students: Vec<Student>,
    pub classes: Vec<ClassDef>,
    pub links: Vec<Link>,
    pub scenarios: Vec<Scenario>,
    pub active: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub next_id: Id,
    pub tags: Vec<Tag>,
    pub levels: Vec<Level>,
    /// Écart (en élèves) à partir duquel une classe est signalée.
    pub threshold: u32,
}

impl Default for Project {
    fn default() -> Self {
        Self { next_id: 1, tags: vec![], levels: vec![], threshold: 2 }
    }
}

pub const GRADES: [&str; 4] = ["Insuffisante", "Fragile", "Satisfaisante", "Très bonne"];
/// Nombre de besoins à partir duquel un élève les « cumule ».
pub const CUMUL: usize = 2;

pub fn needs(s: &Student, tags: &[Tag]) -> usize {
    tags.iter().filter(|t| t.need && s.tags.contains(&t.id)).count() + (s.grade == Some(1)) as usize
}

pub const PALETTE: [[u8; 3]; 12] = [
    [46, 125, 91],
    [201, 79, 40],
    [47, 103, 177],
    [240, 180, 41],
    [142, 68, 145],
    [23, 142, 155],
    [214, 72, 120],
    [122, 140, 45],
    [121, 85, 61],
    [92, 107, 192],
    [84, 98, 111],
    [160, 200, 235],
];

impl Project {
    pub fn new_id(&mut self) -> Id {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn add_tag(&mut self, name: &str) -> Id {
        let key = crate::text::norm(name);
        if let Some(t) = self.tags.iter().find(|t| crate::text::norm(&t.name) == key) {
            return t.id;
        }
        let id = self.new_id();
        let color = PALETTE[self.tags.len() % PALETTE.len()];
        self.tags.push(Tag { id, name: name.trim().to_owned(), color, balance: true, need: false });
        id
    }

    pub fn remove_tag(&mut self, tag: Id) {
        self.tags.retain(|t| t.id != tag);
        for s in self.levels.iter_mut().flat_map(|l| &mut l.students) {
            s.tags.remove(&tag);
        }
    }

    pub fn add_level(&mut self, name: &str, classes: usize, capacity: usize) {
        let name = name.trim().to_owned();
        let classes = (0..classes)
            .map(|i| ClassDef {
                id: self.new_id(),
                name: format!("{name}{}", class_letter(i)),
                capacity,
            })
            .collect();
        self.levels.push(Level {
            name,
            classes,
            scenarios: vec![Scenario { name: "Scénario 1".into(), ..Default::default() }],
            ..Default::default()
        });
    }
}

pub fn class_letter(i: usize) -> String {
    if i < 26 { ((b'A' + i as u8) as char).to_string() } else { (i + 1).to_string() }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub total: usize,
    pub f: usize,
    pub g: usize,
    /// Effectif de chaque palier de maîtrise.
    pub grades: [usize; 4],
    /// Élèves cumulant plusieurs besoins.
    pub cumul: usize,
    /// Élèves dont la présence est incertaine.
    pub doubt: usize,
    pub tags: BTreeMap<Id, usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Alert {
    /// Écart signé, en élèves, par rapport à une répartition égale.
    Tag { class: Id, tag: Id, gap: i32 },
    Girls { class: Id, gap: i32 },
    Grade { class: Id, grade: u8, gap: i32 },
    Cumul { class: Id, gap: i32 },
    Over { class: Id, by: usize },
    /// Séparé de tous ses camarades de l'ancienne classe.
    Alone { student: Id, class: Id },
    /// Lien non respecté.
    Link(Link),
}

impl Alert {
    pub fn class(&self) -> Option<Id> {
        match self {
            Alert::Tag { class, .. }
            | Alert::Girls { class, .. }
            | Alert::Grade { class, .. }
            | Alert::Cumul { class, .. }
            | Alert::Alone { class, .. }
            | Alert::Over { class, .. } => Some(*class),
            Alert::Link(_) => None,
        }
    }
}

impl Level {
    pub fn scenario(&self) -> &Scenario {
        &self.scenarios[self.active]
    }

    /// Répare les invariants dont l'affichage dépend (au moins un scénario, indice valide).
    pub fn sanitize(&mut self) {
        if self.scenarios.is_empty() {
            self.scenarios.push(Scenario { name: "Scénario 1".into(), ..Default::default() });
        }
        self.active = self.active.min(self.scenarios.len() - 1);
    }

    pub fn sort(&mut self) {
        use crate::text::norm;
        self.students.sort_by_cached_key(|s| (norm(&s.last), norm(&s.first), s.id));
    }

    pub fn student(&self, id: Id) -> Option<&Student> {
        self.students.iter().find(|s| s.id == id)
    }

    /// Renvoie le nombre d'élèves restés en place parce qu'ils sont verrouillés.
    pub fn place(&mut self, ids: &[Id], class: Option<Id>) -> usize {
        let active = self.active;
        let s = &mut self.scenarios[active];
        let mut kept = 0;
        for id in ids {
            if s.locked.contains_key(id) {
                kept += (s.placement.get(id) != class.as_ref()) as usize;
                continue;
            }
            match class {
                Some(c) => s.placement.insert(*id, c),
                None => s.placement.remove(id),
            };
        }
        kept
    }

    /// Verrouille les élèves placés parmi `ids`.
    pub fn lock(&mut self, ids: &[Id], reason: &str) {
        let active = self.active;
        let s = &mut self.scenarios[active];
        for id in ids.iter().filter(|i| s.placement.contains_key(i)) {
            s.locked.insert(*id, reason.trim().to_owned());
        }
    }

    pub fn unlock(&mut self, ids: &[Id]) {
        let active = self.active;
        self.scenarios[active].locked.retain(|i, _| !ids.contains(i));
    }

    pub fn remove_class(&mut self, class: Id) {
        self.classes.retain(|c| c.id != class);
        for s in &mut self.scenarios {
            s.placement.retain(|_, c| *c != class);
            let Scenario { placement, locked, .. } = s;
            locked.retain(|i, _| placement.contains_key(i));
        }
    }

    pub fn remove_students(&mut self, ids: &[Id]) {
        self.students.retain(|s| !ids.contains(&s.id));
        self.links.retain(|l| !ids.contains(&l.a) && !ids.contains(&l.b));
        for s in &mut self.scenarios {
            s.placement.retain(|id, _| !ids.contains(id));
            s.locked.retain(|id, _| !ids.contains(id));
        }
    }

    /// Même niveau sans les élèves dont la présence est incertaine.
    pub fn certain(&self) -> Level {
        let mut l = self.clone();
        let ids: Vec<Id> = l.students.iter().filter(|s| s.doubt.is_some()).map(|s| s.id).collect();
        l.remove_students(&ids);
        l
    }

    /// Élèves qui n'ont pas la même classe dans les deux scénarios : élève, avant, après.
    pub fn moves(&self, a: &Scenario, b: &Scenario) -> Vec<(Id, Option<Id>, Option<Id>)> {
        let at = |s: &Scenario, id| s.placement.get(&id).copied();
        self.students.iter().map(|s| (s.id, at(a, s.id), at(b, s.id))).filter(|m| m.1 != m.2).collect()
    }

    /// Relie deux à deux tous les élèves donnés. Un nouveau lien remplace l'ancien.
    pub fn link(&mut self, ids: &[Id], kind: LinkKind, reason: &str) {
        for (i, &a) in ids.iter().enumerate() {
            for &b in &ids[i + 1..] {
                self.unlink(a, b);
                self.links.push(Link { a, b, kind, reason: reason.trim().to_owned() });
            }
        }
    }

    pub fn unlink(&mut self, a: Id, b: Id) {
        self.links.retain(|l| !((l.a == a && l.b == b) || (l.a == b && l.b == a)));
    }

    pub fn stats(&self, scenario: &Scenario, tags: &[Tag]) -> BTreeMap<Id, Stats> {
        let mut out: BTreeMap<Id, Stats> =
            self.classes.iter().map(|c| (c.id, Stats::default())).collect();
        for s in &self.students {
            let Some(st) = scenario.placement.get(&s.id).and_then(|c| out.get_mut(c)) else {
                continue;
            };
            st.total += 1;
            match s.gender {
                Some(Gender::F) => st.f += 1,
                Some(Gender::G) => st.g += 1,
                None => {}
            }
            if let Some(g) = s.grade {
                st.grades[(g.clamp(1, 4) - 1) as usize] += 1;
            }
            st.cumul += (needs(s, tags) >= CUMUL) as usize;
            st.doubt += s.doubt.is_some() as usize;
            for t in &s.tags {
                *st.tags.entry(*t).or_default() += 1;
            }
        }
        out
    }

    /// Compare chaque classe à ce qu'elle aurait si les élèves déjà placés étaient répartis
    /// au prorata de son effectif : une classe encore à moitié vide n'est donc pas
    /// signalée à tort.
    pub fn alerts(&self, scenario: &Scenario, tags: &[Tag], threshold: u32) -> Vec<Alert> {
        let stats = self.stats(scenario, tags);
        let total: usize = stats.values().map(|s| s.total).sum();
        let mut out = vec![];
        let gap = |count: usize, sum: usize, size: usize| -> Option<i32> {
            let expected = sum as f64 * size as f64 / total.max(1) as f64;
            let d = count as f64 - expected;
            (d.abs() + 1e-9 >= threshold.max(1) as f64).then_some(d.round() as i32)
        };
        let girls: usize = stats.values().map(|s| s.f).sum();
        for c in &self.classes {
            let st = &stats[&c.id];
            if st.total > c.capacity {
                out.push(Alert::Over { class: c.id, by: st.total - c.capacity });
            }
            if let Some(gap) = gap(st.f, girls, st.total) {
                out.push(Alert::Girls { class: c.id, gap });
            }
            for i in 0..4 {
                let sum = stats.values().map(|s| s.grades[i]).sum();
                if let Some(gap) = gap(st.grades[i], sum, st.total) {
                    out.push(Alert::Grade { class: c.id, grade: i as u8 + 1, gap });
                }
            }
            if let Some(gap) = gap(st.cumul, stats.values().map(|s| s.cumul).sum(), st.total) {
                out.push(Alert::Cumul { class: c.id, gap });
            }
            for t in tags.iter().filter(|t| t.balance) {
                let count = |s: &Stats| s.tags.get(&t.id).copied().unwrap_or(0);
                let sum = stats.values().map(count).sum();
                if let Some(gap) = gap(count(st), sum, st.total) {
                    out.push(Alert::Tag { class: c.id, tag: t.id, gap });
                }
            }
        }
        // Par ancienne classe : qui est placé où, et combien restent à placer.
        let mut origins: BTreeMap<&str, (Vec<(Id, Id)>, usize)> = BTreeMap::new();
        for s in self.students.iter().filter(|s| !s.origin.is_empty()) {
            let o = origins.entry(&s.origin).or_default();
            match scenario.placement.get(&s.id) {
                Some(c) => o.0.push((s.id, *c)),
                None => o.1 += 1,
            }
        }
        for (placed, waiting) in origins.values() {
            // Tant qu'un camarade reste à placer, il peut encore le rejoindre.
            if *waiting > 0 || placed.len() < 2 {
                continue;
            }
            for &(student, class) in placed {
                if placed.iter().filter(|p| p.1 == class).count() == 1 {
                    out.push(Alert::Alone { student, class });
                }
            }
        }
        for l in &self.links {
            let (a, b) = (scenario.placement.get(&l.a), scenario.placement.get(&l.b));
            if let (Some(a), Some(b)) = (a, b)
                && (a == b) == (l.kind == LinkKind::Separate)
            {
                out.push(Alert::Link(l.clone()));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 classes de 10 élèves ; `tagged[i]` élèves de la classe i portent le tag.
    fn level(tagged: [usize; 3]) -> (Project, Id) {
        let mut p = Project::default();
        p.add_level("3e", 3, 28);
        let tag = p.add_tag("Moteur");
        for (c, n) in tagged.into_iter().enumerate() {
            for i in 0..10 {
                let id = p.new_id();
                let tags = if i < n { [tag].into() } else { Default::default() };
                let class = p.levels[0].classes[c].id;
                p.levels[0].students.push(Student { id, tags, ..Default::default() });
                p.levels[0].place(&[id], Some(class));
            }
        }
        (p, tag)
    }
    fn alerts(p: &Project) -> Vec<Alert> {
        p.levels[0].alerts(p.levels[0].scenario(), &p.tags, p.threshold)
    }

    #[test]
    fn ecart_de_tag_signale_seulement_la_classe_concernee() {
        let (mut p, tag) = level([5, 2, 5]);
        let class = p.levels[0].classes[1].id;
        assert_eq!(alerts(&p), vec![Alert::Tag { class, tag, gap: -2 }]);
        p.tags[0].balance = false;
        assert!(alerts(&p).is_empty());
        assert!(alerts(&level([4, 3, 4]).0).is_empty());
    }

    #[test]
    fn classes_vides_sans_fausse_alerte() {
        let (mut p, _) = level([5, 5, 5]);
        let ids: Vec<Id> = p.levels[0].students[10..].iter().map(|s| s.id).collect();
        p.levels[0].place(&ids, None);
        assert!(alerts(&p).is_empty());
    }

    #[test]
    fn liens_signales_quand_violes() {
        let (mut p, _) = level([0, 0, 0]);
        let l = &mut p.levels[0];
        let (a, b, c) = (l.students[0].id, l.students[1].id, l.students[10].id);
        l.link(&[a, b], LinkKind::Separate, "");
        l.link(&[a, c], LinkKind::Together, "");
        assert_eq!(alerts(&p).len(), 2);
        let other = p.levels[0].classes[1].id;
        p.levels[0].place(&[a], Some(other));
        assert!(alerts(&p).is_empty());
        // Un élève non placé ne viole rien, et un nouveau lien remplace l'ancien.
        let l = &mut p.levels[0];
        l.link(&[c, a], LinkKind::Separate, "");
        assert_eq!(l.links.len(), 2);
        l.place(&[a], None);
        assert!(alerts(&p).is_empty());
    }

    #[test]
    fn suppression_de_classe_rend_les_eleves() {
        let (mut p, _) = level([0, 0, 0]);
        let c = p.levels[0].classes[0].id;
        p.levels[0].remove_class(c);
        assert_eq!(p.levels[0].students.len(), 30);
        assert_eq!(p.levels[0].scenario().placement.len(), 20);
    }

    #[test]
    fn maitrise_et_cumul() {
        let (mut p, tag) = level([5, 5, 5]);
        p.tags[0].need = true;
        let c = p.levels[0].classes[0].id;
        // 4 élèves « Moteur » de la première classe ont aussi une maîtrise insuffisante.
        p.levels[0].students[..4].iter_mut().for_each(|s| s.grade = Some(1));
        assert!(p.levels[0].students[0].tags.contains(&tag));
        assert_eq!(alerts(&p)[..2], [Alert::Grade { class: c, grade: 1, gap: 3 }, Alert::Cumul { class: c, gap: 3 }]);
        p.tags[0].need = false;
        assert!(!alerts(&p).iter().any(|a| matches!(a, Alert::Cumul { .. })));
    }

    #[test]
    fn eleve_isole_seulement_quand_c_est_certain() {
        let (mut p, _) = level([0, 0, 0]);
        let l = &mut p.levels[0];
        for i in [0, 1, 10] {
            l.students[i].origin = "4A".into();
        }
        l.students[20].origin = "Autre collège".into();
        let (alone, friend) = (l.students[10].id, l.students[0].id);
        let class = l.classes[1].id;
        assert_eq!(alerts(&p), vec![Alert::Alone { student: alone, class }]);
        p.levels[0].place(&[friend], None);
        assert!(alerts(&p).is_empty());
    }

    #[test]
    fn verrou_resiste_aux_deplacements() {
        let (mut p, _) = level([0, 0, 0]);
        let l = &mut p.levels[0];
        let (a, b) = (l.students[0].id, l.students[1].id);
        let (here, there) = (l.classes[0].id, l.classes[1].id);
        l.lock(&[a], " demande de la famille ");
        assert_eq!(l.place(&[a, b], Some(there)), 1);
        assert_eq!((l.scenario().placement[&a], l.scenario().placement[&b]), (here, there));
        assert_eq!(l.scenario().locked[&a], "demande de la famille");
        l.remove_class(here);
        assert!(l.scenario().locked.is_empty());
        l.lock(&[a], "");
        assert!(l.scenario().locked.is_empty(), "un élève à placer ne se verrouille pas");
    }

    #[test]
    fn avec_et_sans_les_eleves_incertains() {
        let (mut p, _) = level([5, 2, 5]);
        let l = &mut p.levels[0];
        let (a, b) = (l.students[0].id, l.students[1].id);
        l.link(&[a, b], LinkKind::Separate, "");
        l.students[0].doubt = Some(Doubt::MayLeave);
        let class = l.classes[0].id;
        assert_eq!(l.stats(l.scenario(), &p.tags)[&class].doubt, 1);
        let sure = l.certain();
        assert_eq!((sure.students.len(), sure.scenario().placement.len(), sure.links.len()), (29, 29, 0));
        assert_eq!(sure.stats(sure.scenario(), &p.tags)[&class].total, 9);
        assert_eq!(l.students.len(), 30, "le niveau lui-même ne change pas");
    }

    #[test]
    fn qui_change_d_un_scenario_a_l_autre() {
        let (mut p, _) = level([0, 0, 0]);
        let l = &mut p.levels[0];
        let (a, b, from, to) = (l.students[0].id, l.students[1].id, l.classes[0].id, l.classes[1].id);
        let before = l.scenario().clone();
        l.place(&[a], Some(to));
        l.place(&[b], None);
        assert_eq!(l.moves(&before, l.scenario()), [(a, Some(from), Some(to)), (b, Some(from), None)]);
        assert!(l.moves(&before, &before).is_empty());
    }

    #[test]
    fn capacite_depassee() {
        let (mut p, _) = level([0, 0, 0]);
        p.levels[0].classes[0].capacity = 9;
        assert!(matches!(alerts(&p)[..], [Alert::Over { by: 1, .. }]));
    }
}
