use super::Doc;
use super::board::{describe, signed};
use super::quick::Quick;
use super::theme::*;
use crate::import::{self, Field, Table};
use crate::model::*;
use crate::trombi::{Entry, is_cut};
use eframe::egui::{self, CornerRadius, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};

pub enum Dialog {
    Paste(String),
    Import(Table),
    Trombi { entries: Vec<Entry>, problems: Vec<String> },
    Student { draft: Box<Student>, new_tag: String },
    Tags(Vec<Tag>, String),
    NewLevel { name: String, classes: usize, capacity: usize },
    RenameLevel(usize, String),
    RemoveLevel(usize),
    Class { id: Option<Id>, name: String, capacity: usize },
    RemoveStudents(Vec<Id>),
    Link { ids: Vec<Id>, kind: LinkKind, reason: String },
    Lock { ids: Vec<Id>, reason: String },
    Decisions,
    Propose { redo: bool },
    Scenarios,
    Quick(Quick),
    Report { title: String, intro: String, lines: Vec<String> },
    SaveFailed,
}

impl Dialog {
    pub fn new_level() -> Self {
        Dialog::NewLevel { name: String::new(), classes: 4, capacity: 28 }
    }
}

/// Champ principal d'un petit dialogue : prêt à la saisie, Entrée valide.
fn main_field(ui: &mut Ui, r: egui::Response) -> bool {
    if ui.memory(|m| m.focused().is_none()) && !r.lost_focus() {
        r.request_focus();
    }
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Boutons du bas : (valider, annuler).
fn buttons(ui: &mut Ui, ok: &str, enabled: bool) -> (bool, bool) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let a = ui.add_enabled(enabled, primary(ok)).clicked();
        (a, ui.button("Annuler").clicked())
    })
    .inner
}

/// Motif facultatif, puis validation.
fn why(ui: &mut Ui, reason: &mut String, ok: &str) -> (bool, bool) {
    ui.add_space(6.0);
    ui.label("Motif (facultatif)");
    let r = ui.add(TextEdit::singleline(reason).hint_text("Demande de la famille").desired_width(f32::INFINITY));
    let enter = main_field(ui, r);
    ui.label(muted("Restez factuel : une famille peut demander à consulter ce qui est écrit sur son enfant."));
    let (a, no) = buttons(ui, ok, true);
    (a || enter, no)
}

