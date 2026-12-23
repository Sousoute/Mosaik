//! Proposition de répartition, seulement à la demande : l'équipe garde la main.
use crate::model::*;
use std::collections::BTreeMap;

/// Hasard reproductible (xorshift), pour obtenir des variantes différentes.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Problem {
    /// Caractéristiques à équilibrer portées par chaque élève.
    traits: Vec<Vec<usize>>,
    weights: Vec<f64>,
    totals: Vec<f64>,
    origin: Vec<Option<usize>>,
    /// Effectif de chaque ancienne classe.
    origins: Vec<usize>,
    capacity: Vec<usize>,
    students: usize,
    links: Vec<Vec<(usize, LinkKind)>>,
}

#[derive(Clone)]
struct Class {
    size: usize,
    traits: Vec<usize>,
    origins: Vec<usize>,
}

impl Problem {
    fn new(l: &Level, tags: &[Tag]) -> Self {
        let index: BTreeMap<Id, usize> = l.students.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let balanced: Vec<&Tag> = tags.iter().filter(|t| t.balance).collect();
        let mut names: Vec<&str> = l.students.iter().map(|s| s.origin.as_str()).filter(|o| !o.is_empty()).collect();
        names.sort();
        names.dedup();
        // 0-1 : sexe ; 2-5 : maîtrise ; 6 : cumul ; 7 : présence incertaine ; puis les tags.
        // Répartir les incertains évite qu'une seule classe se vide à la rentrée.
        let mut weights = vec![1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 1.0];
        weights.extend(balanced.iter().map(|_| 1.0));
        let traits: Vec<Vec<usize>> = l
            .students
            .iter()
            .map(|s| {
                let mut v: Vec<usize> = s.gender.map(|g| (g == Gender::G) as usize).into_iter().collect();
                v.extend(s.grade.map(|g| 1 + g.clamp(1, 4) as usize));
                if needs(s, tags) >= CUMUL {
                    v.push(6);
                }
                if s.doubt.is_some() {
                    v.push(7);
                }
                v.extend(balanced.iter().enumerate().filter(|(_, t)| s.tags.contains(&t.id)).map(|(i, _)| 8 + i));
                v
            })
            .collect();
        let mut totals = vec![0.0; weights.len()];
        traits.iter().flatten().for_each(|t| totals[*t] += 1.0);
        let origin: Vec<Option<usize>> = l.students.iter().map(|s| names.binary_search(&s.origin.as_str()).ok()).collect();
        let mut origins = vec![0; names.len()];
        origin.iter().flatten().for_each(|o| origins[*o] += 1);
        let mut links = vec![vec![]; l.students.len()];
        for k in &l.links {
            if let (Some(&a), Some(&b)) = (index.get(&k.a), index.get(&k.b)) {
                links[a].push((b, k.kind));
                links[b].push((a, k.kind));
            }
        }
        let capacity = l.classes.iter().map(|c| c.capacity).collect();
        Self { traits, weights, totals, origin, origins, capacity, students: l.students.len(), links }
    }

    /// Plus c'est bas, mieux c'est.
    fn class_cost(&self, c: usize, s: &Class) -> f64 {
        let share = s.size as f64 / self.students as f64;
        let mean = self.students as f64 / self.capacity.len() as f64;
        let mut cost = 1.5 * (s.size as f64 - mean).powi(2) + 400.0 * s.size.saturating_sub(self.capacity[c]) as f64;
        for ((n, t), w) in s.traits.iter().zip(&self.totals).zip(&self.weights) {
            cost += w * (*n as f64 - t * share).powi(2);
        }
        for (n, t) in s.origins.iter().zip(&self.origins) {
            if *n == 1 && *t > 1 {
                cost += 25.0;
            }
            cost += 0.15 * (*n as f64 - *t as f64 * share).powi(2);
        }
        cost
    }

    fn link_cost(&self, i: usize, class: usize, at: &[usize]) -> f64 {
        self.links[i].iter().filter(|(j, k)| (at[*j] == class) == (*k == LinkKind::Separate)).count() as f64 * 150.0
    }

