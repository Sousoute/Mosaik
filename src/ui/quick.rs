//! Saisie rapide : un élève à la fois, photo en grand, tout au clavier.
use super::theme::*;
use super::{Doc, digit};
use crate::model::*;
use crate::text::norm;
use eframe::egui::{self, Align2, Color32, CornerRadius, Key, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Chosen,
    Missing,
    All,
}

pub struct Quick {
    scope: Scope,
    /// Liste fixée au départ : compléter un élève ne le fait pas disparaître, on peut y revenir.
    ids: Vec<Id>,
    at: usize,
}

fn missing(s: &Student) -> bool {
    s.gender.is_none() || s.grade.is_none()
}

/// Dans l'ordre des trombinoscopes : par classe actuelle, puis par nom.
fn list(level: &Level, keep: impl Fn(&Student) -> bool) -> Vec<Id> {
    let mut v: Vec<&Student> = level.students.iter().filter(|s| keep(s)).collect();
    v.sort_by_cached_key(|s| norm(&s.origin));
    v.into_iter().map(|s| s.id).collect()
}

impl Quick {
    /// Les élèves choisis s'il y en a plusieurs, sinon ceux à compléter, sinon tous.
    pub fn new(level: &Level, chosen: &BTreeSet<Id>) -> Self {
        if chosen.len() > 1 {
            return Self { scope: Scope::Chosen, ids: list(level, |s| chosen.contains(&s.id)), at: 0 };
        }
        Self::over(level, if level.students.iter().any(missing) { Scope::Missing } else { Scope::All })
    }

    fn over(level: &Level, scope: Scope) -> Self {
        Self { scope, ids: list(level, |s| scope == Scope::All || missing(s)), at: 0 }
    }
}

/// Une touche par tag, prise dans son nom : on la retient sans l'apprendre. F et G servent au sexe.
fn letters(tags: &[Tag]) -> Vec<Option<char>> {
    let mut used: BTreeSet<char> = ['f', 'g'].into();
    tags.iter()
        .map(|t| {
            let name = norm(&t.name);
            let heads = name.split(' ').filter(|w| w.len() > 1).filter_map(|w| w.chars().next());
            let c = heads.chain(name.chars()).chain('a'..='z').find(|c| c.is_ascii_lowercase() && !used.contains(c))?;
            used.insert(c);
            Some(c)
        })
        .collect()
}

