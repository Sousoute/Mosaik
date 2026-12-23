//! Guide du premier lancement : on apprend en faisant, sur des élèves fictifs. Chaque étape attend
//! le geste, montre ce qu'il a produit, et ne passe à la suite que sur demande.
use super::Doc;
use super::theme::*;
use crate::model::*;
use eframe::egui::{self, Color32, Order, RichText, pos2, vec2};
use std::collections::BTreeMap;

/// Titre, geste demandé, ce qu'il fallait remarquer.
const STEPS: [[&str; 3]; 5] = [
    ["Choisissez un élève", "Cliquez sur une carte.", "Sa fiche s'ouvre à droite : ses tags, sa maîtrise, et les classes où l'envoyer."],
    ["Déplacez-le", "Glissez une carte au-dessus d'une autre classe et lisez la bulle avant de lâcher.", "La bulle annonce l'effet : en vert un écart qui se réduit, en rouge un écart qui apparaît ou s'aggrave."],
    ["Annulez", "Appuyez sur Ctrl+Z, ou sur «\u{a0}Annuler\u{a0}» en haut.", "Tout s'annule : vous pouvez essayer sans risque."],
    ["Lisez le tableau", "En bas à droite, passez la souris sur une ligne de «\u{a0}Par classe\u{a0}».", "Les élèves concernés ressortent. Une case rouge signale une classe qui en a trop, ou trop peu."],
    ["Demandez une proposition", "Cliquez sur «\u{a0}Proposer\u{a0}», en haut à droite, puis validez.", "Trois scénarios s'ajoutent, le vôtre reste intact. «\u{a0}Comparer\u{a0}» montre qui change de classe."],
];

#[derive(Default)]
pub struct Tour {
    step: usize,
    done: bool,
    /// État au début de l'étape, pour reconnaître le geste.
    place: BTreeMap<Id, Id>,
    scenarios: usize,
}

impl Tour {
    pub fn new(p: &Project) -> Self {
        let mut t = Self::default();
        t.enter(0, p);
        t
    }

    fn enter(&mut self, step: usize, p: &Project) {
        (self.step, self.done) = (step, false);
        if let Some(l) = p.levels.first() {
            (self.place, self.scenarios) = (l.scenario().placement.clone(), l.scenarios.len());
        }
    }

    /// Le geste attendu a-t-il eu lieu ?
    fn check(&self, p: &Project, selected: bool, undone: bool, hovered: bool) -> bool {
        let Some(l) = p.levels.first() else { return false };
        match self.step {
            0 => selected,
            1 => l.scenario().placement != self.place,
            2 => undone,
            3 => hovered,
            4 => l.scenarios.len() > self.scenarios,
            _ => false,
        }
    }
}

impl Doc {
    pub(super) fn tour(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.stage.is_some() {
            return;
        }
        let Some(t) = &mut self.tour else { return };
        t.done |= t.check(self.h.get(), !self.sel.is_empty(), self.h.can_redo(), self.hover_tag.is_some());
        let (step, done) = (t.step, t.done);
        let last = step >= STEPS.len();
        let (mut go, mut quit, mut home) = (false, false, false);
        let screen = ctx.content_rect();
        let area = egui::Area::new(egui::Id::unique("guide")).order(Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).default_pos(pos2(screen.left() + 26.0, screen.bottom() - 26.0)).constrain(true);
        area.show(ctx, |ui| {
            // Fond sombre : le guide ne se confond pas avec les panneaux de l'application.
            let f = egui::Frame::new().fill(INK).corner_radius(22).inner_margin(20).shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: tint(120) });
            f.show(ui, |ui| {
                ui.set_width(340.0);
                ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    for i in 0..=STEPS.len() {
                        let (r, _) = ui.allocate_exact_size(vec2(if i == step { 22.0 } else { 8.0 }, 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 4.0, if i <= step { Color32::WHITE } else { Color32::from_white_alpha(70) });
                    }
                });
                let (head, text) = match STEPS.get(step) {
                    Some([h, ask, seen]) => (*h, if done { *seen } else { *ask }),
                    None => ("À vous", "Avec vos élèves : créez un fichier, importez les trombinoscopes Pronote, puis ouvrez «\u{a0}Saisie rapide\u{a0}» pour le sexe, la maîtrise et les tags."),
                };
                ui.label(RichText::new(head).font(bold(20.0)));
                ui.add(egui::Label::new(RichText::new(text).font(regular(15.5))).wrap());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let b = |s: &str| egui::Button::new(RichText::new(s).font(bold(14.5)).color(INK)).fill(Color32::WHITE);
                    if last {
                        home = ui.add(b("Revenir à l'accueil")).clicked();
                        quit = ui.link(RichText::new("Continuer à essayer").color(Color32::WHITE).underline()).clicked();
                    } else {
                        // Tant que le geste n'est pas fait, passer reste possible mais discret.
                        go = if done { ui.add(b("Continuer")).clicked() } else { ui.link(RichText::new("Passer").color(Color32::WHITE).underline()).clicked() };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            quit = ui.link(RichText::new("Quitter le guide").color(Color32::WHITE).underline()).clicked();
                        });
                    }
                });
            });
        });
        if go && let Some(t) = &mut self.tour {
            t.enter(step + 1, self.h.get());
        }
        if quit || home {
            self.tour = None;
        }
        self.leaving |= home;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_etape_attend_son_geste() {
        let mut p = crate::demo::project();
        let mut t = Tour::new(&p);
        assert!(!t.check(&p, false, false, false) && t.check(&p, true, false, false));
        t.enter(1, &p);
        assert!(!t.check(&p, true, false, true));
        let l = &mut p.levels[0];
        let (id, from) = l.scenario().placement.iter().map(|(a, b)| (*a, *b)).next().unwrap();
        let to = l.classes.iter().find(|c| c.id != from).unwrap().id;
        l.place(&[id], Some(to));
        assert!(t.check(&p, false, false, false));
        t.enter(4, &p);
        assert!(!t.check(&p, true, true, true));
        let s = p.levels[0].scenario().clone();
        p.levels[0].scenarios.push(s);
        assert!(t.check(&p, false, false, false));
        t.enter(STEPS.len(), &p);
        assert!(!t.check(&p, true, true, true));
    }
}