    fn shift(&self, c: &mut Class, i: usize, add: bool) {
        let f = |n: &mut usize| if add { *n += 1 } else { *n -= 1 };
        f(&mut c.size);
        self.traits[i].iter().for_each(|t| f(&mut c.traits[*t]));
        if let Some(o) = self.origin[i] {
            f(&mut c.origins[o]);
        }
    }

    /// Recuit simulé : essaie des déplacements et des échanges, de plus en plus prudemment.
    fn solve(&self, fixed: &[Option<usize>], seed: u64) -> Vec<usize> {
        let k = self.capacity.len();
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut classes = vec![Class { size: 0, traits: vec![0; self.weights.len()], origins: vec![0; self.origins.len()] }; k];
        let mut at: Vec<usize> = fixed.iter().map(|f| f.unwrap_or_else(|| rng.below(k))).collect();
        at.iter().enumerate().for_each(|(i, c)| self.shift(&mut classes[*c], i, true));
        let free: Vec<usize> = (0..fixed.len()).filter(|i| fixed[*i].is_none()).collect();
        if free.is_empty() || k < 2 {
            return at;
        }
        let mut costs: Vec<f64> = classes.iter().enumerate().map(|(c, s)| self.class_cost(c, s)).collect();
        const STEPS: usize = 150_000;
        for step in 0..STEPS {
            let heat = 30.0 * (0.05f64 / 30.0).powf(step as f64 / STEPS as f64);
            let i = free[rng.below(free.len())];
            let from = at[i];
            // Deux fois sur trois un échange, qui préserve les effectifs ; sinon un déplacement.
            let j = (rng.below(3) > 0).then(|| free[rng.below(free.len())]).filter(|j| at[*j] != from);
            let to = j.map_or_else(|| rng.below(k), |j| at[j]);
            if to == from {
                continue;
            }
            let (mut a, mut b) = (classes[from].clone(), classes[to].clone());
            let mut before = self.link_cost(i, from, &at);
            self.shift(&mut a, i, false);
            self.shift(&mut b, i, true);
            at[i] = to;
            let mut after = self.link_cost(i, to, &at);
            if let Some(j) = j {
                before += self.link_cost(j, to, &at);
                self.shift(&mut b, j, false);
                self.shift(&mut a, j, true);
                at[j] = from;
                after += self.link_cost(j, from, &at);
            }
            let (ca, cb) = (self.class_cost(from, &a), self.class_cost(to, &b));
            let delta = ca + cb + after - costs[from] - costs[to] - before;
            if delta <= 0.0 || rng.unit() < (-delta / heat).exp() {
                (classes[from], classes[to], costs[from], costs[to]) = (a, b, ca, cb);
            } else {
                at[i] = from;
                if let Some(j) = j {
                    at[j] = to;
                }
            }
        }
        at
    }
}

/// Les classes sont interchangeables tant qu'aucun élève n'y est fixé : on leur donne le nom qui fait
/// bouger le moins de monde, sinon la comparaison avec le scénario de départ ne voudrait rien dire.
fn align(at: &mut [usize], now: &[Option<usize>], fixed: &[Option<usize>], capacity: &[usize]) {
    let k = capacity.len();
    // same[a][n] : élèves de la nouvelle classe `a` qui étaient dans la classe `n`.
    let mut same = vec![vec![0; k]; k];
    at.iter().zip(now).for_each(|(a, n)| n.iter().for_each(|n| same[*a][*n] += 1));
    let free: Vec<usize> = (0..k).filter(|c| !fixed.contains(&Some(*c))).collect();
    let mut name: Vec<usize> = (0..k).collect();
    let mut better = true;
    while std::mem::take(&mut better) {
        for (i, &a) in free.iter().enumerate() {
            for &b in &free[i + 1..] {
                let (x, y) = (name[a], name[b]);
                if capacity[x] == capacity[y] && same[a][y] + same[b][x] > same[a][x] + same[b][y] {
                    name.swap(a, b);
                    better = true;
                }
            }
        }
    }
    at.iter_mut().for_each(|a| *a = name[*a]);
}