impl Doc {
    fn decisions(&mut self, ui: &mut Ui) -> bool {
        let Some(l) = self.lv().cloned() else { return false };
        let s = l.scenario();
        ui.label(title("Décisions"));
        if s.locked.is_empty() && l.links.is_empty() {
            ui.label("Aucune pour l'instant. Sélectionnez un élève placé puis « Verrouiller », ou plusieurs élèves puis « À séparer » ou « À garder ensemble ».");
        }
        ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            if !s.locked.is_empty() {
                ui.label(strong(format!("Élèves verrouillés dans « {} »", s.name)));
            }
            for x in l.students.iter().filter(|x| s.locked.contains_key(&x.id)) {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Déverrouiller").clicked() {
                        self.edit_level(|l| l.unlock(&[x.id]));
                    }
                    let class = s.placement.get(&x.id).and_then(|c| l.classes.iter().find(|k| k.id == *c)).map_or("", |c| &c.name);
                    ui.label(format!("{} en {class}", x.name()));
                    ui.label(muted(&s.locked[&x.id]));
                });
            }
            if !l.links.is_empty() {
                ui.add_space(8.0);
                ui.label(strong("Liens, pour tous les scénarios"));
            }
            for k in &l.links {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Retirer").clicked() {
                        self.edit_level(|l| l.unlink(k.a, k.b));
                    }
                    ui.label(describe(&l, k));
                });
            }
        });
        ui.add_space(8.0);
        !ui.add(primary("Fermer")).clicked()
    }

    fn propose_dialog(&mut self, ui: &mut Ui, redo: &mut bool) -> bool {
        let Some(l) = self.lv() else { return false };
        let (total, placed, locked) = (l.students.len(), l.scenario().placement.len(), l.scenario().locked.len());
        ui.label(title("Proposer une répartition"));
        ui.label("Mosaïk ajoute trois scénarios à comparer. Le vôtre n'est pas modifié.");
        ui.add_space(6.0);
        if placed == total {
            *redo = true;
        }
        ui.add_enabled_ui(placed < total, |ui| {
            ui.radio_value(redo, false, match total - placed {
                0 => "Compléter : tous les élèves sont déjà placés".into(),
                1 => "Compléter : placer l'élève restant".into(),
                n => format!("Compléter : placer les {n} élèves restants"),
            });
        });
        ui.radio_value(redo, true, match locked {
            0 => "Tout recomposer (aucun élève n'est verrouillé)".into(),
            1 => "Tout recomposer, sauf l'élève verrouillé".into(),
            n => format!("Tout recomposer, sauf les {n} élèves verrouillés"),
        });
        ui.add_space(6.0);
        ui.label("Sont pris en compte : effectifs, filles et garçons, maîtrise, besoins cumulés, tags « À répartir », présences incertaines, liens et camarades de l'ancienne classe.");
        let missing = |n: usize, what: &str| (n > 0 && total > 0).then(|| format!("{what} non renseigné pour {n} élève{} sur {total}.", if n > 1 { "s" } else { "" }));
        let gaps = [
            missing(l.students.iter().filter(|s| s.gender.is_none()).count(), "Sexe"),
            missing(l.students.iter().filter(|s| s.grade.is_none()).count(), "Niveau de maîtrise"),
        ];
        gaps.iter().flatten().for_each(|g| drop(ui.colored_label(ALERT, g)));
        if !self.hide_tags && gaps.iter().flatten().next().is_some() && ui.button("Compléter avec la saisie rapide").clicked() {
            self.dialog = Some(Dialog::Quick(Quick::new(l, &Default::default())));
            return false;
        }
        let grouped: Vec<&str> = self.h.get().tags.iter().filter(|t| !t.balance && l.students.iter().any(|s| s.tags.contains(&t.id))).map(|t| t.name.as_str()).collect();
        if !grouped.is_empty() {
            ui.label(format!("Non regroupés : {}. Placez d'abord ces élèves dans leur classe et verrouillez-les.", grouped.join(", ")));
        }
        ui.label(muted("C'est un point de départ : Mosaïk ignore tout ce que vous n'avez pas saisi."));
        let (ok, no) = buttons(ui, "Proposer", total > 0 && !l.classes.is_empty());
        if ok {
            self.propose(*redo);
        }
        !(ok || no)
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else {
            self.fade = 0.0;
            return;
        };
        self.fade = if self.calm { 1.0 } else { (self.fade + ctx.input(|i| i.stable_dt).min(0.05) / 0.16).min(1.0) };
        if self.fade < 1.0 {
            ctx.request_repaint();
        }
        let fade = self.fade;
        let mut keep = true;
        let width = match d {
            Dialog::Import(_) => 860.0,
            Dialog::Scenarios => 1000.0,
            Dialog::Trombi { .. } | Dialog::Quick(_) => 780.0,
            Dialog::Paste(_) => 700.0,
            Dialog::Tags(..) | Dialog::Decisions => 640.0,
            Dialog::Propose { .. } => 520.0,
            Dialog::Student { .. } | Dialog::Report { .. } => 560.0,
            _ => 380.0,
        };
        let r = egui::Modal::new(egui::Id::unique("dialogue")).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(26).corner_radius(24)).backdrop_color(tint((fade * 90.0) as u8)).show(ctx, |ui| {
            ui.set_opacity(fade);
            ui.set_width(f32::min(width, ctx.content_rect().width() - 60.0));
            keep = self.dialog_body(ui, &mut d);
        });
        // Un clic à côté ne doit pas faire perdre une saisie : seule Échap ferme.
        if r.is_top_modal && !r.any_popup_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            keep = false;
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }

    fn dialog_body(&mut self, ui: &mut Ui, d: &mut Dialog) -> bool {
        match d {
            Dialog::Paste(text) => {
                ui.label(title("Coller une liste"));
                ui.label("Dans Pronote, affichez la liste des élèves, copiez-la, puis collez-la ici (Ctrl+V). Gardez la ligne d'en-têtes si possible.");
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    ui.add(TextEdit::multiline(text).desired_rows(12).desired_width(f32::INFINITY)).request_focus();
                });
                let (ok, no) = buttons(ui, "Continuer", !text.trim().is_empty());
                if ok {
                    self.dialog = Some(Dialog::Import(import::parse(text)));
                }
                !no
            }
            Dialog::Import(t) => self.import(ui, t),
            Dialog::Trombi { entries, problems } => self.trombi(ui, entries, problems),
            Dialog::Student { draft, new_tag } => self.student(ui, draft, new_tag),
            Dialog::Tags(tags, new) => self.tags(ui, tags, new),
            Dialog::NewLevel { name, classes, capacity } => {
                ui.label(title("Nouveau niveau"));
                let mut enter = false;
                egui::Grid::new("niveau").num_columns(2).show(ui, |ui| {
                    ui.label("Nom");
                    let r = ui.add(TextEdit::singleline(name).hint_text("3e").desired_width(120.0));
                    enter = main_field(ui, r);
                    ui.end_row();
                    ui.label("Nombre de classes");
                    ui.add(egui::DragValue::new(classes).range(1..=20));
                    ui.end_row();
                    ui.label("Effectif maximal");
                    ui.add(egui::DragValue::new(capacity).range(1..=60));
                    ui.end_row();
                });
                let (ok, no) = buttons(ui, "Créer", !name.trim().is_empty());
                let ok = ok || (enter && !name.trim().is_empty());
                if ok {
                    self.h.edit(|p| p.add_level(name, *classes, *capacity));
                    self.level = self.h.get().levels.len() - 1;
                    self.sel.clear();
                }
                !(ok || no)
            }
            Dialog::RenameLevel(i, name) => {
                ui.label(title("Renommer le niveau"));
                let r = ui.text_edit_singleline(name);
                let enter = main_field(ui, r);
                let (ok, no) = buttons(ui, "Renommer", !name.trim().is_empty());
                let ok = ok || (enter && !name.trim().is_empty());
                if ok {
                    self.h.edit(|p| p.levels[*i].name = name.trim().into());
                }
                !(ok || no)
            }
            Dialog::RemoveLevel(i) => {
                let l = &self.h.get().levels[*i];
                ui.label(title(format!("Supprimer « {} » ?", l.name)));
                ui.label(format!("Ses {} élèves, leurs photos et tous ses scénarios seront retirés.", l.students.len()));
                let (ok, no) = buttons(ui, "Supprimer", true);
                if ok {
                    self.h.edit(|p| p.levels.remove(*i));
                    self.say("Niveau supprimé. « Annuler » permet de le retrouver.");
                }
                !(ok || no)
            }
            Dialog::RemoveStudents(ids) => {
                ui.label(title(if ids.len() == 1 { "Supprimer cet élève ?".into() } else { format!("Supprimer ces {} élèves ?", ids.len()) }));
                for s in ids.iter().take(8).filter_map(|i| self.lv()?.student(*i)) {
                    ui.label(s.name());
                }
                ui.label("La suppression vaut pour tous les scénarios du niveau.");
                let (ok, no) = buttons(ui, "Supprimer", true);
                if ok {
                    self.edit_level(|l| l.remove_students(ids));
                }
                !(ok || no)
            }
            Dialog::Class { id, name, capacity } => {
                ui.label(title(if id.is_some() { "Modifier la classe" } else { "Nouvelle classe" }));
                let mut enter = false;
                egui::Grid::new("classe").num_columns(2).show(ui, |ui| {
                    ui.label("Nom");
                    let r = ui.add(TextEdit::singleline(name).desired_width(120.0));
                    enter = main_field(ui, r);
                    ui.end_row();
                    ui.label("Effectif maximal");
                    ui.add(egui::DragValue::new(capacity).range(1..=60));
                    ui.end_row();
                });
                let mut gone = false;
                if let Some(c) = id
                    && ui.button("Supprimer cette classe").on_hover_text("Ses élèves retournent dans « À placer »").clicked()
                {
                    self.edit_level(|l| l.remove_class(*c));
                    gone = true;
                }
                let (ok, no) = buttons(ui, "Valider", !name.trim().is_empty());
                let ok = ok || (enter && !name.trim().is_empty());
                if ok {
                    let (i, name, capacity) = (self.level, name.trim().to_owned(), *capacity);
                    self.h.edit(|p| match id {
                        Some(id) => {
                            if let Some(c) = p.levels[i].classes.iter_mut().find(|c| c.id == *id) {
                                (c.name, c.capacity) = (name, capacity);
                            }
                        }
                        None => {
                            let id = p.new_id();
                            p.levels[i].classes.push(ClassDef { id, name, capacity });
                        }
                    });
                }
                !(ok || no || gone)
            }
            Dialog::Link { ids, kind, reason } => {
                let apart = *kind == LinkKind::Separate;
                ui.label(title(if apart { "Séparer ces élèves" } else { "Garder ces élèves ensemble" }));
                ui.label(if apart { "Vous serez alerté s'ils sont dans la même classe." } else { "Vous serez alerté s'ils sont dans des classes différentes." });
                let (ok, no) = why(ui, reason, "Enregistrer le lien");
                if ok {
                    self.edit_level(|l| l.link(ids, *kind, reason));
                }
                !(ok || no)
            }
            Dialog::Lock { ids, reason } => {
                ui.label(title("Verrouiller"));
                ui.label("Ces élèves ne bougeront plus dans ce scénario, ni à la main ni dans les propositions.");
                let (ok, no) = why(ui, reason, "Verrouiller");
                if ok {
                    self.edit_level(|l| l.lock(ids, reason));
                }
                !(ok || no)
            }
            Dialog::Decisions => self.decisions(ui),
            Dialog::Propose { redo } => self.propose_dialog(ui, redo),
            Dialog::Scenarios => self.scenarios(ui),
            Dialog::Quick(q) => self.quick(ui, q),
            Dialog::Report { title: t, intro, lines } => {
                ui.label(title(t.as_str()));
                ui.label(intro.as_str());
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    lines.iter().for_each(|l| drop(ui.label(l.as_str())));
                });
                ui.add_space(8.0);
                !ui.add(primary("Fermer")).clicked()
            }
            Dialog::SaveFailed => {
                ui.label(title("Votre travail n'est pas enregistré"));
                let e = self.saver.as_ref().and_then(|s| s.error.clone()).unwrap_or_default();
                ui.colored_label(ALERT, e);
                ui.label("L'application reste ouverte pour ne rien perdre.");
                let mut keep = true;
                ui.horizontal(|ui| {
                    if ui.add(primary("Enregistrer une copie…")).clicked() {
                        self.pick_copy();
                        keep = false;
                    }
                    if ui.button("Revenir au tableau").clicked() {
                        keep = false;
                    }
                    if ui.button("Quitter sans enregistrer").clicked() {
                        self.saver = None;
                        self.leaving = true;
                        keep = false;
                    }
                });
                keep
            }
        }
    }

    fn trombi(&mut self, ui: &mut Ui, entries: &mut [Entry], problems: &[String]) -> bool {
        let mut classes: Vec<(String, usize)> = vec![];
        for e in entries.iter() {
            match classes.iter_mut().find(|c| c.0 == e.class) {
                Some(c) => c.1 += 1,
                None => classes.push((e.class.clone(), 1)),
            }
        }
        ui.label(title(format!("{} élèves trouvés", entries.len())));
        let list: Vec<String> = classes
            .iter()
            .map(|(c, n)| format!("{} : {n}", if c.is_empty() { "classe non indiquée" } else { c }))
            .collect();
        ui.label(list.join("   "));
        for p in problems {
            ui.colored_label(ALERT, format!("Fichier non lu : {p}"));
        }
        let cut = entries.iter().filter(|e| is_cut(&e.name)).count();
        if cut > 0 {
            ui.colored_label(ALERT, format!("{cut} noms coupés par Pronote (« … »), en tête de liste : complétez-les ici ou plus tard."));
        }
        let bare = entries.iter().filter(|e| e.photo.is_none()).count();
        if bare > 0 {
            ui.label(format!("{bare} élèves sans photo."));
        }
        ui.label("Vérifiez que chaque photo correspond au nom.");
        // L'ordre est figé à l'ouverture : compléter un nom ne doit pas faire sauter la liste.
        let key = ui.scope_id().with(("ordre", entries.as_ptr() as usize));
        let order: Vec<usize> = ui.data_mut(|d| {
            d.get_temp_mut_or_insert_with(key, || {
                let mut o: Vec<usize> = (0..entries.len()).collect();
                o.sort_by_key(|i| !is_cut(&entries[*i].name));
                o
            })
            .clone()
        });
        let per = 3;
        let w = ui.available_width() / per as f32 - 10.0;
        ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show_rows(ui, 76.0, order.len().div_ceil(per), |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for &i in order.iter().skip(row * per).take(per) {
                        ui.allocate_ui(vec2(w, 76.0), |ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(54.0, 72.0), Sense::hover());
                            let (last, first) = import::split_name(&entries[i].name);
                            // Identifiant provisoire, hors de ceux du fichier.
                            let s = Student { id: Id::MAX - i as Id, last, first, photo: entries[i].photo.clone(), ..Default::default() };
                            self.portrait(&ui.painter().clone(), r, &s, CornerRadius::same(5));
                            ui.vertical(|ui| {
                                let color = if is_cut(&entries[i].name) { ALERT } else { INK };
                                ui.add(TextEdit::singleline(&mut entries[i].name).text_color(color).desired_width(w - 76.0));
                                ui.label(muted(&entries[i].class));
                            });
                        });
                    }
                });
            }
        });
        let level = self.lv().map_or(String::new(), |l| l.name.clone());
        ui.label(muted("Un élève déjà présent est mis à jour : ses tags et sa place sont conservés. Le trombinoscope n'indique pas le sexe : « Saisie rapide » permet de l'ajouter ensuite."));
        let (go, no) = buttons(ui, &format!("Importer dans « {level} »"), true);
        if go {
            let i = self.level;
            let r = self.h.edit(|p| import::apply_trombi(p, i, entries));
            self.say(format!("{} élèves ajoutés, {} mis à jour. « Saisie rapide » permet d'ajouter le sexe, la maîtrise et les tags au clavier.", r.added, r.updated));
        }
        if go || no {
            self.textures.retain(|id, _| *id < Id::MAX / 2);
        }
        !(go || no)
    }

    fn import(&mut self, ui: &mut Ui, t: &mut Table) -> bool {
        ui.label(title("Vérifier l'import"));
        ui.label("Indiquez ce que contient chaque colonne. Celles qui sont ignorées ne seront pas enregistrées.");
        ui.horizontal(|ui| {
            ui.label("Lignes d'en-têtes à passer");
            ui.add(egui::DragValue::new(&mut t.skip).range(0..=t.rows.len()));
        });
        ScrollArea::both().max_height(330.0).show(ui, |ui| {
            egui::Grid::new("apercu").striped(true).min_col_width(110.0).show(ui, |ui| {
                for (i, f) in t.fields.iter_mut().enumerate() {
                    egui::ComboBox::from_id_salt(("champ", i)).width(130.0).selected_text(f.label()).show_ui(ui, |ui| {
                        for (v, n) in Field::ALL {
                            ui.selectable_value(f, v, n);
                        }
                    });
                }
                ui.end_row();
                for (i, row) in t.rows.iter().take(t.skip + 8).enumerate() {
                    for (c, f) in row.iter().zip(&t.fields) {
                        let short: String = c.chars().take(40).collect();
                        let off = i < t.skip || *f == Field::Ignore;
                        ui.label(if off { RichText::new(short).color(MUTED).italics() } else { short.into() });
                    }
                    ui.end_row();
                }
            });
        });
        let n = t.rows.len().saturating_sub(t.skip);
        let ok = import::has_name(&t.fields);
        if !ok {
            ui.colored_label(ALERT, "Indiquez au moins la colonne du nom.");
        }
        let used: Vec<Field> = t.fields.iter().copied().filter(|f| !matches!(f, Field::Ignore | Field::Tags)).collect();
        let twice = used.iter().enumerate().any(|(i, f)| used[..i].contains(f));
        if twice {
            ui.colored_label(ALERT, "Une même information est attribuée à deux colonnes.");
        }
        ui.label(muted("Un élève déjà présent est mis à jour : ses tags, sa photo et sa place sont conservés."));
        let (go, no) = buttons(ui, &format!("Importer {n} lignes"), ok && !twice && n > 0);
        if go {
            let i = self.level;
            let r = self.h.edit(|p| import::apply(p, i, t));
            let mut s = format!("{} élèves ajoutés, {} mis à jour.", r.added, r.updated);
            if r.duplicates > 0 {
                s += &format!(" {} lignes en double ignorées.", r.duplicates);
            }
            if r.nameless.is_empty() {
                self.say(s);
            } else {
                self.dialog = Some(Dialog::Report {
                    title: s,
                    intro: "Ces lignes n'ont pas de nom et n'ont pas été importées :".into(),
                    lines: r.nameless.iter().map(|n| format!("Ligne {n}")).collect(),
                });
            }
        }
        !(go || no)
    }

    fn student(&mut self, ui: &mut Ui, s: &mut Student, new_tag: &mut String) -> bool {
        let new = s.id == 0;
        ui.label(title(if new { "Nouvel élève".into() } else { s.name() }));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(135.0, 180.0), Sense::hover());
                self.portrait(&ui.painter().clone(), r, s, CornerRadius::same(8));
                if ui.button("Choisir une photo…").clicked() {
                    self.pick_photo_for(s.id);
                }
                if s.photo.is_some() && ui.button("Retirer la photo").clicked() {
                    s.photo = None;
                }
            });
            egui::Grid::new("fiche").num_columns(2).show(ui, |ui| {
                for (n, v) in [("Nom", &mut s.last), ("Prénom", &mut s.first), ("Né(e) le", &mut s.birth), ("Classe actuelle", &mut s.origin)] {
                    ui.label(n);
                    ui.add(TextEdit::singleline(v).desired_width(230.0));
                    ui.end_row();
                }
                ui.label("Sexe");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut s.gender, Some(Gender::F), "Fille");
                    ui.selectable_value(&mut s.gender, Some(Gender::G), "Garçon");
                    ui.selectable_value(&mut s.gender, None, "Non renseigné");
                });
                ui.end_row();
                if !self.hide_tags {
                    ui.label("Présence");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut s.doubt, None, "Certaine");
                        for d in [Doubt::MayLeave, Doubt::MayCome] {
                            ui.selectable_value(&mut s.doubt, Some(d), d.label());
                        }
                    });
                    ui.end_row();
                    ui.label("Maîtrise");
                    let name = |g: Option<u8>| g.map_or("Non renseignée".to_owned(), |g| format!("{g}  {}", GRADES[g.clamp(1, 4) as usize - 1]));
                    egui::ComboBox::from_id_salt("maitrise").width(230.0).selected_text(name(s.grade)).show_ui(ui, |ui| {
                        for g in [None, Some(1), Some(2), Some(3), Some(4)] {
                            ui.selectable_value(&mut s.grade, g, name(g));
                        }
                    });
                    ui.end_row();
                    ui.label("Remarque");
                    ui.add(TextEdit::multiline(&mut s.note).desired_rows(2).desired_width(230.0));
                    ui.end_row();
                }
            });
        });
        if self.hide_tags {
            ui.label(muted("Tags, remarque et liens sont masqués."));
        } else {
            ui.label(strong("Tags"));
            ui.horizontal_wrapped(|ui| {
                for t in &self.h.get().tags {
                    let on_ = s.tags.contains(&t.id);
                    let c = rgb(t.color);
                    let text = RichText::new(&t.name).color(if on_ { on(c) } else { INK });
                    let mut b = egui::Button::new(text).stroke(egui::Stroke::new(1.5, c));
                    if on_ {
                        b = b.fill(c);
                    }
                    if ui.add(b).clicked() && !s.tags.remove(&t.id) {
                        s.tags.insert(t.id);
                    }
                }
            });
            ui.horizontal(|ui| {
                let r = ui.add(TextEdit::singleline(new_tag).hint_text("Nouveau tag").desired_width(160.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Ajouter").clicked() || enter) && !new_tag.trim().is_empty() {
                    s.tags.insert(self.h.edit(|p| p.add_tag(new_tag)));
                    new_tag.clear();
                }
            });
            let links: Vec<Link> = self.lv().map(|l| l.links.iter().filter(|l| l.a == s.id || l.b == s.id).cloned().collect()).unwrap_or_default();
            if !links.is_empty() {
                ui.label(strong("Liens"));
            }
            for l in links {
                ui.horizontal(|ui| {
                    ui.label(self.lv().map_or(String::new(), |lv| describe(lv, &l)));
                    if ui.small_button("Retirer").clicked() {
                        self.edit_level(|lv| lv.unlink(l.a, l.b));
                    }
                });
            }
        }
        let (ok, no) = buttons(ui, "Valider", !s.name().is_empty());
        if ok {
            let i = self.level;
            let s = s.clone();
            self.h.edit(|p| {
                if new {
                    let id = p.new_id();
                    p.levels[i].students.push(Student { id, ..s });
                } else if let Some(e) = p.levels[i].students.iter_mut().find(|e| e.id == s.id) {
                    *e = s;
                }
                p.levels[i].sort();
            });
        }
        !(ok || no)
    }

    fn tags(&mut self, ui: &mut Ui, tags: &mut Vec<Tag>, new: &mut String) -> bool {
        ui.label(title("Tags"));
        ui.label("« À répartir » signale les classes qui en ont trop ou trop peu. Décochez pour une option regroupée, comme le latin. « Besoin » compte dans le cumul : un élève est signalé à partir de deux besoins, une maîtrise insuffisante en étant un.");
        let mut threshold = self.h.get().threshold;
        let mut gone = None;
        ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            egui::Grid::new("tags").num_columns(5).show(ui, |ui| {
                for t in tags.iter_mut() {
                    ui.color_edit_button_srgb(&mut t.color);
                    ui.add_sized([200.0, 28.0], TextEdit::singleline(&mut t.name));
                    ui.checkbox(&mut t.balance, "À répartir");
                    ui.checkbox(&mut t.need, "Besoin");
                    let n = self.h.get().levels.iter().flat_map(|l| &l.students).filter(|s| s.tags.contains(&t.id)).count();
                    if ui.button("Supprimer").on_hover_text(format!("Porté par {n} élèves")).clicked() {
                        gone = Some(t.id);
                    }
                    ui.end_row();
                }
            });
        });
        tags.retain(|t| Some(t.id) != gone);
        ui.horizontal(|ui| {
            let r = ui.add(TextEdit::singleline(new).hint_text("Nouveau tag").desired_width(200.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Ajouter").clicked() || enter) && !new.trim().is_empty() {
                // L'identifiant définitif est attribué à la validation.
                let color = PALETTE[tags.len() % PALETTE.len()];
                tags.push(Tag { id: 0, name: new.trim().into(), color, balance: true, need: false });
                new.clear();
                r.request_focus();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Signaler un écart à partir de");
            if ui.add(egui::DragValue::new(&mut threshold).range(1..=10).suffix(" élèves")).changed() {
                self.h.edit(|p| p.threshold = threshold);
            }
        });
        let (ok, no) = buttons(ui, "Valider", tags.iter().all(|t| !t.name.trim().is_empty()));
        if ok {
            self.h.edit(|p| {
                let removed: Vec<Id> = p.tags.iter().map(|t| t.id).filter(|i| !tags.iter().any(|t| t.id == *i)).collect();
                removed.into_iter().for_each(|i| p.remove_tag(i));
                p.tags = tags.clone();
                for i in 0..p.tags.len() {
                    if p.tags[i].id == 0 {
                        p.tags[i].id = p.new_id();
                    }
                }
            });
        }
        !(ok || no)
    }

    /// Les élèves qui changent de classe entre le scénario affiché et un autre ; renvoie celui sur qui on clique.
    fn who_moves(&mut self, ui: &mut Ui, l: &Level) -> Option<Id> {
        if self.versus >= l.scenarios.len() || self.versus == l.active {
            self.versus = if l.active + 1 < l.scenarios.len() { l.active + 1 } else { l.active - 1 };
        }
        ui.horizontal(|ui| {
            ui.label(strong("Qui change de classe"));
            ui.label(format!("si l'on passe de « {} » à", l.scenario().name));
            egui::ComboBox::from_id_salt("autre scénario").width(200.0).selected_text(&l.scenarios[self.versus].name).show_ui(ui, |ui| {
                for (i, s) in l.scenarios.iter().enumerate().filter(|x| x.0 != l.active) {
                    ui.selectable_value(&mut self.versus, i, &s.name);
                }
            });
        });
        let moves = l.moves(l.scenario(), &l.scenarios[self.versus]);
        if moves.is_empty() {
            ui.label("Personne : les classes sont identiques.");
            return None;
        }
        let rank = |c: Option<Id>| l.classes.iter().position(|k| Some(k.id) == c).unwrap_or(l.classes.len());
        let name = |i: usize| l.classes.get(i).map_or("À placer", |c| c.name.as_str());
        let mut groups: std::collections::BTreeMap<(usize, usize), Vec<&Student>> = Default::default();
        for (id, a, b) in &moves {
            groups.entry((rank(*a), rank(*b))).or_default().extend(l.student(*id));
        }
        ui.label(muted(match moves.len() {
            1 => "1 élève. Cliquez sur sa photo pour le retrouver dans le tableau.".into(),
            n => format!("{n} élèves sur {}. Cliquez sur l'un d'eux pour le retrouver dans le tableau.", l.students.len()),
        }));
        let mut clicked = None;
        let used = ui.min_rect().height();
        let tall = (ui.ctx().content_rect().height() - used - 190.0).clamp(110.0, 420.0);
        ScrollArea::vertical().id_salt("changements").max_height(tall).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
            for ((a, b), who) in groups {
                ui.label(strong(format!("{} vers {} ({})", name(a), name(b), who.len())));
                ui.horizontal_wrapped(|ui| {
                    for s in who {
                        let g = ui.painter().layout_no_wrap(s.name(), regular(14.0), INK);
                        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 48.0, 34.0), Sense::click());
                        ui.painter().rect_filled(r, 11.0, tint(if resp.hovered() { 42 } else { 16 }));
                        let ph = egui::Rect::from_min_size(r.min + vec2(3.0, 3.0), vec2(30.0, 28.0));
                        self.portrait(&ui.painter().clone(), ph, s, CornerRadius::same(8));
                        ui.painter().galley(egui::pos2(ph.right() + 8.0, r.center().y - g.size().y / 2.0), g, INK);
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s.name()));
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            clicked = Some(s.id);
                        }
                    }
                });
            }
        });
        clicked
    }

    fn scenarios(&mut self, ui: &mut Ui) -> bool {
        ui.label(title("Comparer les scénarios"));
        let (Some(l), p) = (self.lv().cloned(), self.h.get().clone()) else { return false };
        let mut act: Option<(usize, u8)> = None;
        let mut names: Vec<String> = l.scenarios.iter().map(|s| s.name.clone()).collect();
        // La liste des scénarios laisse de la place aux noms, dessous.
        let tall = if l.scenarios.len() > 1 { (ui.ctx().content_rect().height() * 0.3).clamp(130.0, 260.0) } else { 420.0 };
        ScrollArea::both().id_salt("liste").max_height(tall).show(ui, |ui| {
            egui::Grid::new("scenarios").striped(true).num_columns(l.classes.len() + 6).spacing(vec2(16.0, 10.0)).show(ui, |ui| {
                for h in ["Scénario", "", "À placer", "Écarts", "Isolés", "Liens non respectés"] {
                    ui.label(strong(h));
                }
                l.classes.iter().for_each(|c| drop(ui.label(strong(&c.name))));
                ui.end_row();
                for (i, s) in l.scenarios.iter().enumerate() {
                    let alerts = l.alerts(s, &p.tags, p.threshold);
                    let links = alerts.iter().filter(|a| matches!(a, Alert::Link(_))).count();
                    let alone = alerts.iter().filter(|a| matches!(a, Alert::Alone { .. })).count();
                    let stats = l.stats(s, &p.tags);
                    ui.add_sized([150.0, 28.0], TextEdit::singleline(&mut names[i]));
                    ui.horizontal(|ui| {
                        if ui.selectable_label(i == l.active, "Afficher").clicked() {
                            act = Some((i, 0));
                        }
                        if ui.add_enabled(l.scenarios.len() > 1, egui::Button::new("Supprimer")).clicked() {
                            act = Some((i, 1));
                        }
                    });
                    ui.label((l.students.len() - s.placement.len()).to_string());
                    ui.label((alerts.len() - links - alone).to_string());
                    ui.label(alone.to_string());
                    ui.label(links.to_string());
                    for c in &l.classes {
                        let st = &stats[&c.id];
                        let n = alerts.iter().filter(|a| a.class() == Some(c.id)).count();
                        let t = RichText::new(format!("{} ({} F, {} G)", st.total, st.f, st.g));
                        ui.label(if n > 0 { t.color(ALERT) } else { t }).on_hover_ui(|ui| {
                            for a in alerts.iter().filter(|a| a.class() == Some(c.id)) {
                                ui.label(match a {
                                    Alert::Tag { tag, gap, .. } if !self.hide_tags => {
                                        format!("{} : {}", p.tags.iter().find(|t| t.id == *tag).map_or("?", |t| &t.name), signed(*gap))
                                    }
                                    Alert::Girls { gap, .. } => format!("Filles : {}", signed(*gap)),
                                    Alert::Alone { student, .. } => {
                                        format!("{} : sans camarade de son ancienne classe", l.student(*student).map_or(String::new(), Student::name))
                                    }
                                    Alert::Grade { grade, gap, .. } if !self.hide_tags => {
                                        format!("Maîtrise {} : {}", GRADES[*grade as usize - 1].to_lowercase(), signed(*gap))
                                    }
                                    Alert::Cumul { gap, .. } if !self.hide_tags => format!("Besoins cumulés : {}", signed(*gap)),
                                    Alert::Over { by, .. } => format!("Effectif dépassé de {by}"),
                                    _ => "Un critère masqué est mal réparti".into(),
                                });
                            }
                        });
                    }
                    ui.end_row();
                }
            });
        });
        for (i, n) in names.into_iter().enumerate() {
            if n != l.scenarios[i].name {
                self.edit_level(|l| l.scenarios[i].name = n);
            }
        }
        ui.label(muted("Moins d'écarts ne veut pas dire meilleure classe : les tags ne disent pas tout."));
        if l.scenarios.len() > 1 {
            ui.separator();
            if let Some(id) = self.who_moves(ui, &l) {
                self.sel = [id].into();
                return false;
            }
        }
        match act {
            Some((i, 0)) => drop(self.edit_level(|l| l.active = i)),
            Some((i, _)) => drop(self.edit_level(|l| {
                l.scenarios.remove(i);
                if l.active > i {
                    l.active -= 1;
                }
                l.sanitize();
            })),
            None => {}
        }
        ui.add_space(8.0);
        !ui.add(primary("Fermer")).clicked()
    }
}
