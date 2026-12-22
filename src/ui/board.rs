use super::dialogs::Dialog;
use super::theme::*;
use super::{Doc, Msg};
use crate::model::*;
use crate::text::norm;
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, Id as EId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, text::LayoutJob, vec2};
use std::collections::{BTreeMap, BTreeSet};

/// Élèves en cours de déplacement.
struct Dragged(Vec<Id>);

/// Compteur survolé : les élèves concernés ressortent.
#[derive(Clone, Copy, PartialEq)]
pub enum Focus {
    Tag(Id),
    Grade(u8),
    Cumul,
    Alone,
}

impl Focus {
    fn shows(self, s: &Student, tags: &[Tag], alone: bool) -> bool {
        match self {
            Focus::Tag(t) => s.tags.contains(&t),
            Focus::Grade(g) => s.grade == Some(g),
            Focus::Cumul => needs(s, tags) >= CUMUL,
            Focus::Alone => alone,
        }
    }
}

struct Cell {
    focus: Option<Focus>,
    color: Color32,
    name: String,
    n: usize,
    gap: Option<i32>,
    /// À signaler même sans écart chiffré.
    bad: bool,
}

/// Actions décidées pendant le dessin, appliquées ensuite.
enum Act {
    Move(Vec<Id>, Option<Id>),
    Click(Id, Vec<Id>),
    Open(Dialog),
    Remove(Vec<Id>),
}

pub fn signed(n: i32) -> String {
    if n > 0 { format!("+{n}") } else { format!("−{}", -n) }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n < 2 { one } else { many })
}