/// Bouton qui montre sa touche. `on` : fond et encre quand il est actif.
fn key_button(ui: &mut Ui, key: &str, label: &str, on: Option<(Color32, Color32)>, edge: Color32) -> bool {
    let g = ui.painter().layout_no_wrap(label.to_owned(), bold(15.0), INK);
    let cap = if key.is_empty() { 0.0 } else { 30.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + cap + 24.0, 38.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on.is_some(), label));
    let p = ui.painter();
    let (fill, ink) = on.unwrap_or((if resp.hovered() { tint(36) } else { tint(14) }, INK));
    p.rect(r, 13.0, fill, Stroke::new(if on.is_some() { 2.5 } else { 1.5 }, edge), StrokeKind::Inside);
    if !key.is_empty() {
        let k = Rect::from_center_size(pos2(r.left() + 23.0, r.center().y), vec2(24.0, 24.0));
        p.rect(k, 7.0, Color32::WHITE, Stroke::new(1.0, tint(90)), StrokeKind::Inside);
        p.text(k.center(), Align2::CENTER_CENTER, key, bold(14.0), INK);
    }
    p.text(pos2(r.left() + cap + 12.0, r.center().y), Align2::LEFT_CENTER, label, bold(15.0), ink);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl Doc {
    pub(super) fn start_quick(&mut self) {
        if let Some(l) = self.lv() {
            self.dialog = Some(super::dialogs::Dialog::Quick(Quick::new(l, &self.sel)));
        }
    }

    fn change(&mut self, id: Id, f: impl FnOnce(&mut Student)) {
        self.edit_level(|l| l.students.iter_mut().find(|s| s.id == id).map(f));
    }

    fn flip_gender(&mut self, id: Id, g: Gender) {
        self.change(id, |s| s.gender = if s.gender == Some(g) { None } else { Some(g) });
    }

    fn flip_tag(&mut self, id: Id, tag: Id) {
        self.change(id, |s| {
            if !s.tags.remove(&tag) {
                s.tags.insert(tag);
            }
        });
    }

    /// Touches traitées une à une, dans l'ordre : une frappe rapide ne se trompe pas d'élève.
    fn quick_keys(&mut self, ctx: &egui::Context, q: &mut Quick, tags: &[Tag], keys: &[Option<char>]) {
        let focused = ctx.memory(|m| m.focused().is_some());
        for e in ctx.input(|i| i.events.clone()) {
            let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = &e else { continue };
            if modifiers.command || modifiers.alt || modifiers.ctrl {
                continue;
            }
            match key {
                Key::Enter | Key::Space if focused => continue,
                Key::Enter | Key::Space if *repeat => continue,
                Key::Enter | Key::Space | Key::ArrowRight | Key::PageDown => {
                    q.at = (q.at + 1).min(q.ids.len());
                    continue;
                }
                Key::ArrowLeft | Key::PageUp | Key::Backspace => {
                    q.at = q.at.saturating_sub(1);
                    continue;
                }
                _ => {}
            }
            let Some(id) = q.ids.get(q.at).copied().filter(|_| !repeat) else { continue };
            if let Some(d) = digit(&e) {
                self.change(id, |s| s.grade = (d > 0).then_some(d));
                continue;
            }
            let name = key.name().to_lowercase();
            let mut chars = name.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { continue };
            match c {
                // Retaper la même lettre ne doit rien effacer ; un clic, lui, retire.
                'f' => self.change(id, |s| s.gender = Some(Gender::F)),
                'g' => self.change(id, |s| s.gender = Some(Gender::G)),
                _ => {
                    if let Some(i) = keys.iter().position(|k| *k == Some(c)) {
                        self.flip_tag(id, tags[i].id);
                    }
                }
            }
        }
    }

    pub(super) fn quick(&mut self, ui: &mut Ui, q: &mut Quick) -> bool {
        let tags = self.h.get().tags.clone();
        let keys = letters(&tags);
        self.quick_keys(&ui.ctx().clone(), q, &tags, &keys);
        let Some(l) = self.lv().cloned() else { return false };
        let left = l.students.iter().filter(|s| missing(s)).count();
        let mut keep = true;

        ui.horizontal(|ui| {
            ui.label(title("Saisie rapide"));
            ui.add_space(8.0);
            let mut scopes = vec![(Scope::Missing, format!("À compléter ({left})")), (Scope::All, format!("Tous ({})", l.students.len()))];
            if q.scope == Scope::Chosen {
                scopes.insert(0, (Scope::Chosen, format!("Élèves choisis ({})", q.ids.len())));
            }
            for (s, name) in scopes {
                if ui.selectable_label(q.scope == s, name).clicked() && q.scope != s {
                    *q = Quick::over(&l, s);
                }
            }
        });
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        let part = ui.ctx().animate_value_with_time(egui::Id::unique("avancement"), q.at as f32 / q.ids.len().max(1) as f32, if self.calm { 0.0 } else { 0.2 });
        ui.painter().rect_filled(bar, 3.0, tint(26));
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * part, bar.height())), 3.0, GOOD);
        ui.add_space(8.0);

        if let Some(s) = q.ids.get(q.at).and_then(|id| l.student(*id)) {
            // Hauteur réservée : les boutons du bas ne bougent pas d'un élève à l'autre.
            let room = (ui.ctx().content_rect().height() - 250.0).clamp(200.0, 380.0);
            egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).auto_shrink([false, false]).show(ui, |ui| {
                self.quick_card(ui, s, &tags, &keys);
            });
        } else {
            ui.label(title(if q.ids.is_empty() { "Rien à compléter" } else { "Liste terminée" }));
            ui.label(match left {
                0 => "Sexe et maîtrise sont renseignés pour tous les élèves.".to_owned(),
                1 => "Il manque encore le sexe ou la maîtrise d'un élève.".into(),
                n => format!("Il manque encore le sexe ou la maîtrise de {n} élèves."),
            });
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(q.at > 0, egui::Button::new("Précédent")).on_hover_text("Flèche gauche").clicked() {
                q.at -= 1;
            }
            if q.at < q.ids.len() {
                if ui.add(primary("Suivant")).on_hover_text("Entrée, Espace ou flèche droite").clicked() {
                    q.at += 1;
                }
                ui.label(muted(format!("{} sur {}", q.at + 1, q.ids.len())));
            } else if left > 0 && ui.add(primary("Reprendre les élèves à compléter")).clicked() {
                *q = Quick::over(&l, Scope::Missing);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Fermer").on_hover_text("Échap. Tout est déjà enregistré.").clicked() {
                    keep = false;
                }
                if q.at < q.ids.len() {
                    ui.label(muted("Entrée : élève suivant"));
                }
            });
        });
        keep
    }

    fn quick_card(&mut self, ui: &mut Ui, s: &Student, tags: &[Tag], keys: &[Option<char>]) {
        ui.horizontal_top(|ui| {
            let h = ui.available_height().clamp(180.0, 264.0);
            let (r, _) = ui.allocate_exact_size(vec2(h * 0.75, h), Sense::hover());
            self.portrait(&ui.painter().clone(), r, s, CornerRadius::same(18));
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(7.0, 6.0);
                ui.add(egui::Label::new(egui::RichText::new(s.name()).font(bold(25.0))).truncate());
                let mut about = vec![];
                if !s.origin.is_empty() {
                    about.push(format!("Vient de {}", s.origin));
                }
                about.extend(s.doubt.map(|d| d.label().to_owned()));
                ui.label(muted(if about.is_empty() { " ".into() } else { about.join(", ") }));
                ui.label(strong("Sexe"));
                ui.horizontal(|ui| {
                    for (k, n, g) in [("F", "Fille", Gender::F), ("G", "Garçon", Gender::G)] {
                        let on = (s.gender == Some(g)).then_some((INK, Color32::WHITE));
                        if key_button(ui, k, n, on, INK) {
                            self.flip_gender(s.id, g);
                        }
                    }
                });
                ui.label(strong("Maîtrise"));
                ui.horizontal_wrapped(|ui| {
                    for (i, n) in GRADES.iter().enumerate() {
                        let g = i as u8 + 1;
                        let on = s.grade == Some(g);
                        if key_button(ui, &g.to_string(), n, on.then_some(RAMP[i]), RAMP[i].0) {
                            self.change(s.id, |s| s.grade = (!on).then_some(g));
                        }
                    }
                });
                ui.label(strong("Tags"));
                if tags.is_empty() {
                    ui.label(muted("Aucun tag. Le bouton « Tags » de la barre permet d'en créer."));
                }
                ui.horizontal_wrapped(|ui| {
                    for (t, k) in tags.iter().zip(keys) {
                        let c = rgb(t.color);
                        let on_ = s.tags.contains(&t.id).then_some((c, on(c)));
                        if key_button(ui, &k.map_or(String::new(), |k| k.to_uppercase().to_string()), &t.name, on_, c) {
                            self.flip_tag(s.id, t.id);
                        }
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(names: &[&str]) -> Vec<Tag> {
        let mut p = Project::default();
        for n in names {
            p.add_tag(n);
        }
        p.tags
    }

    #[test]
    fn une_touche_par_tag_facile_a_retenir() {
        let k = letters(&tags(&["Moteur", "Discret", "PAP", "Besoin de cadre", "À l'aise à l'écrit", "Latin"]));
        assert_eq!(k.iter().flatten().collect::<String>(), "mdpbal");
        // Mêmes initiales, sexe réservé, tag sans lettre, et plus de tags que de lettres.
        let k = letters(&tags(&["Fragile", "Force", "PAP", "PPRE", "3+"]));
        assert_eq!(k.iter().flatten().collect::<String>(), "ropea");
        let names: Vec<String> = (0..30).map(|i| format!("Tag{i}")).collect();
        let k = letters(&tags(&names.iter().map(String::as_str).collect::<Vec<_>>()));
        assert_eq!(k.iter().flatten().collect::<BTreeSet<_>>().len(), 24);
        assert!(!k.contains(&Some('f')) && !k.contains(&Some('g')));
    }

    #[test]
    fn liste_par_classe_actuelle_et_seulement_ce_qui_manque() {
        let mut p = Project::default();
        p.add_level("3e", 1, 28);
        let l = &mut p.levels[0];
        for (id, origin, done) in [(1, "4B", false), (2, "4A", false), (3, "4A", true), (4, "4B", false)] {
            let (gender, grade) = if done { (Some(Gender::F), Some(2)) } else { (None, Some(1)) };
            l.students.push(Student { id, origin: origin.into(), gender, grade, ..Default::default() });
        }
        assert_eq!(Quick::new(l, &[1].into()).ids, [2, 1, 4]);
        assert_eq!(Quick::new(l, &[3, 4].into()).ids, [3, 4]);
        l.students.iter_mut().for_each(|s| s.gender = Some(Gender::G));
        assert_eq!(Quick::new(l, &Default::default()).ids, [2, 3, 1, 4]);
    }
}