/// Trois scénarios complets. `redo` : seuls les élèves verrouillés restent en place ;
/// sinon, tous ceux qui sont déjà placés.
pub fn propose(l: &Level, tags: &[Tag], redo: bool, seed: u64) -> Vec<Scenario> {
    if l.classes.is_empty() || l.students.is_empty() {
        return vec![];
    }
    let now = l.scenario();
    let placed: Vec<Option<usize>> = l.students.iter().map(|s| now.placement.get(&s.id).and_then(|c| l.classes.iter().position(|k| k.id == *c))).collect();
    let fixed: Vec<Option<usize>> = l.students.iter().zip(&placed).map(|(s, c)| c.filter(|_| !redo || now.locked.contains_key(&s.id))).collect();
    let p = Problem::new(l, tags);
    let first = (1..).find(|n| !l.scenarios.iter().any(|s| s.name == format!("Proposition {n}"))).unwrap_or(1);
    (0..3)
        .map(|v| {
            let mut at = p.solve(&fixed, seed + v + 1);
            align(&mut at, &placed, &fixed, &p.capacity);
            Scenario {
                name: format!("Proposition {}", first + v),
                placement: l.students.iter().zip(at).map(|(s, c)| (s.id, l.classes[c].id)).collect(),
                locked: now.locked.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respecte_les_verrous_les_liens_et_equilibre() {
        let mut p = crate::demo::project();
        let l = &mut p.levels[0];
        let ids: Vec<Id> = l.students.iter().map(|s| s.id).collect();
        let kept = ids[7];
        let class = l.classes[2].id;
        l.place(&[kept], Some(class));
        l.lock(&[kept], "");
        let before = l.alerts(l.scenario(), &p.tags, 2).len();
        let v = propose(l, &p.tags, true, 0);
        assert_eq!(v.len(), 3);
        for s in &v {
            assert_eq!(s.placement.len(), l.students.len());
            assert_eq!(s.placement[&kept], class);
            let alerts = l.alerts(s, &p.tags, 2);
            println!("{} : {before} -> {} {alerts:?}", s.name, alerts.len());
            assert!(!alerts.iter().any(|a| matches!(a, Alert::Link(_) | Alert::Over { .. } | Alert::Alone { .. })));
            assert!(alerts.len() <= 1 && alerts.len() < before);
        }
        assert_ne!(v[0].placement, v[1].placement);
    }

    #[test]
    fn les_noms_de_classe_suivent_les_eleves() {
        // Même répartition, noms permutés : personne ne doit bouger.
        let now: Vec<Option<usize>> = [0, 0, 0, 1, 1, 1, 2, 2, 2].map(Some).into();
        let shuffled = vec![2, 2, 2, 0, 0, 0, 1, 1, 1];
        let mut at = shuffled.clone();
        align(&mut at, &now, &[None; 9], &[28, 28, 28]);
        assert_eq!(at.iter().map(|a| Some(*a)).collect::<Vec<_>>(), now);
        // Une classe où un élève est verrouillé, ou d'une autre taille, garde son nom.
        for (fixed, capacity) in [([Some(2); 9], [28, 28, 28]), ([None; 9], [28, 20, 24])] {
            let mut at = shuffled.clone();
            align(&mut at, &now, &fixed, &capacity);
            assert!(at.iter().zip(&shuffled).all(|(a, b)| (*b != 2 && capacity == [28; 3]) || a == b), "{at:?}");
        }
    }

    #[test]
    fn par_defaut_ne_touche_pas_aux_eleves_places() {
        let p = crate::demo::project();
        let l = &p.levels[0];
        for s in propose(l, &p.tags, false, 3) {
            assert!(l.scenario().placement.iter().all(|(i, c)| s.placement[i] == *c));
            assert_eq!(s.placement.len(), l.students.len());
        }
    }

    #[test]
    fn cas_limites() {
        let mut p = Project::default();
        p.add_level("3e", 1, 2);
        assert!(propose(&p.levels[0], &[], true, 0).is_empty());
        p.levels[0].students = (100..105).map(|id| Student { id, ..Default::default() }).collect();
        // Plus d'élèves que de places : tous placés quand même, l'effectif sera signalé.
        assert_eq!(propose(&p.levels[0], &[], true, 0)[0].placement.len(), 5);
    }
}