/// Une ligne de texte, coupée par « … » si elle dépasse.
fn line(ui: &Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

impl Doc {
    pub fn board(&mut self, ui: &mut Ui) {
        self.top(ui);
        self.selection_bar(ui);
        if self.lv().is_none() {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.3);
                    ui.label(title("Commencez par un niveau"));
                    ui.label(muted("Par exemple « 3e » pour composer les troisièmes de l'an prochain."));
                    if ui.add(primary("Créer un niveau")).clicked() {
                        self.dialog = Some(Dialog::new_level());
                    }
                });
            });
            return;
        }
        let mut acts = vec![];
        let hover = self.hover_tag.take();
        let level = self.lv().unwrap().clone();
        let stats = level.stats(level.scenario(), &self.h.get().tags);
        let alerts = level.alerts(level.scenario(), &self.h.get().tags, self.h.get().threshold);

        let pool = egui::Panel::left("reserve").resizable(true).default_size(246.0).size_range(170.0..=520.0);
        pool.frame(egui::Frame::new().fill(DESK).inner_margin(10)).show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            self.column(ui, r, &level, None, &stats, &alerts, hover, &mut acts);
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(DESK).inner_margin(10)).show(ui, |ui| {
            let view = ui.available_rect_before_wrap();
            let n = level.classes.len();
            let w = ((view.width() - 54.0) / n.max(1) as f32 - 10.0).clamp(208.0, 420.0);
            egui::ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
                // Pendant un glissement, approcher le bord fait défiler vers les classes cachées.
                if egui::DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx())
                    && let Some(p) = ui.ctx().pointer_latest_pos()
                    && view.contains(p)
                {
                    let push = (view.left() + 40.0 - p.x).max(0.0) - (p.x - view.right() + 40.0).max(0.0);
                    if push != 0.0 {
                        ui.scroll_with_delta(vec2(push * 0.4, 0.0));
                        ui.ctx().request_repaint();
                    }
                }
                let h = view.height() - 14.0;
                let (area, _) = ui.allocate_exact_size(vec2(n as f32 * (w + 10.0) + 44.0, h), Sense::hover());
                for (i, c) in level.classes.iter().enumerate() {
                    let r = Rect::from_min_size(area.min + vec2(i as f32 * (w + 10.0), 0.0), vec2(w, h));
                    if r.right() > view.left() && r.left() < view.right() {
                        self.column(ui, r, &level, Some(c), &stats, &alerts, hover, &mut acts);
                    }
                }
                let plus = Rect::from_min_size(area.min + vec2(n as f32 * (w + 10.0), 0.0), vec2(42.0, 42.0));
                if ui.put(plus, egui::Button::new(RichText::new("+").font(bold(20.0)))).on_hover_text("Ajouter une classe").clicked() {
                    acts.push(Act::Open(Dialog::Class {
                        id: None,
                        name: format!("{}{}", level.name, class_letter(n)),
                        capacity: level.classes.last().map_or(28, |c| c.capacity),
                    }));
                }
            });
        });
        self.ghost(ui.ctx(), &level);
        for a in acts {
            match a {
                Act::Move(ids, c) => self.move_to(&ids, c),
                Act::Open(d) => self.dialog = Some(d),
                Act::Remove(ids) => self.dialog = Some(Dialog::RemoveStudents(ids)),
                Act::Click(id, order) => self.click(ui.ctx(), id, &order),
            }
        }
    }

    fn click(&mut self, ctx: &egui::Context, id: Id, order: &[Id]) {
        let m = ctx.input(|i| i.modifiers);
        let at = |x: Id| order.iter().position(|i| *i == x);
        if m.shift
            && let (Some(a), Some(b)) = (self.anchor.and_then(at), at(id))
        {
            self.sel.extend(&order[a.min(b)..=a.max(b)]);
        } else if m.command {
            if !self.sel.remove(&id) {
                self.sel.insert(id);
            }
            self.anchor = Some(id);
        } else {
            let alone = self.sel.len() == 1 && self.sel.contains(&id);
            self.sel.clear();
            if !alone {
                self.sel.insert(id);
            }
            self.anchor = Some(id);
        }
    }

    fn top(&mut self, ui: &mut Ui) {
        let frame = egui::Frame::new().fill(CARD).inner_margin(egui::Margin::symmetric(12, 8));
        egui::Panel::top("haut").frame(frame).show(ui, |ui| {
            ui.horizontal(|ui| {
                for i in 0..self.h.get().levels.len() {
                    let name = RichText::new(&self.h.get().levels[i].name).font(bold(17.0));
                    let r = ui.selectable_label(i == self.level, name);
                    if r.clicked() {
                        self.level = i;
                        self.sel.clear();
                    }
                }
                if ui.button("+ Niveau").clicked() {
                    self.dialog = Some(Dialog::new_level());
                }
                if self.lv().is_some() {
                    ui.menu_button("Niveau", |ui| {
                        let (i, l) = (self.level, self.lv().unwrap());
                        if ui.button("Renommer…").clicked() {
                            self.dialog = Some(Dialog::RenameLevel(i, l.name.clone()));
                        }
                        if ui.button("Supprimer…").clicked() {
                            self.dialog = Some(Dialog::RemoveLevel(i));
                        }
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("Fichier", |ui| {
                        if self.saver.is_some() && ui.button("Enregistrer une copie…").clicked() {
                            self.pick_copy();
                        }
                        if ui.button("Fermer et revenir à l'accueil").clicked() {
                            self.leaving = true;
                        }
                    });
                    if ui.add_enabled(self.h.can_redo(), egui::Button::new("Rétablir")).on_hover_text("Ctrl+Maj+Z").clicked() {
                        self.h.redo();
                    }
                    if ui.add_enabled(self.h.can_undo(), egui::Button::new("Annuler")).on_hover_text("Ctrl+Z").clicked() {
                        self.h.undo();
                    }
                    self.save_state(ui);
                });
            });
            if self.lv().is_some() {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| self.tools(ui));
            }
            if let Some((text, bad)) = self.notice.clone() {
                ui.horizontal(|ui| {
                    ui.colored_label(if bad { ALERT } else { ACCENT }, text);
                    if ui.small_button("OK").clicked() {
                        self.notice = None;
                    }
                });
            }
        });
    }

    fn save_state(&mut self, ui: &mut Ui) {
        let rev = self.h.revision;
        let Some(s) = &mut self.saver else {
            ui.colored_label(ACCENT, "Exemple fictif : rien n'est enregistré");
            return;
        };
        if let Some(e) = s.error.clone() {
            if ui.button("Réessayer").clicked() {
                s.error = None;
                s.send(&self.h);
            }
            ui.colored_label(ALERT, "Non enregistré").on_hover_text(e);
        } else if s.saved == Some(rev) || (rev == 0 && s.saved.is_none()) {
            ui.label(muted("Enregistré")).on_hover_text(s.path.display().to_string());
        } else {
            ui.label(muted("Enregistrement…"));
        }
        if self.busy {
            ui.spinner();
        }
    }

    fn tools(&mut self, ui: &mut Ui) {
        ui.menu_button("Importer", |ui| {
            if ui.button("Trombinoscope Pronote (PDF)…").clicked() {
                self.pick_trombis();
            }
            if ui.button("Liste Pronote (fichier CSV)…").clicked() {
                self.pick_list();
            }
            if ui.button("Coller une liste…").clicked() {
                self.dialog = Some(Dialog::Paste(String::new()));
            }
            if ui.button("Photos (dossier)…").clicked() {
                self.pick_photos();
            }
            ui.separator();
            if ui.button("Ajouter un élève…").clicked() {
                self.dialog = Some(Dialog::Student { draft: Default::default(), new_tag: String::new() });
            }
        });
        if ui.button("Tags").clicked() {
            self.dialog = Some(Dialog::Tags(self.h.get().tags.clone(), String::new()));
        }
        if ui.button("Proposer").on_hover_text("Obtenir trois répartitions à discuter, sans toucher à la vôtre").clicked() {
            self.dialog = Some(Dialog::Propose { redo: false });
        }
        if !self.hide_tags && ui.button("Décisions").on_hover_text("Élèves verrouillés, liens et motifs").clicked() {
            self.dialog = Some(Dialog::Decisions);
        }
        ui.menu_button("Exporter", |ui| {
            if ui.button("Imprimer les classes, avec photos (PDF)…").on_hover_text("Sans tags, maîtrise, liens ni motifs").clicked() {
                self.print();
            }
            ui.separator();
            if ui.button("Classes, sans les tags (CSV)…").clicked() {
                self.export(false);
            }
            if ui.button("Classes, avec les tags (CSV)…").clicked() {
                self.export(true);
            }
        });
        ui.separator();
        let l = self.lv().unwrap();
        let (names, active): (Vec<String>, usize) = (l.scenarios.iter().map(|s| s.name.clone()).collect(), l.active);
        let mut chosen = active;
        egui::ComboBox::from_id_salt("scenario").selected_text(&names[active]).show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut chosen, i, n);
            }
        });
        if chosen != active {
            self.edit_level(|l| l.active = chosen);
        }
        if ui.button("Dupliquer").on_hover_text("Tester une variante sans perdre celle-ci").clicked() {
            self.edit_level(|l| {
                let mut s = l.scenario().clone();
                let mut n = l.scenarios.len() + 1;
                while l.scenarios.iter().any(|x| x.name == format!("Scénario {n}")) {
                    n += 1;
                }
                s.name = format!("Scénario {n}");
                l.scenarios.push(s);
                l.active = l.scenarios.len() - 1;
            });
        }
        if ui.button("Comparer").clicked() {
            self.dialog = Some(Dialog::Scenarios);
        }
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Rechercher un nom").desired_width(130.0));
        if !self.hide_tags {
            let label = if self.filter.is_empty() { "Filtrer".into() } else { format!("Filtre ({})", self.filter.len()) };
            ui.menu_button(label, |ui| {
                for t in &self.h.get().tags {
                    let mut on = self.filter.contains(&t.id);
                    if ui.checkbox(&mut on, &t.name).changed() && !self.filter.remove(&t.id) {
                        self.filter.insert(t.id);
                    }
                }
                if self.h.get().tags.is_empty() {
                    ui.label(muted("Aucun tag pour l'instant."));
                }
            });
        }
        if (!self.search.is_empty() || !self.filter.is_empty()) && ui.button("Tout afficher").clicked() {
            self.search.clear();
            self.filter.clear();
        }
        ui.separator();
        if ui.selectable_label(self.hide_tags, "Masquer les tags").on_hover_text("À activer avant de projeter l'écran").clicked() {
            self.hide_tags = !self.hide_tags;
            self.filter.clear();
        }
        ui.selectable_value(&mut self.rows, false, "Cartes");
        ui.selectable_value(&mut self.rows, true, "Lignes");
        if !self.rows {
            ui.spacing_mut().slider_width = 90.0;
            ui.add(egui::Slider::new(&mut self.tile, 72.0..=170.0).show_value(false)).on_hover_text("Taille des cartes");
        }
    }

    fn selection_bar(&mut self, ui: &mut Ui) {
        if self.sel.is_empty() || self.lv().is_none() {
            return;
        }
        let ids: Vec<Id> = self.sel.iter().copied().collect();
        let frame = egui::Frame::new().fill(ACCENT_SOFT).inner_margin(egui::Margin::symmetric(12, 8));
        egui::Panel::bottom("selection").frame(frame).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let level = self.lv().unwrap().clone();
                let text = match ids[..] {
                    [id] => level.student(id).map_or(String::new(), Student::name),
                    _ => format!("{} élèves sélectionnés", ids.len()),
                };
                ui.label(strong(text));
                if let [id] = ids[..]
                    && ui.button("Ouvrir la fiche").clicked()
                    && let Some(s) = level.student(id)
                {
                    self.dialog = Some(Dialog::Student { draft: Box::new(s.clone()), new_tag: String::new() });
                }
                ui.menu_button("Déplacer vers", |ui| {
                    for c in &level.classes {
                        if ui.button(&c.name).clicked() {
                            self.move_to(&ids, Some(c.id));
                        }
                    }
                    if ui.button("À placer").clicked() {
                        self.move_to(&ids, None);
                    }
                });
                if !self.hide_tags {
                    ui.menu_button("Tags", |ui| {
                        for t in self.h.get().tags.clone() {
                            let mut all = ids.iter().all(|i| level.student(*i).is_some_and(|s| s.tags.contains(&t.id)));
                            if ui.checkbox(&mut all, &t.name).changed() {
                                self.edit_level(|l| {
                                    for s in l.students.iter_mut().filter(|s| ids.contains(&s.id)) {
                                        if all { s.tags.insert(t.id) } else { s.tags.remove(&t.id) };
                                    }
                                });
                            }
                        }
                        if ui.button("Gérer les tags…").clicked() {
                            self.dialog = Some(Dialog::Tags(self.h.get().tags.clone(), String::new()));
                        }
                    });
                }
                ui.menu_button("Sexe", |ui| {
                    for (n, g) in [("Fille", Some(Gender::F)), ("Garçon", Some(Gender::G)), ("Non renseigné", None)] {
                        if ui.button(n).clicked() {
                            self.edit_level(|l| {
                                l.students.iter_mut().filter(|s| ids.contains(&s.id)).for_each(|s| s.gender = g);
                            });
                        }
                    }
                });
                if !self.hide_tags {
                    ui.menu_button("Maîtrise", |ui| {
                        for (g, n) in (1..=4).zip(GRADES) {
                            if ui.button(format!("{g}  {n}")).clicked() {
                                self.grade(Some(g));
                            }
                        }
                        if ui.button("0  Non renseignée").clicked() {
                            self.grade(None);
                        }
                        ui.label(muted("Au clavier : touches 0 à 4"));
                    });
                }
                if ids.len() > 1 {
                    for (n, kind) in [("À séparer", LinkKind::Separate), ("À garder ensemble", LinkKind::Together)] {
                        if ui.button(n).clicked() {
                            self.dialog = Some(Dialog::Link { ids: ids.clone(), kind, reason: String::new() });
                        }
                    }
                }
                let s = level.scenario();
                if ids.iter().any(|i| s.locked.contains_key(i)) {
                    if ui.button("Déverrouiller").clicked() {
                        self.edit_level(|l| l.unlock(&ids));
                    }
                } else if ids.iter().any(|i| s.placement.contains_key(i))
                    && ui.button("Verrouiller").on_hover_text("Décision prise : ces élèves ne bougent plus").clicked()
                {
                    self.dialog = Some(Dialog::Lock { ids: ids.clone(), reason: String::new() });
                }
                if ui.button("Désélectionner").on_hover_text("Échap").clicked() {
                    self.sel.clear();
                }
                if ids.len() == 1 {
                    ui.label(muted("Ctrl+clic ou Maj+clic pour en sélectionner plusieurs"));
                }
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn column(&mut self, ui: &mut Ui, rect: Rect, level: &Level, class: Option<&ClassDef>, stats: &BTreeMap<Id, Stats>, alerts: &[Alert], hover: Option<Focus>, acts: &mut Vec<Act>) {
        let cid = class.map(|c| c.id);
        let place = &level.scenario().placement;
        let ctx = ui.ctx().clone();

        // Dépôt : toute la colonne est une cible.
        let mut stroke = Stroke::new(1.0, LINE);
        let mut warning = None;
        if let Some(d) = egui::DragAndDrop::payload::<Dragged>(&ctx)
            && let Some(p) = ctx.pointer_latest_pos()
            && rect.intersect(ui.clip_rect()).contains(p)
        {
            stroke = Stroke::new(3.0, ACCENT);
            if let Some(c) = cid
                && !self.hide_tags
            {
                warning = level.links.iter().find_map(|l| {
                    let other = match (d.0.contains(&l.a), d.0.contains(&l.b)) {
                        (true, false) => l.b,
                        (false, true) => l.a,
                        _ => return None,
                    };
                    let same = *place.get(&other)? == c;
                    let name = level.student(other)?.name();
                    match l.kind {
                        LinkKind::Separate if same => Some(format!("À séparer de {name}")),
                        LinkKind::Together if !same => Some(format!("À garder avec {name}")),
                        _ => None,
                    }
                });
                if warning.is_some() {
                    stroke.color = ALERT;
                }
            }
            if ctx.input(|i| i.pointer.any_released()) {
                egui::DragAndDrop::clear_payload(&ctx);
                acts.push(Act::Move(d.0.clone(), cid));
            }
        }
        ui.painter().rect(rect, 10.0, COLUMN, stroke, StrokeKind::Inside);

        let inner = rect.shrink(10.0);
        let mut ui = ui.new_child(UiBuilder::new().id_salt(("col", cid)).max_rect(inner));
        ui.shrink_clip_rect(rect);
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.y = 4.0;

        let mine: Vec<&Student> = level.students.iter().filter(|s| place.get(&s.id).copied() == cid).collect();
        ui.horizontal(|ui| {
            ui.label(title(class.map_or("À placer", |c| &c.name)));
            let over = class.is_some_and(|c| mine.len() > c.capacity);
            let n = class.map_or(mine.len().to_string(), |c| format!("{} / {}", mine.len(), c.capacity));
            let text = RichText::new(n).font(bold(15.0)).color(if over { ALERT } else { MUTED });
            ui.label(text).on_hover_ui(|ui| {
                ui.label(strong("Classes d'origine"));
                let mut from: BTreeMap<&str, usize> = BTreeMap::new();
                mine.iter().for_each(|s| *from.entry(&s.origin).or_default() += 1);
                for (o, n) in from {
                    ui.label(format!("{} : {n}", if o.is_empty() { "non renseignée" } else { o }));
                }
            });
            if let Some(c) = class {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Modifier").clicked() {
                        acts.push(Act::Open(Dialog::Class { id: Some(c.id), name: c.name.clone(), capacity: c.capacity }));
                    }
                });
            }
        });
        if let Some(c) = class {
            self.counters(ui, c.id, level, stats, alerts, hover);
            if !self.hide_tags {
                let bad: Vec<&Link> = alerts
                    .iter()
                    .filter_map(|a| match a {
                        Alert::Link(l) if place.get(&l.a) == Some(&c.id) || place.get(&l.b) == Some(&c.id) => Some(l),
                        _ => None,
                    })
                    .collect();
                if let Some(w) = &warning {
                    ui.label(RichText::new(w).font(bold(13.0)).color(ALERT));
                } else if !bad.is_empty() {
                    let t = plural(bad.len(), "lien non respecté", "liens non respectés");
                    ui.label(RichText::new(t).font(bold(13.0)).color(ALERT)).on_hover_ui(|ui| {
                        bad.iter().for_each(|l| drop(ui.label(describe(level, l))));
                    });
                }
            }
        }

        let q = norm(&self.search);
        let shown: Vec<&Student> = mine
            .iter()
            .copied()
            .filter(|s| q.is_empty() || norm(&s.name()).contains(&q) || norm(&format!("{} {}", s.first, s.last)).contains(&q))
            .filter(|s| self.filter.iter().all(|t| s.tags.contains(t)))
            .collect();
        if shown.len() < mine.len() {
            ui.label(muted(format!("{} sur {}", shown.len(), mine.len())));
        }
        ui.add_space(4.0);
        if level.students.is_empty() && class.is_none() {
            ui.label("Importez les trombinoscopes Pronote de ce niveau (PDF), toutes les classes à la fois.");
            if ui.add(primary("Choisir les PDF")).clicked() {
                self.pick_trombis();
            }
            ui.label(muted("Ou une liste, sans photos :"));
            if ui.button("Coller une liste").clicked() {
                acts.push(Act::Open(Dialog::Paste(String::new())));
            }
            if ui.button("Choisir un fichier CSV").clicked() {
                self.pick_list();
            }
        } else if mine.is_empty() {
            ui.label(muted(if class.is_some() { "Glissez des élèves ici." } else { "Tous les élèves sont placés." }));
        }

        let broken: BTreeSet<Id> = alerts.iter().filter_map(|a| if let Alert::Link(l) = a { Some([l.a, l.b]) } else { None }).flatten().collect();
        let alone: BTreeSet<Id> = alerts.iter().filter_map(|a| if let Alert::Alone { student, .. } = a { Some(*student) } else { None }).collect();
        let order: Vec<Id> = shown.iter().map(|s| s.id).collect();
        let gap = 6.0;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let w = ui.available_width() - 4.0;
            let (per, size) = if self.rows {
                (1, vec2(w, 42.0))
            } else {
                let per = ((w + gap) / (self.tile + gap)).floor().max(1.0);
                let cw = (w + gap) / per - gap;
                (per as usize, vec2(cw, cw * 0.95 + if self.hide_tags { 40.0 } else { 76.0 }))
            };
            let lines = shown.len().div_ceil(per);
            let (area, _) = ui.allocate_exact_size(vec2(w, lines as f32 * (size.y + gap)), Sense::hover());
            for (i, s) in shown.iter().enumerate() {
                let at = area.min + vec2((i % per) as f32 * (size.x + gap), (i / per) as f32 * (size.y + gap));
                let r = Rect::from_min_size(at, size);
                if ui.is_rect_visible(r) {
                    self.card(ui, r, s, level, broken.contains(&s.id), alone.contains(&s.id), hover, &order, acts);
                }
            }
        });
    }

    /// Compteurs dans le même ordre pour toutes les colonnes : on compare d'un regard horizontal.
    fn counters(&mut self, ui: &mut Ui, class: Id, level: &Level, stats: &BTreeMap<Id, Stats>, alerts: &[Alert], hover: Option<Focus>) {
        let st = &stats[&class];
        let gap_of = |focus: Option<Focus>| {
            alerts.iter().filter(|a| a.class() == Some(class)).find_map(|a| match (a, focus) {
                (Alert::Girls { gap, .. }, None) => Some(*gap),
                (Alert::Tag { tag, gap, .. }, Some(Focus::Tag(t))) if *tag == t => Some(*gap),
                (Alert::Grade { grade, gap, .. }, Some(Focus::Grade(g))) if *grade == g => Some(*gap),
                (Alert::Cumul { gap, .. }, Some(Focus::Cumul)) => Some(*gap),
                _ => None,
            })
        };
        if !self.hide_tags && level.students.iter().any(|s| s.grade.is_some()) {
            self.grade_bar(ui, class, st, &gap_of, hover);
        }
        let mut cells: Vec<Cell> = vec![];
        if level.students.iter().any(|s| s.gender.is_some()) {
            let g = gap_of(None);
            cells.push(Cell { focus: None, color: INK, name: "Filles".into(), n: st.f, gap: g, bad: false });
            cells.push(Cell { focus: None, color: MUTED, name: "Garçons".into(), n: st.g, gap: None, bad: false });
        }
        if !self.hide_tags {
            let tags = &self.h.get().tags;
            if level.students.iter().any(|s| needs(s, tags) >= CUMUL) {
                let focus = Some(Focus::Cumul);
                cells.push(Cell { focus, color: INK, name: "Besoins cumulés".into(), n: st.cumul, gap: gap_of(focus), bad: false });
            }
            // Présent partout dès qu'une classe est concernée, pour garder l'alignement.
            if alerts.iter().any(|a| matches!(a, Alert::Alone { .. })) {
                let n = alerts.iter().filter(|a| matches!(a, Alert::Alone { class: c, .. } if *c == class)).count();
                cells.push(Cell { focus: Some(Focus::Alone), color: ALERT, name: "Isolés".into(), n, gap: None, bad: n > 0 });
            }
            for t in tags {
                if level.students.iter().any(|s| s.tags.contains(&t.id)) {
                    let focus = Some(Focus::Tag(t.id));
                    let n = st.tags.get(&t.id).copied().unwrap_or(0);
                    cells.push(Cell { focus, color: rgb(t.color), name: t.name.clone(), n, gap: gap_of(focus), bad: false });
                }
            }
        }
        let w = (ui.available_width() - 8.0) / 2.0;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), cells.len().div_ceil(2) as f32 * 21.0), Sense::hover());
        for (i, Cell { focus, color, name, n, gap, bad }) in cells.into_iter().enumerate() {
            let r = Rect::from_min_size(area.min + vec2((i % 2) as f32 * (w + 8.0), (i / 2) as f32 * 21.0), vec2(w, 20.0));
            let resp = ui.interact(r, EId::unique(("cpt", class, i)), Sense::hover());
            let p = ui.painter().clone();
            let bad = bad || gap.is_some();
            if bad {
                p.rect_filled(r, 4.0, ALERT_SOFT);
            } else if focus.is_some() && hover == focus {
                p.rect_filled(r, 4.0, ACCENT_SOFT);
            }
            p.circle_filled(r.left_center() + vec2(8.0, 0.0), 4.5, color);
            let count = match gap {
                Some(g) => format!("{n} ({})", signed(g)),
                None => n.to_string(),
            };
            let cg = line(ui, &count, bold(13.0), if bad { ALERT } else { INK }, w);
            let ng = line(ui, &name, regular(12.5), INK, w - 26.0 - cg.size().x);
            p.galley(pos2(r.left() + 17.0, r.center().y - ng.size().y / 2.0), ng, INK);
            p.galley(pos2(r.right() - 5.0 - cg.size().x, r.center().y - cg.size().y / 2.0), cg, INK);
            if resp.hovered() {
                self.hover_tag = focus;
            }
            resp.on_hover_text(match gap {
                _ if focus == Some(Focus::Alone) => format!("{n} sans aucun camarade de leur ancienne classe"),
                _ if focus == Some(Focus::Cumul) && gap.is_none() => format!("{n} élèves avec au moins {CUMUL} besoins"),
                Some(g) => format!("{name} : {n}, soit environ {} par rapport à une répartition égale", signed(g)),
                None => format!("{name} : {n}"),
            });
        }
    }

    /// Les quatre paliers de maîtrise côte à côte, du plus fragile au plus solide.
    fn grade_bar(&mut self, ui: &mut Ui, class: Id, st: &Stats, gap_of: &impl Fn(Option<Focus>) -> Option<i32>, hover: Option<Focus>) {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let p = ui.painter().clone();
        let max = st.grades.iter().copied().max().unwrap_or(0).max(1) as f32;
        let w = (area.width() - 12.0) / 4.0;
        for (i, n) in st.grades.iter().enumerate() {
            let focus = Some(Focus::Grade(i as u8 + 1));
            let gap = gap_of(focus);
            let r = Rect::from_min_size(area.min + vec2(i as f32 * (w + 4.0), 0.0), vec2(w, 38.0));
            p.rect_filled(r, 4.0, if gap.is_some() { ALERT_SOFT } else if hover == focus { ACCENT_SOFT } else { CARD });
            let color = if gap.is_some() { ALERT } else { INK };
            let text = gap.map_or(n.to_string(), |g| format!("{n} ({})", signed(g)));
            let g = line(ui, &text, bold(13.0), color, w - 4.0);
            p.galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 2.0), g, INK);
            let track = Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 17.0), pos2(r.right() - 6.0, r.bottom() - 13.0));
            p.rect_filled(track, 2.0, LINE);
            p.rect_filled(track.with_max_x(track.left() + track.width() * *n as f32 / max), 2.0, if gap.is_some() { ALERT } else { ACCENT });
            steps(&p, pos2(r.center().x, r.bottom() - 2.0), i as u8 + 1, MUTED);
            let resp = ui.interact(r, EId::unique(("palier", class, i)), Sense::hover());
            if resp.hovered() {
                self.hover_tag = focus;
            }
            resp.on_hover_text(match gap {
                Some(g) => format!("Maîtrise {} : {n}, soit environ {} par rapport à une répartition égale", GRADES[i].to_lowercase(), signed(g)),
                None => format!("Maîtrise {} : {n}", GRADES[i].to_lowercase()),
            });
        }
    }

    fn texture(&mut self, ctx: &egui::Context, s: &Student) -> Option<egui::TextureId> {
        let ph = s.photo.as_ref()?;
        if let Some((old, t)) = self.textures.get(&s.id)
            && std::sync::Arc::ptr_eq(old, ph)
        {
            return Some(t.id());
        }
        let img = image::load_from_memory(ph).ok()?.to_rgb8();
        let size = [img.width() as usize, img.height() as usize];
        let opt = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        let t = ctx.load_texture(format!("photo{}", s.id), egui::ColorImage::from_rgb(size, &img), opt);
        let id = t.id();
        self.textures.insert(s.id, (ph.clone(), t));
        Some(id)
    }

    /// Photo, ou initiales sur une teinte propre à l'élève.
    pub fn portrait(&mut self, ui: &Ui, r: Rect, s: &Student, round: CornerRadius) {
        if let Some(t) = self.texture(ui.ctx(), s) {
            // Photo au format 3:4 : on garde le haut, où se trouve le visage.
            let shown = (r.height() / r.width() * 0.75).min(1.0);
            let top = (1.0 - shown) * 0.25;
            let uv = Rect::from_min_max(pos2(0.0, top), pos2(1.0, top + shown));
            let shape = egui::epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(t, uv);
            ui.painter().add(shape);
        } else {
            let hue = s.name().bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
            let c: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.22, 0.86, 1.0).into();
            ui.painter().rect_filled(r, round, c);
            let ini: String = [&s.first, &s.last].iter().filter_map(|n| n.chars().next()).collect();
            ui.painter().text(r.center(), Align2::CENTER_CENTER, ini, bold(r.height().min(r.width()) * 0.36), INK.gamma_multiply(0.75));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn card(&mut self, ui: &mut Ui, r: Rect, s: &Student, level: &Level, broken: bool, alone: bool, hover: Option<Focus>, order: &[Id], acts: &mut Vec<Act>) {
        let resp = ui.interact(r, EId::unique(("eleve", s.id)), Sense::click_and_drag());
        let group = || if self.sel.contains(&s.id) { self.sel.iter().copied().collect() } else { vec![s.id] };
        // Sur une machine lente, l'appui et un grand mouvement peuvent tomber dans la même image :
        // egui désigne alors la carte survolée, pas celle sur laquelle on a appuyé. Mieux vaut
        // ignorer ce geste que déplacer un autre élève.
        if ui.input(|i| i.pointer.press_origin()).is_none_or(|p| r.contains(p)) {
            resp.dnd_set_drag_payload(Dragged(group()));
        }
        if resp.double_clicked() {
            acts.push(Act::Open(Dialog::Student { draft: Box::new(s.clone()), new_tag: String::new() }));
        } else if resp.clicked() {
            acts.push(Act::Click(s.id, order.to_vec()));
        }
        resp.context_menu(|ui| {
            let ids = group();
            if ids.len() == 1 && ui.button("Ouvrir la fiche").clicked() {
                acts.push(Act::Open(Dialog::Student { draft: Box::new(s.clone()), new_tag: String::new() }));
            }
            for c in &level.classes {
                if ui.button(format!("Vers {}", c.name)).clicked() {
                    acts.push(Act::Move(ids.clone(), Some(c.id)));
                }
            }
            if ui.button("Vers « À placer »").clicked() {
                acts.push(Act::Move(ids.clone(), None));
            }
            ui.separator();
            if ui.button("Supprimer du niveau…").clicked() {
                acts.push(Act::Remove(ids));
            }
        });

        let selected = self.sel.contains(&s.id);
        let lock = level.scenario().locked.get(&s.id);
        let count = needs(s, &self.h.get().tags);
        let grade = s.grade.filter(|_| !self.hide_tags);
        let moving = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).is_some_and(|d| d.0.contains(&s.id));
        let dim = moving || hover.is_some_and(|f| !f.shows(s, &self.h.get().tags, alone));
        let old = ui.painter().opacity();
        if dim {
            ui.multiply_opacity(0.3);
        }
        let stroke = if selected {
            Stroke::new(2.5, ACCENT)
        } else if broken && !self.hide_tags {
            Stroke::new(2.0, ALERT)
        } else {
            Stroke::new(1.0, if resp.hovered() { ACCENT } else { LINE })
        };
        let p = ui.painter().clone();
        p.rect(r, 7.0, if selected { ACCENT_SOFT } else { CARD }, stroke, StrokeKind::Inside);
        let tags: Vec<&Tag> = if self.hide_tags { vec![] } else { self.h.get().tags.iter().filter(|t| s.tags.contains(&t.id)).collect() };
        let tags: Vec<(String, Color32)> = tags.iter().map(|t| (t.name.clone(), rgb(t.color))).collect();

        if self.rows {
            let ph = Rect::from_min_size(r.min + vec2(3.0, 3.0), vec2(32.0, 36.0));
            self.portrait(ui, ph, s, CornerRadius::same(5));
            let x = ph.right() + 7.0;
            let g = line(ui, &s.name(), bold(13.0), INK, r.right() - x - 6.0 - if grade.is_some() { 24.0 } else { 0.0 } - if lock.is_some() { 16.0 } else { 0.0 });
            let y = if tags.is_empty() { r.center().y - g.size().y / 2.0 } else { r.top() + 4.0 };
            p.galley(pos2(x, y), g, INK);
            chips(ui, &tags, Rect::from_min_max(pos2(x, r.top() + 22.0), r.max - vec2(5.0, 3.0)), 1);
            if let Some(g) = grade {
                steps(&p, pos2(r.right() - 17.0, r.top() + 18.0), g, INK);
            }
            if lock.is_some() {
                padlock(&p, pos2(r.right() - if grade.is_some() { 38.0 } else { 14.0 }, r.top() + 12.0));
            }
        } else {
            let round = CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
            let ph = Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(r.width() - 4.0, r.width() * 0.95));
            self.portrait(ui, ph, s, round);
            if !s.origin.is_empty() {
                let g = line(ui, &s.origin, bold(11.0), INK, r.width() * 0.6);
                let b = Rect::from_min_size(ph.min + vec2(4.0, 4.0), g.size() + vec2(8.0, 2.0));
                p.rect_filled(b, 4.0, Color32::from_white_alpha(225));
                p.galley(b.min + vec2(4.0, 1.0), g, INK);
            }
            let badge = |b: Rect| p.rect_filled(b, 4.0, Color32::from_white_alpha(225));
            if let Some(g) = grade {
                let b = Rect::from_min_size(ph.max - vec2(29.0, 18.0), vec2(25.0, 14.0));
                badge(b);
                steps(&p, b.center_bottom() - vec2(0.0, 2.0), g, INK);
            }
            if count >= CUMUL && !self.hide_tags {
                let g = line(ui, &format!("{count} besoins"), bold(11.0), INK, r.width() - 40.0);
                let b = Rect::from_min_size(pos2(ph.left() + 4.0, ph.bottom() - 20.0), g.size() + vec2(8.0, 2.0));
                badge(b);
                p.galley(b.min + vec2(4.0, 1.0), g, INK);
            }
            if lock.is_some() {
                let c = pos2(ph.right() - 11.0, ph.top() + if broken && !self.hide_tags { 32.0 } else { 12.0 });
                badge(Rect::from_center_size(c, vec2(16.0, 18.0)));
                padlock(&p, c);
            }
            let w = r.width() - 12.0;
            p.galley(pos2(r.left() + 6.0, ph.bottom() + 3.0), line(ui, &s.last, bold(13.0), INK, w), INK);
            p.galley(pos2(r.left() + 6.0, ph.bottom() + 18.0), line(ui, &s.first, regular(13.0), INK, w), INK);
            chips(ui, &tags, Rect::from_min_max(pos2(r.left() + 5.0, ph.bottom() + 37.0), r.max - vec2(5.0, 3.0)), 2);
        }
        if broken && !self.hide_tags {
            let c = pos2(r.right() - 13.0, r.top() + 13.0);
            p.circle_filled(c, 9.0, ALERT);
            p.text(c, Align2::CENTER_CENTER, "!", bold(14.0), Color32::WHITE);
        }
        ui.set_opacity(old);

        if !self.hide_tags && !moving {
            resp.on_hover_ui(|ui| {
                ui.label(strong(s.name()));
                if !tags.is_empty() {
                    ui.label(tags.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(", "));
                }
                if let Some(g) = grade {
                    ui.label(format!("Maîtrise {}", GRADES[g.clamp(1, 4) as usize - 1].to_lowercase()));
                }
                if alone {
                    ui.colored_label(ALERT, format!("Sans aucun camarade de {}", s.origin));
                }
                if let Some(why) = lock {
                    ui.label(if why.is_empty() { "Verrouillé".into() } else { format!("Verrouillé : {why}") });
                }
                for l in level.links.iter().filter(|l| l.a == s.id || l.b == s.id) {
                    ui.label(describe(level, l));
                }
                if !s.note.is_empty() {
                    ui.label(muted(&s.note));
                }
            });
        }
    }

    /// La carte suit le pointeur pendant le glissement.
    fn ghost(&mut self, ctx: &egui::Context, level: &Level) {
        let Some(d) = egui::DragAndDrop::payload::<Dragged>(ctx) else { return };
        let (Some(p), Some(s)) = (ctx.pointer_latest_pos(), d.0.first().and_then(|i| level.student(*i))) else { return };
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        let layer = egui::Area::new(egui::Id::unique("fantome")).order(egui::Order::Tooltip).interactable(false).fixed_pos(Pos2::new(p.x + 10.0, p.y + 8.0));
        layer.show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(180.0, 48.0), Sense::hover());
            if d.0.len() > 1 {
                ui.painter().rect(r.translate(vec2(5.0, 5.0)), 8.0, CARD, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
            }
            ui.painter().rect(r, 8.0, CARD, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            self.portrait(ui, Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(34.0, 38.0)), s, CornerRadius::same(5));
            let text = if d.0.len() > 1 { format!("{} élèves", d.0.len()) } else { s.name() };
            let g = line(ui, &text, bold(14.0), INK, 128.0);
            ui.painter().galley(pos2(r.left() + 46.0, r.center().y - g.size().y / 2.0), g, INK);
        });
    }

    pub fn pick_photo_for(&self, id: Id) {
        self.jobs.run(move || {
            let d = rfd::FileDialog::new().set_title("Photo de l'élève").add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp"]);
            match d.pick_file() {
                Some(f) => Msg::OnePhoto(id, std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| crate::photos::shrink(&b))),
                None => Msg::Cancelled(false),
            }
        });
    }
}

pub fn describe(level: &Level, l: &Link) -> String {
    let n = |id| level.student(id).map_or("?".into(), Student::name);
    let k = if l.kind == LinkKind::Separate { "À séparer" } else { "À garder ensemble" };
    let why = if l.reason.is_empty() { String::new() } else { format!(" ({})", l.reason) };
    format!("{k} : {} et {}{why}", n(l.a), n(l.b))
}

/// Quatre marches, remplies jusqu'au palier atteint : lisible sans la couleur.
fn steps(p: &egui::Painter, bottom: Pos2, grade: u8, color: Color32) {
    for i in 0..4u8 {
        let x = bottom.x - 10.0 + i as f32 * 5.0;
        let r = Rect::from_min_max(pos2(x, bottom.y - 3.0 - i as f32 * 2.2), pos2(x + 4.0, bottom.y));
        p.rect_filled(r, 0.5, if i < grade { color } else { LINE });
    }
}

fn padlock(p: &egui::Painter, c: Pos2) {
    p.circle_stroke(c - vec2(0.0, 2.0), 3.2, Stroke::new(1.6, INK));
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 2.5), vec2(10.0, 7.5)), 1.5, INK);
}

/// Étiquettes sur `max` lignes au plus, puis « +n ».
fn chips(ui: &Ui, tags: &[(String, Color32)], area: Rect, max: usize) {
    let (h, mut x, mut row) = (16.0, area.left(), 0);
    for (i, (name, color)) in tags.iter().enumerate() {
        let left = tags.len() - i - 1;
        let g = line(ui, name, regular(11.0), on(*color), area.width() - 8.0);
        let mut w = g.size().x + 8.0;
        if x > area.left() && x + w > area.right() {
            (row, x) = (row + 1, area.left());
        }
        // Garder la place du « +n » sur la dernière ligne.
        let more = left > 0 && row + 1 >= max;
        if row >= max || (more && x + w > area.right() - 22.0 && x > area.left()) {
            let (r, x) = if row >= max { (max - 1, area.right() - 18.0) } else { (row, x) };
            let at = pos2(x, area.top() + r as f32 * (h + 1.5));
            ui.painter().text(at + vec2(2.0, 1.0), Align2::LEFT_TOP, format!("+{}", left + 1), bold(11.0), MUTED);
            return;
        }
        let g = if more && w > area.width() - 22.0 {
            w = area.width() - 22.0;
            line(ui, name, regular(11.0), on(*color), w - 8.0)
        } else {
            g
        };
        let r = Rect::from_min_size(pos2(x, area.top() + row as f32 * (h + 1.5)), vec2(w, h));
        ui.painter().rect_filled(r, 4.0, *color);
        ui.painter().galley(pos2(x + 4.0, r.center().y - g.size().y / 2.0), g, INK);
        x += w + 3.0;
    }
}
