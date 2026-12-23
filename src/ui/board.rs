use super::dialogs::Dialog;
use super::theme::*;
use super::preview::{self, Cell, Preview, Row, Tone};
use super::{Doc, Msg, glass, home};
use crate::model::*;
use crate::text::norm;
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, Id as EId, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, text::LayoutJob, vec2};
use std::collections::{BTreeMap, BTreeSet};

pub const EDGE: f32 = 16.0;
pub const GAP: f32 = 12.0;

/// Élèves en cours de déplacement.
#[derive(Clone)]
pub struct Dragged(pub Vec<Id>);

/// Compteur survolé : les élèves concernés ressortent.
#[derive(Clone, Copy, PartialEq)]
pub enum Focus {
    Tag(Id),
    Grade(u8),
    Cumul,
    Alone,
    Doubt,
}

impl Focus {
    fn shows(self, s: &Student, tags: &[Tag], alone: bool) -> bool {
        match self {
            Focus::Tag(t) => s.tags.contains(&t),
            Focus::Grade(g) => s.grade == Some(g),
            Focus::Cumul => needs(s, tags) >= CUMUL,
            Focus::Alone => alone,
            Focus::Doubt => s.doubt.is_some(),
        }
    }
}

/// Actions décidées pendant le dessin, appliquées ensuite.
pub enum Act {
    Move(Vec<Id>, Option<Id>),
    Click(Id, Vec<Id>),
    Open(Dialog),
    Remove(Vec<Id>),
}

/// Position animée d'une carte, relative au contenu de sa classe : faire défiler ne l'agite pas.
pub struct Glide {
    pane: Option<Id>,
    home: Pos2,
    /// x, y, largeur, hauteur, et leurs vitesses.
    at: [f32; 4],
    speed: [f32; 4],
    wait: f32,
    /// En vol entre deux classes : dessinée par-dessus tout.
    air: bool,
}

/// Ressort légèrement souple ; vrai quand la carte est arrivée.
fn spring(at: &mut [f32; 4], speed: &mut [f32; 4], to: [f32; 4], dt: f32) -> bool {
    let steps = (dt / 0.004).ceil().max(1.0);
    let h = dt / steps;
    for _ in 0..steps as usize {
        for i in 0..4 {
            speed[i] += ((to[i] - at[i]) * 230.0 - speed[i] * 24.0) * h;
            at[i] += speed[i] * h;
        }
    }
    let there = (0..4).all(|i| (to[i] - at[i]).abs() < 0.4 && speed[i].abs() < 6.0);
    if there {
        (*at, *speed) = (to, [0.0; 4]);
    }
    there
}

/// Les plus grandes vignettes qui font tenir `n` élèves dans la place donnée.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    pub cols: usize,
    pub size: Vec2,
    /// Place pour le nom de famille sous le prénom.
    pub last: bool,
}

const SPACE: f32 = 5.0;

pub fn fit(area: Vec2, n: usize) -> Fit {
    let make = |cols: usize, last: bool| {
        let w = (((area.x + SPACE) / cols as f32) - SPACE).min(104.0);
        Fit { cols, size: vec2(w, w * 0.8 + if last { 30.0 } else { 16.0 }), last }
    };
    for (last, min) in [(true, 64.0), (false, 46.0)] {
        for cols in 1..=n.max(1) {
            let f = make(cols, last);
            if f.size.x < min {
                break;
            }
            if n.div_ceil(cols) as f32 * (f.size.y + SPACE) - SPACE <= area.y {
                return f;
            }
        }
    }
    // Trop d'élèves : la classe défile, mais on en montre le plus possible.
    make(((area.x + SPACE) / (50.0 + SPACE)).floor().max(1.0) as usize, false)
}

pub fn signed(n: i32) -> String {
    if n > 0 { format!("+{n}") } else { format!("−{}", -n) }
}

/// Une ligne de texte, coupée par « … » si elle dépasse.
fn line(p: &Painter, text: &str, font: egui::FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    p.layout_job(job)
}

/// Élèves dont le prénom est porté par un autre élève du niveau.
fn twins(level: &Level) -> BTreeSet<Id> {
    let mut by: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    level.students.iter().for_each(|s| by.entry(norm(&s.first)).or_default().push(s.id));
    by.into_values().filter(|v| v.len() > 1).flatten().collect()
}

/// Prénom, suivi de l'initiale du nom pour les homonymes.
fn short_name(s: &Student, twins: &BTreeSet<Id>) -> String {
    if s.first.is_empty() {
        return s.last.clone();
    }
    match s.last.chars().next() {
        Some(c) if twins.contains(&s.id) => format!("{} {c}.", s.first),
        _ => s.first.clone(),
    }
}

/// Ce qu'il faut regarder dans une classe : version courte, version longue, élèves concernés.
fn remarks(level: &Level, class: Id, alerts: &[Alert], tags: &[Tag]) -> Vec<(String, String, Option<Focus>)> {
    let place = &level.scenario().placement;
    let share = "par rapport à une répartition égale";
    let name = |id: &Id| level.student(*id).map_or(String::new(), Student::name);
    let mut v: Vec<(i32, (String, String, Option<Focus>))> = alerts
        .iter()
        .filter_map(|a| {
            Some(match a {
                Alert::Link(l) if place.get(&l.a) == Some(&class) || place.get(&l.b) == Some(&class) => (1000, ("Lien non respecté".into(), describe(level, l), None)),
                _ if a.class() != Some(class) => return None,
                Alert::Over { by, .. } => (900, (format!("Effectif +{by}"), format!("Effectif dépassé de {by}"), None)),
                Alert::Alone { student, .. } => (800, ("Élève isolé".into(), format!("{} : aucun camarade de son ancienne classe", name(student)), Some(Focus::Alone))),
                Alert::Girls { gap, .. } => (gap.abs(), (format!("Filles {}", signed(*gap)), format!("Filles : environ {} {share}", signed(*gap)), None)),
                Alert::Cumul { gap, .. } => (gap.abs(), (format!("Cumul {}", signed(*gap)), format!("Besoins cumulés : environ {} {share}", signed(*gap)), Some(Focus::Cumul))),
                Alert::Grade { grade, gap, .. } => {
                    let g = GRADES[*grade as usize - 1];
                    (gap.abs(), (format!("{g} {}", signed(*gap)), format!("Maîtrise {} : environ {} {share}", g.to_lowercase(), signed(*gap)), Some(Focus::Grade(*grade))))
                }
                Alert::Tag { tag, gap, .. } => {
                    let t = tags.iter().find(|t| t.id == *tag)?;
                    (gap.abs(), (format!("{} {}", t.name, signed(*gap)), format!("{} : environ {} {share}", t.name, signed(*gap)), Some(Focus::Tag(*tag))))
                }
                Alert::Link(_) => return None,
            })
        })
        .collect();
    v.sort_by_key(|x| -x.0);
    v.into_iter().map(|x| x.1).collect()
}

impl Doc {
    pub fn board(&mut self, ui: &mut Ui) {
        let all = ui.ctx().content_rect().shrink(EDGE);
        let top = Rect::from_min_size(all.min, vec2(all.width(), if self.lv().is_some() { 98.0 } else { 56.0 }));
        let level = self.seen();
        let tags = self.h.get().tags.clone();
        let alerts = level.as_ref().map_or(vec![], |l| l.alerts(l.scenario(), &tags, self.h.get().threshold));
        if self.stage.is_none() {
            self.top(ui, top, alerts.len());
        }
        let under = Rect::from_min_max(pos2(all.left(), top.bottom() + GAP), all.max);
        let Some(level) = level else {
            let r = Rect::from_center_size(under.center(), vec2(460.0, 190.0));
            glass::panel(ui.painter(), r, 26.0, 0.25);
            ui.scope_builder(UiBuilder::new().max_rect(r.shrink(28.0)), |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(title("Commencez par un niveau"));
                    ui.label(muted("Par exemple « 3e » pour composer les troisièmes de l'an prochain."));
                    ui.add_space(8.0);
                    if ui.add(primary("Créer un niveau")).clicked() {
                        self.dialog = Some(Dialog::new_level());
                    }
                });
            });
            self.toast(ui.ctx());
            return;
        };
        self.twins = twins(&level);
        let stats = level.stats(level.scenario(), &tags);
        let hover = self.hover_tag.take();
        let mut acts = vec![];

        // Changer de niveau n'anime rien ; changer de scénario fait voyager les élèves en vague.
        let shown = (self.level, level.active);
        if self.shown.0 != shown.0 {
            self.glides.clear();
        }
        self.wave = self.shown != shown;
        self.shown = shown;
        let released = ui.input(|i| i.pointer.any_released());
        let dropped = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).filter(|_| released);
        if let (Some(d), Some(p)) = (&dropped, ui.ctx().pointer_latest_pos()) {
            // La carte repart de l'endroit où on la lâche.
            for id in &d.0 {
                if let Some(g) = self.glides.get_mut(id) {
                    (g.at[0], g.at[1]) = (p.x - g.home.x - g.at[2] / 2.0, p.y - g.home.y - g.at[3] / 2.0);
                    g.air = true;
                }
            }
        }

        self.aim = None;
        if self.stage.is_some() {
            self.stage_view(ui, &level, &stats, &alerts, &tags, &mut acts);
            self.finish(ui, &level, &tags, dropped.is_some(), acts);
            return;
        }

        // Colonne de droite, redimensionnable.
        let max = (all.width() * 0.55).max(290.0);
        self.side = self.side.clamp(290.0, max);
        let split = under.right() - self.side;
        let grip = Rect::from_min_max(pos2(split - GAP, under.top()), pos2(split, under.bottom()));
        let g = ui.interact(grip, EId::unique("largeur"), Sense::drag());
        if g.hovered() || g.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            ui.painter().rect_filled(Rect::from_center_size(grip.center(), vec2(4.0, 60.0)), 2.0, Color32::WHITE);
        }
        self.side -= g.drag_delta().x;

        let side = Rect::from_min_max(pos2(split, under.top()), under.max);
        let pool = level.students.iter().filter(|s| !level.scenario().placement.contains_key(&s.id)).count();
        let hide = self.hide_tags || level.scenario().placement.is_empty();
        let table = if hide { vec![] } else { preview::rows(&level, &alerts, &tags) };
        let want = if level.students.is_empty() {
            280.0
        } else if self.rows {
            62.0 + pool.max(1) as f32 * 47.0
        } else if pool == 0 {
            82.0
        } else {
            let cols = ((side.width() - 23.0) / 71.0).floor().max(1.0) as usize;
            64.0 + pool.div_ceil(cols) as f32 * 92.0
        };
        // Le tableau garde toujours sa place : c'est lui qu'on regarde en déplaçant un élève.
        // Quand la hauteur manque, il se resserre, puis la réserve, puis la fiche défile.
        let room = side.height() - GAP - if table.is_empty() { 0.0 } else { GAP };
        let tall = |row: f32| if table.is_empty() { 0.0 } else { 46.0 + table.len() as f32 * row };
        let card = self.card_h + 24.0;
        let row_h = ((room - want.min(118.0) - card).min(room * 0.55) - 46.0).max(0.0) / table.len().max(1) as f32;
        let row_h = row_h.clamp(18.5, 27.0);
        let table_h = tall(row_h).min(room * 0.55);
        let least = want.min(118.0);
        let pool_h = want.min((room - table_h - card).max(least)).min(room - table_h);
        let reserve = Rect::from_min_size(side.min, vec2(side.width(), pool_h));
        let bottom = side.bottom() - if table.is_empty() { 0.0 } else { table_h + GAP };
        let file = Rect::from_min_max(pos2(side.left(), reserve.bottom() + GAP), pos2(side.right(), bottom));
        let compare = Rect::from_min_max(pos2(side.left(), side.bottom() - table_h), side.max);

        // La grille de classes qui donne les plus grandes vignettes.
        let grid = Rect::from_min_max(under.min, pos2(split - GAP, under.bottom()));
        let n = level.classes.len();
        if n == 0 {
            glass::panel(ui.painter(), grid, 22.0, 0.0);
            ui.scope_builder(UiBuilder::new().max_rect(grid.shrink(28.0)), |ui| {
                ui.label(title("Aucune classe"));
                if ui.add(primary("Ajouter une classe")).clicked() {
                    self.dialog = Some(new_class(&level));
                }
            });
        }
        let pane = |cols: usize| {
            let rows = n.div_ceil(cols) as f32;
            vec2((grid.width() + GAP) / cols as f32 - GAP, ((grid.height() + GAP) / rows - GAP).max(230.0))
        };
        let most = level.classes.iter().map(|c| c.capacity).max().unwrap_or(28);
        let score = |cols: usize| {
            let p = pane(cols);
            let (f, area) = (fit(p - vec2(28.0, 84.0), most), p - vec2(28.0, 84.0));
            let shown = (((area.y + SPACE) / (f.size.y + SPACE)).floor() * f.cols as f32).min(most as f32);
            // D'abord tout voir, ensuite voir grand.
            (shown * 1000.0 + f.size.x) as i64 - if p.x < 220.0 { 10_000_000 } else { 0 } - if n.div_ceil(cols) as f32 * (p.y + GAP) - GAP > grid.height() + 1.0 { 1_000_000 } else { 0 }
        };
        let cols = (1..=n).max_by_key(|c| (score(*c), std::cmp::Reverse(*c))).unwrap_or(1);
        let size = pane(cols);
        ui.scope_builder(UiBuilder::new().id_salt("classes").max_rect(grid), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // Laisse à l'ombre des panneaux la place de s'étaler.
            ui.set_clip_rect(grid.expand(GAP).intersect(ui.ctx().content_rect()));
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_clip_rect(grid.expand(GAP).intersect(ui.ctx().content_rect()));
                let (area, _) = ui.allocate_exact_size(vec2(grid.width(), n.div_ceil(cols) as f32 * (size.y + GAP) - GAP), Sense::hover());
                for (i, c) in level.classes.iter().enumerate() {
                    let r = Rect::from_min_size(area.min + vec2((i % cols) as f32 * (size.x + GAP), (i / cols) as f32 * (size.y + GAP)), size);
                    self.pane(ui, r, &level, Some(c), &stats, &alerts, &tags, hover, &mut acts);
                }
            });
        });
        self.pane(ui, reserve, &level, None, &stats, &alerts, &tags, hover, &mut acts);
        self.inspector(ui, file, &level, &tags, &mut acts);
        let next = self.effect(&level, &tags);
        if !table.is_empty() {
            glass::panel(ui.painter(), compare, 22.0, 0.0);
            ui.scope_builder(UiBuilder::new().id_salt("tableau").max_rect(compare.shrink2(vec2(16.0, 10.0))), |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(compare.width() - 34.0);
                    self.table(ui, &level, &table, next.as_ref().map(|n| &n.rows[..]).filter(|r| !r.is_empty()), row_h, hover);
                });
            });
        }
        self.finish(ui, &level, &tags, dropped.is_some(), acts);
    }

    /// Ce que donnerait le déplacement visé en ce moment.
    fn effect(&self, level: &Level, tags: &[Tag]) -> Option<Preview> {
        let (ids, class) = self.aim.as_ref()?;
        preview::preview(level, tags, self.h.get().threshold, ids, *class, self.hide_tags)
    }

    /// Fin de l'image : carte en main, message, puis actions décidées pendant le dessin.
    fn finish(&mut self, ui: &mut Ui, level: &Level, tags: &[Tag], dropped: bool, acts: Vec<Act>) {
        if dropped {
            egui::DragAndDrop::clear_payload(ui.ctx());
        }
        self.ghost(ui.ctx(), level, tags);
        self.toast(ui.ctx());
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

    fn top(&mut self, ui: &mut Ui, r: Rect, alerts: usize) {
        glass::panel(ui.painter(), r, 28.0, 0.0);
        // Chaque niveau de plus prend de la place dans la barre.
        let wide = r.width();
        let first = wide - self.h.get().levels.len().saturating_sub(1) as f32 * 58.0;
        ui.scope_builder(UiBuilder::new().id_salt("haut").max_rect(r.shrink2(vec2(10.0, 9.0))), |ui| {
            ui.spacing_mut().interact_size.y = 38.0;
            ui.spacing_mut().button_padding = vec2(14.0, 9.0);
            ui.spacing_mut().item_spacing.x = 7.0;
            let v = &mut ui.style_mut().visuals.widgets;
            for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
                w.corner_radius = CornerRadius::same(19);
            }
            v.inactive.weak_bg_fill = Color32::from_white_alpha(150);
            v.hovered.weak_bg_fill = Color32::WHITE;
            v.open.weak_bg_fill = Color32::WHITE;
            // Rangée du haut : où l'on est. Rangée du bas : ce que l'on fait.
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 37.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                for i in 0..self.h.get().levels.len() {
                    let on = i == self.level;
                    let name = RichText::new(&self.h.get().levels[i].name).font(bold(18.0)).color(if on { Color32::WHITE } else { INK });
                    let b = egui::Button::new(name);
                    if ui.add(if on { b.fill(INK) } else { b }).clicked() {
                        self.level = i;
                        self.sel.clear();
                    }
                }
                if self.lv().is_some() {
                    self.scenario_menu(ui);
                    if first > 900.0 {
                        if ui.button("Dupliquer").on_hover_text("Tester une variante sans perdre celle-ci").clicked() {
                            self.duplicate();
                        }
                        if ui.button("Comparer").on_hover_text("Comparer, renommer ou supprimer les scénarios").clicked() {
                            self.dialog = Some(Dialog::Scenarios);
                        }
                    }
                }
                if first > 1180.0 && self.lv().is_some_and(|l| !l.scenario().placement.is_empty()) {
                    ui.label(muted(match alerts {
                        _ if self.hide_tags => "Données masquées".to_owned(),
                        0 => "Aucun écart à signaler".into(),
                        1 => "1 point à regarder".into(),
                        n => format!("{n} points à regarder"),
                    }));
                }
                if first > 1230.0 {
                    self.doubt_toggle(ui);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.lv().is_some() && ui.add(primary("Proposer")).on_hover_text("Obtenir trois répartitions à discuter, sans toucher à la vôtre").clicked() {
                        self.dialog = Some(Dialog::Propose { redo: false });
                    }
                    ui.menu_button("Menu", |ui| self.menu(ui));
                    if ui.add_enabled(self.h.can_redo(), egui::Button::new("Rétablir")).on_hover_text("Ctrl+Maj+Z").clicked() {
                        self.h.redo();
                    }
                    if ui.add_enabled(self.h.can_undo(), egui::Button::new("Annuler")).on_hover_text("Ctrl+Z").clicked() {
                        self.h.undo();
                    }
                    self.save_state(ui);
                });
            });
            if self.lv().is_none() {
                return;
            }
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 37.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.menu_button("Importer", |ui| self.import_menu(ui));
                let some = self.lv().is_some_and(|l| !l.students.is_empty());
                if !self.hide_tags && ui.add_enabled(some, egui::Button::new("Saisie rapide")).on_hover_text("Sexe, maîtrise et tags au clavier, un élève à la fois").clicked() {
                    self.start_quick();
                }
                if !self.hide_tags && ui.button("Tags").on_hover_text("Créer, renommer, colorer les tags").clicked() {
                    self.dialog = Some(Dialog::Tags(self.h.get().tags.clone(), String::new()));
                }
                if !self.hide_tags && ui.button("Décisions").on_hover_text("Élèves verrouillés, liens et motifs").clicked() {
                    self.dialog = Some(Dialog::Decisions);
                }
                ui.menu_button("Exporter", |ui| self.export_menu(ui));
                if wide > 1250.0 && ui.button("Ajouter une classe").clicked() {
                    self.dialog = self.lv().map(new_class);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let classes = self.lv().is_some_and(|l| !l.classes.is_empty());
                    if ui.add_enabled(classes, egui::Button::new("Présenter")).on_hover_text("Une ou deux classes en grand et en plein écran, données masquées").clicked() {
                        self.start_stage(&ui.ctx().clone());
                    }
                    if wide > 990.0 {
                        let hide = if self.hide_tags { "Afficher les données" } else { "Masquer les données" };
                        if ui.button(hide).on_hover_text("À masquer avant de projeter l'écran").clicked() {
                            self.toggle_hide();
                        }
                    }
                    if wide > 1130.0 {
                        let view = if self.rows { "Voir en photos" } else { "Voir en liste" };
                        if ui.button(view).clicked() {
                            self.rows = !self.rows;
                        }
                    }
                    if !self.hide_tags && !self.h.get().tags.is_empty() {
                        self.filter_menu(ui);
                    }
                    let w = if wide > 1300.0 { 150.0 } else if wide > 830.0 { 100.0 } else { 62.0 };
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Rechercher").desired_width(w).margin(vec2(14.0, 10.0)).background_color(Color32::from_white_alpha(150)));
                });
            });
        });
    }

    /// Montre le tableau avec ou sans les élèves dont la présence est incertaine.
    fn doubt_toggle(&mut self, ui: &mut Ui) {
        let n = self.lv().map_or(0, |l| l.students.iter().filter(|s| s.doubt.is_some()).count());
        if n == 0 || (self.hide_tags && !self.without) {
            return;
        }
        let who = if n == 1 { "l'incertain".to_owned() } else { format!("les {n} incertains") };
        let r = ui.add(egui::Button::new(format!("{} {who}", if self.without { "Avec" } else { "Sans" })).selected(self.without));
        if r.clicked() {
            self.without = !self.without;
        }
        r.on_hover_ui(|ui| {
            ui.label("Élèves marqués « Départ possible » ou « Arrivée possible »");
            let (Some(l), p) = (self.lv(), self.h.get()) else { return };
            if self.hide_tags {
                return;
            }
            let count = |l: &Level| l.alerts(l.scenario(), &p.tags, p.threshold).len();
            ui.label(format!("Points à regarder : {} avec eux, {} sans eux", count(l), count(&l.certain())));
        });
    }

    fn import_menu(&mut self, ui: &mut Ui) {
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
        if ui.button("Ajouter un élève…").clicked() {
            self.dialog = Some(Dialog::Student { draft: Default::default(), new_tag: String::new() });
        }
    }

    fn export_menu(&mut self, ui: &mut Ui) {
        if ui.button("Imprimer les classes, avec photos (PDF)…").on_hover_text("Sans tags, maîtrise, liens ni motifs").clicked() {
            self.print();
        }
        if ui.button("Classes, sans les tags (CSV)…").clicked() {
            self.export(false);
        }
        if ui.button("Classes, avec les tags (CSV)…").clicked() {
            self.export(true);
        }
    }

    fn duplicate(&mut self) {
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

    pub(super) fn toggle_hide(&mut self) {
        self.hide_tags = !self.hide_tags;
        self.filter.clear();
    }

    fn filter_menu(&mut self, ui: &mut Ui) {
        let label = if self.filter.is_empty() { "Filtrer".into() } else { format!("Filtre ({})", self.filter.len()) };
        ui.menu_button(label, |ui| {
            for t in &self.h.get().tags {
                let mut on = self.filter.contains(&t.id);
                if ui.checkbox(&mut on, &t.name).changed() && !self.filter.remove(&t.id) {
                    self.filter.insert(t.id);
                }
            }
            if !self.filter.is_empty() && ui.button("Tout afficher").clicked() {
                self.filter.clear();
            }
        });
    }

    fn scenario_menu(&mut self, ui: &mut Ui) {
        let l = self.lv().unwrap();
        let (names, active): (Vec<String>, usize) = (l.scenarios.iter().map(|s| s.name.clone()).collect(), l.active);
        ui.menu_button(names[active].clone(), |ui| {
            for (i, n) in names.iter().enumerate() {
                if ui.selectable_label(i == active, n).clicked() {
                    self.edit_level(|l| l.active = i);
                }
            }
            ui.separator();
            if ui.button("Dupliquer").clicked() {
                self.duplicate();
            }
            if ui.button("Comparer, renommer, supprimer…").clicked() {
                self.dialog = Some(Dialog::Scenarios);
            }
        });
    }

    fn menu(&mut self, ui: &mut Ui) {
        if self.lv().is_some() {
            if ui.button(if self.hide_tags { "Afficher les données" } else { "Masquer les données" }).clicked() {
                self.toggle_hide();
            }
            self.doubt_toggle(ui);
            if ui.button("Ajouter une classe…").clicked() {
                self.dialog = self.lv().map(new_class);
            }
        }
        if ui.button("Ajouter un niveau…").clicked() {
            self.dialog = Some(Dialog::new_level());
        }
        if let Some(name) = self.lv().map(|l| l.name.clone()) {
            if ui.button(format!("Renommer « {name} »…")).clicked() {
                self.dialog = Some(Dialog::RenameLevel(self.level, name.clone()));
            }
            if ui.button(format!("Supprimer « {name} »…")).clicked() {
                self.dialog = Some(Dialog::RemoveLevel(self.level));
            }
        }
        ui.separator();
        ui.checkbox(&mut self.rows, "Présenter les élèves en liste");
        if ui.checkbox(&mut self.calm, "Réduire les animations").changed() {
            home::set_flag(home::CALM, self.calm);
        }
        ui.horizontal(|ui| {
            ui.label("Taille");
            let z = ui.ctx().zoom_factor();
            for (n, by) in [("−", -0.1), ("+", 0.1)] {
                if ui.button(n).on_hover_text(if by < 0.0 { "Ctrl et −" } else { "Ctrl et +" }).clicked() {
                    ui.ctx().set_zoom_factor(((z + by) * 10.0).round().clamp(8.0, 20.0) / 10.0);
                }
            }
            ui.label(format!("{:.0} %", z * 100.0));
        });
        ui.separator();
        if self.saver.is_some() && ui.button("Enregistrer une copie…").clicked() {
            self.pick_copy();
        }
        if self.saver.is_none() && self.tour.is_none() && ui.button("Suivre le guide").clicked() {
            self.tour = Some(super::tour::Tour::new(self.h.get()));
        }
        if ui.button("Fermer et revenir à l'accueil").clicked() {
            self.leaving = true;
        }
    }

    /// Message bref, en bas de l'écran.
    fn toast(&mut self, ctx: &egui::Context) {
        let Some((text, bad)) = self.notice.clone() else { return };
        let area = egui::Area::new(EId::unique("message")).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -28.0));
        area.show(ctx, |ui| {
            let f = egui::Frame::popup(ui.style()).corner_radius(24).inner_margin(egui::Margin::symmetric(18, 9));
            f.show(ui, |ui| {
                ui.set_max_width((ctx.content_rect().width() - 120.0).min(760.0));
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        self.notice = None;
                    }
                    ui.add(egui::Label::new(RichText::new(text).color(if bad { ALERT } else { INK })).wrap());
                });
            });
        });
    }

    pub(super) fn save_state(&mut self, ui: &mut Ui) {
        let rev = self.h.revision;
        let Some(s) = &mut self.saver else {
            ui.colored_label(ACCENT, "Exemple fictif").on_hover_text("Rien n'est enregistré");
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

    /// Durée d'animation, nulle si l'utilisateur les a réduites.
    fn time(&self, s: f32) -> f32 {
        if self.calm { 0.0 } else { s }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pane(&mut self, ui: &mut Ui, rect: Rect, level: &Level, class: Option<&ClassDef>, stats: &BTreeMap<Id, Stats>, alerts: &[Alert], tags: &[Tag], hover: Option<Focus>, acts: &mut Vec<Act>) {
        let cid = class.map(|c| c.id);
        let place = &level.scenario().placement;
        let ctx = ui.ctx().clone();

        // Dépôt : tout le panneau est une cible.
        let mut warning = None;
        let mut hot = false;
        if let Some(d) = egui::DragAndDrop::payload::<Dragged>(&ctx)
            && let Some(p) = ctx.pointer_latest_pos()
            && rect.intersect(ui.clip_rect()).contains(p)
        {
            hot = true;
            self.aim = Some((d.0.clone(), cid));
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
            }
            if ctx.input(|i| i.pointer.any_released()) {
                acts.push(Act::Move(d.0.clone(), cid));
            }
        }
        let glow = ctx.animate_bool_with_time(EId::unique(("lueur", cid)), hot, self.time(0.18));
        glass::panel(ui.painter(), rect, 22.0, glow);

        let mine: Vec<&Student> = level.students.iter().filter(|s| place.get(&s.id).copied() == cid).collect();
        let p = ui.painter().clone();
        let (left, right) = (rect.left() + 16.0, rect.right() - 16.0);
        let bar = class.is_some() && !self.hide_tags && level.students.iter().any(|s| s.grade.is_some());

        // En-tête : nom (cliquable), effectif, puis ce qu'il faut regarder.
        let name = line(&p, class.map_or("À placer", |c| &c.name), bold(22.0), INK, rect.width() * 0.42);
        let name_at = Rect::from_min_size(pos2(left, rect.top() + 11.0), name.size());
        p.galley(name_at.min, name, INK);
        let over = class.is_some_and(|c| mine.len() > c.capacity);
        // « 24 à 26 » : effectif sans, puis avec les élèves incertains.
        let unsure = if self.hide_tags { 0 } else { mine.iter().filter(|s| s.doubt.is_some()).count() };
        let size = if unsure > 0 { format!("{} à {}", mine.len() - unsure, mine.len()) } else { mine.len().to_string() };
        let count = class.map_or(size.clone(), |c| format!("{size} / {}", c.capacity));
        let count = line(&p, &count, if over { bold(14.5) } else { regular(14.5) }, if over { ALERT } else { MUTED }, 120.0);
        let count_at = pos2(name_at.right() + 8.0, name_at.bottom() - count.size().y - 2.0);
        let free = count_at.x + count.size().x + 10.0;
        p.galley(count_at, count, INK);
        if let Some(c) = class {
            let staged = self.stage.is_some();
            let r = ui.interact(name_at.expand(4.0), EId::unique(("nom", c.id)), Sense::click());
            if r.hovered() && !staged {
                p.hline(name_at.x_range(), name_at.bottom(), Stroke::new(1.5, INK));
            }
            let r = r.on_hover_cursor(if staged { CursorIcon::Default } else { CursorIcon::PointingHand }).on_hover_ui(|ui| {
                if !staged {
                    ui.label(strong("Cliquez pour modifier la classe"));
                }
                let mut from: BTreeMap<&str, usize> = BTreeMap::new();
                mine.iter().for_each(|s| *from.entry(&s.origin).or_default() += 1);
                for (o, n) in from {
                    ui.label(format!("{} : {n}", if o.is_empty() { "Origine non renseignée".into() } else { format!("Venant de {o}") }));
                }
            });
            if r.clicked() && !staged {
                acts.push(Act::Open(Dialog::Class { id: Some(c.id), name: c.name.clone(), capacity: c.capacity }));
            }
            let what: Vec<_> = if self.hide_tags { vec![] } else { remarks(level, c.id, alerts, tags) };
            // Une pastille ne se coupe jamais : si le texte ne tient pas, on dit moins, mais en entier.
            let wide = |t: &str| p.layout_no_wrap(t.to_owned(), bold(13.0), INK).size().x + 18.5;
            let room = right - free;
            let more = if what.len() > 1 { wide(&format!("+{}", what.len() - 1)) + 5.0 } else { 0.0 };
            if let Some(w) = &warning {
                let w = shortest(&[w, w.split(" de ").next().unwrap_or(w).split(" avec ").next().unwrap_or(w), "!"], room, wide);
                self.pill(ui, right, rect.top() + 13.0, room, w, ALERT, Color32::WHITE, ("lien", c.id));
            } else if let Some(first) = what.first().filter(|f| wide(&f.0) + more > room) {
                let n = what.len();
                let texts = [format!("{n} points à regarder"), format!("{n} points"), n.to_string()];
                let texts = if n > 1 { texts } else { ["1 point à regarder".into(), "1 point".into(), "1".into()] };
                let r = self.pill(ui, right, rect.top() + 13.0, room, shortest(&texts.each_ref().map(String::as_str), room, wide), ALERT, Color32::WHITE, ("alerte", c.id));
                if n == 1 && r.hovered() {
                    self.hover_tag = first.2;
                }
                r.on_hover_ui(|ui| what.iter().for_each(|w| drop(ui.label(&w.1))));
            } else if let Some(first) = what.first() {
                let mut x = right;
                if what.len() > 1 {
                    let r = self.pill(ui, x, rect.top() + 13.0, 60.0, &format!("+{}", what.len() - 1), ALERT, Color32::WHITE, ("plus", c.id));
                    x = r.rect.left() - 5.0;
                    r.on_hover_ui(|ui| what.iter().for_each(|w| drop(ui.label(&w.1))));
                }
                let r = self.pill(ui, x, rect.top() + 13.0, x - free, &first.0, ALERT, Color32::WHITE, ("alerte", c.id));
                if r.hovered() {
                    self.hover_tag = first.2;
                }
                r.on_hover_text(&first.1);
            } else if !self.hide_tags && !mine.is_empty() && room > wide("Équilibrée") && level.students.iter().all(|s| place.contains_key(&s.id)) {
                // Tant qu'il reste des élèves à placer, l'absence d'alerte ne prouve rien.
                self.pill(ui, right, rect.top() + 13.0, right - free, "Équilibrée", Color32::from_white_alpha(190), GOOD, ("ok", c.id));
            }
            if bar {
                self.grade_bar(ui, Rect::from_min_max(pos2(right - (rect.width() - 32.0).min(230.0), rect.top() + 42.0), pos2(right, rect.top() + 64.0)), c.id, &stats[&c.id]);
            }
        }

        let inner = Rect::from_min_max(rect.min + vec2(14.0, if bar { 72.0 } else { 50.0 }), rect.max - vec2(9.0, 12.0));
        let mut ui = ui.new_child(UiBuilder::new().id_salt(("col", cid)).max_rect(inner));
        let ui = &mut ui;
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
            return;
        }
        if mine.is_empty() {
            ui.label(muted(if class.is_some() { "Glissez des élèves ici." } else { "Tous les élèves sont placés." }));
        }

        // Les classes gardent leur disposition et estompent le reste ; la réserve, elle, se resserre.
        let q = norm(&self.search);
        let found = |s: &Student| {
            (q.is_empty() || norm(&s.name()).contains(&q) || norm(&format!("{} {}", s.first, s.last)).contains(&q)) && self.filter.iter().all(|t| s.tags.contains(t))
        };
        let shown: Vec<(&Student, bool)> = mine.iter().map(|s| (*s, found(s))).filter(|s| class.is_some() || s.1).collect();
        let mark = |f: fn(&Alert) -> Vec<Id>| -> BTreeSet<Id> { alerts.iter().flat_map(f).collect() };
        let broken = mark(|a| if let Alert::Link(l) = a { vec![l.a, l.b] } else { vec![] });
        let alone = mark(|a| if let Alert::Alone { student, .. } = a { vec![*student] } else { vec![] });
        let order: Vec<Id> = shown.iter().map(|s| s.0.id).collect();
        let area = inner.size() - vec2(5.0, 0.0);
        let f = if self.rows {
            let cols = (area.x / 190.0).floor().max(1.0);
            Fit { cols: cols as usize, size: vec2((area.x + SPACE) / cols - SPACE, 42.0), last: true }
        } else if let Some(c) = class {
            fit(area, mine.len().max(c.capacity))
        } else {
            let cols = ((area.x + SPACE) / 71.0).floor().max(1.0);
            let w = ((area.x + SPACE) / cols - SPACE).min(84.0);
            Fit { cols: cols as usize, size: vec2(w, w * 0.8 + 30.0), last: true }
        };
        let step = f.size + vec2(SPACE, SPACE);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(vec2(area.x, (shown.len().div_ceil(f.cols) as f32 * step.y - SPACE).max(0.0)), Sense::hover());
            // Marge pour l'anneau de sélection et les ombres.
            ui.set_clip_rect(ui.clip_rect().expand(4.0));
            for (i, (s, found)) in shown.iter().enumerate() {
                let to = Rect::from_min_size(area.min + vec2((i % f.cols) as f32 * step.x, (i / f.cols) as f32 * step.y), f.size);
                let (at, air) = self.glide(&ctx, s.id, cid, to, area.min, i);
                if air || ui.is_rect_visible(to) || ui.is_rect_visible(at) {
                    let marks = (broken.contains(&s.id), alone.contains(&s.id));
                    self.card(ui, to, at, air, s, level, tags, f.last, *found, marks, hover, &order, acts);
                }
            }
        });
    }

    /// Fait avancer une carte vers sa place ; renvoie où la dessiner, et si elle vole.
    fn glide(&mut self, ctx: &egui::Context, id: Id, pane: Option<Id>, to: Rect, home: Pos2, rank: usize) -> (Rect, bool) {
        let rel = [to.left() - home.x, to.top() - home.y, to.width(), to.height()];
        let (wave, calm) = (self.wave, self.calm);
        let g = self.glides.entry(id).or_insert(Glide { pane, home, at: rel, speed: [0.0; 4], wait: 0.0, air: false });
        if g.pane != pane {
            g.at[0] += g.home.x - home.x;
            g.at[1] += g.home.y - home.y;
            g.pane = pane;
            g.air = true;
            g.wait = if wave { rank.min(30) as f32 * 0.014 } else { 0.0 };
        }
        g.home = home;
        if calm {
            (g.at, g.speed, g.air) = (rel, [0.0; 4], false);
        } else if g.at != rel {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            if g.wait > 0.0 {
                g.wait -= dt;
            } else if spring(&mut g.at, &mut g.speed, rel, dt) {
                g.air = false;
            }
            ctx.request_repaint();
        } else {
            g.air = false;
        }
        (Rect::from_min_size(home + vec2(g.at[0], g.at[1]), vec2(g.at[2], g.at[3])), g.air)
    }

    /// Pastille alignée à droite sur `x`.
    #[allow(clippy::too_many_arguments)]
    fn pill(&self, ui: &Ui, x: f32, y: f32, max: f32, text: &str, fill: Color32, ink: Color32, id: (&str, Id)) -> egui::Response {
        let g = line(ui.painter(), text, bold(13.0), ink, max - 18.0);
        let r = Rect::from_min_size(pos2(x - g.size().x - 18.0, y), vec2(g.size().x + 18.0, 22.0));
        ui.painter().rect_filled(r, 11.0, fill);
        ui.painter().galley(pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0), g, ink);
        ui.interact(r, EId::unique(id), Sense::hover())
    }

    /// Répartition des quatre paliers, du plus fragile au plus solide.
    fn grade_bar(&mut self, ui: &Ui, r: Rect, class: Id, st: &Stats) {
        let total: usize = st.grades.iter().sum();
        if total == 0 {
            return;
        }
        let mut x = r.left();
        for (i, n) in st.grades.iter().enumerate() {
            let part = ui.ctx().animate_value_with_time(EId::unique(("part", class, i)), *n as f32 / total as f32, self.time(0.45));
            let b = Rect::from_min_size(pos2(x, r.top()), vec2((part * r.width() - 3.0).max(0.0), r.height()));
            x += part * r.width();
            if b.width() < 1.0 {
                continue;
            }
            let (fill, ink) = RAMP[i];
            ui.painter().rect(b, 6.0, fill, Stroke::new(1.0, tint(60)), StrokeKind::Inside);
            if b.width() > 13.0 {
                ui.painter().text(b.center(), Align2::CENTER_CENTER, n, bold(13.0), ink);
            }
            let resp = ui.interact(b, EId::unique(("palier", class, i)), Sense::hover());
            if resp.hovered() {
                self.hover_tag = Some(Focus::Grade(i as u8 + 1));
            }
            resp.on_hover_text(format!("Maîtrise {} : {n}", GRADES[i].to_lowercase()));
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
    pub fn portrait(&mut self, p: &Painter, r: Rect, s: &Student, round: CornerRadius) {
        if let Some(t) = self.texture(p.ctx(), s) {
            // Photo au format 3:4 : on garde le haut, où se trouve le visage.
            let shown = (r.height() / r.width() * 0.75).min(1.0);
            let top = (1.0 - shown) * 0.25;
            let uv = Rect::from_min_max(pos2(0.0, top), pos2(1.0, top + shown));
            p.add(egui::epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(t, uv));
        } else {
            let hue = s.name().bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
            let c: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.2, 0.9, 1.0).into();
            p.rect_filled(r, round, c);
            let ini: String = [&s.first, &s.last].iter().filter_map(|n| n.chars().next()).collect();
            p.text(r.center(), Align2::CENTER_CENTER, ini, bold(r.height().min(r.width()) * 0.42), INK.gamma_multiply(0.8));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn card(&mut self, ui: &mut Ui, to: Rect, r: Rect, air: bool, s: &Student, level: &Level, all_tags: &[Tag], last: bool, found: bool, (broken, alone): (bool, bool), hover: Option<Focus>, order: &[Id], acts: &mut Vec<Act>) {
        let resp = ui.interact(to, EId::unique(("eleve", s.id)), Sense::click_and_drag());
        let group = || if self.sel.contains(&s.id) { self.sel.iter().copied().collect() } else { vec![s.id] };
        // Sur une machine lente, l'appui et un grand mouvement peuvent tomber dans la même image :
        // egui désigne alors la carte survolée, pas celle sur laquelle on a appuyé. Mieux vaut
        // ignorer ce geste que déplacer un autre élève.
        if ui.input(|i| i.pointer.press_origin()).is_none_or(|p| to.contains(p)) {
            resp.dnd_set_drag_payload(Dragged(group()));
        }
        let staged = self.stage.is_some();
        if resp.double_clicked() && !staged {
            acts.push(Act::Open(Dialog::Student { draft: Box::new(s.clone()), new_tag: String::new() }));
        } else if resp.clicked() {
            acts.push(Act::Click(s.id, order.to_vec()));
        }
        resp.context_menu(|ui| {
            let ids = group();
            if ids.len() == 1 && !staged && ui.button("Ouvrir la fiche").clicked() {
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
            if !staged {
                ui.separator();
                if ui.button("Supprimer du niveau…").clicked() {
                    acts.push(Act::Remove(ids));
                }
            }
        });

        let show = !self.hide_tags;
        let (broken, alone) = (broken && show, alone && show);
        let selected = self.sel.contains(&s.id);
        let lock = level.scenario().locked.get(&s.id);
        let grade = s.grade.filter(|_| show);
        let doubt = s.doubt.filter(|_| show);
        let moving = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).is_some_and(|d| d.0.contains(&s.id));
        let dim = moving || !found || hover.is_some_and(|f| !f.shows(s, all_tags, alone));
        let strength = ui.ctx().animate_value_with_time(EId::unique(("force", s.id)), if dim { 0.2 } else { 1.0 }, self.time(0.15));
        let mut p = if air { ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, EId::unique("vol"))) } else { ui.painter().clone() };
        p.set_opacity(p.opacity() * strength);
        let tags: Vec<&Tag> = if show { all_tags.iter().filter(|t| s.tags.contains(&t.id)).collect() } else { vec![] };
        let shadow = |r: Rect, round: f32| {
            let blur = if air { 20 } else { 5 };
            p.add(egui::Shadow { offset: [0, blur as i8 / 3], blur, spread: 0, color: tint(if air { 90 } else { 60 }) }.as_shape(r, round));
        };

        if self.rows {
            shadow(r, 12.0);
            p.rect_filled(r, 12.0, if selected { ACCENT_SOFT } else { Color32::from_white_alpha(200) });
            let ph = Rect::from_min_size(r.min + vec2(4.0, 3.0), vec2(34.0, 36.0));
            self.portrait(&p, ph, s, CornerRadius::same(9));
            let x = ph.right() + 8.0;
            let w = r.right() - x - 8.0 - if lock.is_some() { 18.0 } else { 0.0 };
            let g = line(&p, &s.name(), bold(13.5), INK, w);
            p.galley(pos2(x, if tags.is_empty() { r.center().y - g.size().y / 2.0 } else { r.top() + 4.0 }), g, INK);
            let list: Vec<(String, Color32)> = tags.iter().map(|t| (t.name.clone(), rgb(t.color))).collect();
            chips(&p, &list, Rect::from_min_max(pos2(x, r.top() + 22.0), r.max - vec2(6.0, 3.0)));
            if lock.is_some() {
                padlock(&p, pos2(r.right() - 13.0, r.top() + 12.0));
            }
            if doubt.is_some() {
                question(&p, ph.left_bottom() + vec2(8.0, -7.0));
            }
            if selected || broken || resp.hovered() {
                let c = if selected { INK } else if broken { ALERT } else { ACCENT };
                p.rect_stroke(r, 12.0, Stroke::new(if resp.hovered() && !selected { 1.0 } else { 2.0 }, c), StrokeKind::Inside);
            }
        } else {
            let ph = Rect::from_min_size(r.min, vec2(r.width(), r.width() * 0.8));
            shadow(ph, 12.0);
            self.portrait(&p, ph, s, CornerRadius::same(12));
            let ring = if selected { Some((3.0, INK)) } else if broken { Some((2.5, ALERT)) } else { resp.hovered().then_some((1.5, INK)) };
            if let Some((w, c)) = ring {
                p.rect_stroke(ph, 12.0, Stroke::new(w, c), StrokeKind::Outside);
            }
            for (i, t) in tags.iter().take(5).enumerate() {
                let c = ph.right_bottom() - vec2(8.0 + i as f32 * 10.0, 8.0);
                p.circle(c, 4.5, rgb(t.color), Stroke::new(1.5, Color32::WHITE));
            }
            if lock.is_some() {
                let c = ph.left_top() + vec2(10.0, 11.0);
                p.rect_filled(Rect::from_center_size(c, vec2(17.0, 19.0)), 6.0, Color32::from_white_alpha(225));
                padlock(&p, c);
            }
            if doubt.is_some() {
                question(&p, ph.left_bottom() + vec2(10.0, -10.0));
            }
            let first = if last { s.first.clone() } else { short_name(s, &self.twins) };
            let font = bold(if last { 13.5 } else { 12.0 });
            let mut g = line(&p, if first.is_empty() { &s.last } else { &first }, font.clone(), INK, r.width() + 2.0);
            if !last && g.elided && first != s.first && !s.first.is_empty() {
                // Homonymes : on coupe le prénom, jamais l'initiale qui les distingue.
                let end = first.rsplit(' ').next().unwrap_or_default();
                for n in (1..s.first.chars().count()).rev() {
                    g = line(&p, &format!("{}… {end}", s.first.chars().take(n).collect::<String>()), font.clone(), INK, r.width() + 2.0);
                    if !g.elided {
                        break;
                    }
                }
            }
            p.galley(pos2(r.center().x - g.size().x / 2.0, ph.bottom() + 1.5), g, INK);
            if last && !s.first.is_empty() {
                let g = line(&p, &s.last, regular(12.0), MUTED, r.width() + 2.0);
                p.galley(pos2(r.center().x - g.size().x / 2.0, ph.bottom() + 16.0), g, MUTED);
            }
        }
        if broken || alone {
            let c = pos2(r.right() - 9.0, r.top() + 9.0);
            p.circle(c, 8.5, ALERT, Stroke::new(1.5, Color32::WHITE));
            p.text(c, Align2::CENTER_CENTER, "!", bold(13.0), Color32::WHITE);
        }
        if moving || air {
            return;
        }
        resp.on_hover_ui(|ui| {
            ui.label(strong(s.name()));
            if !s.origin.is_empty() {
                ui.label(muted(format!("Vient de {}", s.origin)));
            }
            if !show {
                return;
            }
            if !tags.is_empty() {
                ui.label(tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", "));
            }
            if let Some(g) = grade {
                ui.label(format!("Maîtrise {}", GRADES[g.clamp(1, 4) as usize - 1].to_lowercase()));
            }
            if let Some(d) = doubt {
                ui.label(d.label());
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

    fn inspector(&mut self, ui: &mut Ui, rect: Rect, level: &Level, tags: &[Tag], acts: &mut Vec<Act>) {
        glass::panel(ui.painter(), rect, 22.0, 0.0);
        ui.scope_builder(UiBuilder::new().id_salt("fiche").max_rect(rect.shrink2(vec2(16.0, 12.0))), |ui| {
            let out = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(rect.width() - 34.0);
                self.selection(ui, level, tags, acts);
                ui.min_rect().height()
            });
            // Hauteur utile, pour répartir la colonne à l'image suivante.
            if (out.inner - self.card_h).abs() > 0.5 {
                self.card_h = out.inner;
                ui.ctx().request_repaint();
            }
        });
    }

    fn selection(&mut self, ui: &mut Ui, level: &Level, tags: &[Tag], acts: &mut Vec<Act>) {
        let ids: Vec<Id> = self.sel.iter().copied().collect();
        let place = &level.scenario().placement;
        match ids[..] {
            [] => {
                ui.label(muted("Cliquez sur un élève pour ses tags et ses actions. Ctrl+clic pour en choisir plusieurs."));
                return;
            }
            [id] => {
                let Some(s) = level.student(id) else { return };
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(54.0, 62.0), Sense::hover());
                    self.portrait(&ui.painter().clone(), r, s, CornerRadius::same(14));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(RichText::new(s.name()).font(bold(17.0))).truncate());
                        let mut about = vec![];
                        if !s.origin.is_empty() {
                            about.push(format!("Vient de {}", s.origin));
                        }
                        about.extend(s.doubt.filter(|_| !self.hide_tags).map(|d| d.label().to_owned()));
                        if !about.is_empty() {
                            ui.label(muted(about.join(", ")));
                        }
                        if !self.hide_tags {
                            self.grades(ui, level, &ids);
                        }
                    });
                });
            }
            _ => {
                ui.label(RichText::new(format!("{} élèves choisis", ids.len())).font(bold(18.0)));
                let names: Vec<String> = ids.iter().filter_map(|i| Some(short_name(level.student(*i)?, &self.twins))).collect();
                ui.add(egui::Label::new(muted(names.join(", "))).truncate());
                if !self.hide_tags {
                    self.grades(ui, level, &ids);
                }
            }
        }
        if !self.hide_tags {
            self.quick_marks(ui, level, tags, &ids);
        }
        // Où sont-ils, où les mettre.
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        ui.spacing_mut().button_padding = vec2(9.0, 5.0);
        let targets: Vec<(Option<Id>, &str)> = level.classes.iter().map(|c| (Some(c.id), c.name.as_str())).chain([(None, "À placer")]).collect();
        ui.horizontal_wrapped(|ui| {
            for (c, name) in targets {
                let here = ids.iter().all(|i| place.get(i).copied() == c);
                let text = RichText::new(name).font(bold(14.0)).color(if here { Color32::WHITE } else { INK });
                let b = egui::Button::new(text).min_size(vec2(44.0, 30.0));
                let r = ui.add(if here { b.fill(INK) } else { b });
                if r.hovered() && !here {
                    self.aim = Some((ids.clone(), c));
                    if let Some(e) = self.effect(level, tags) {
                        // Au-dessus du bouton : le tableau, dessous, montre le même effet.
                        let mut tip = egui::Tooltip::for_enabled(&r);
                        tip.popup = tip.popup.align(egui::RectAlign::TOP).align_alternatives(&[egui::RectAlign::LEFT]);
                        tip.show(|ui| {
                            ui.label(strong(e.head));
                            for (tone, text) in e.lines {
                                ui.colored_label(ink(tone), text);
                            }
                        });
                    }
                }
                if r.clicked() && !here {
                    acts.push(Act::Move(ids.clone(), c));
                }
            }
            if let [id] = ids[..]
                && ui.button("Fiche").clicked()
                && let Some(s) = level.student(id)
            {
                self.dialog = Some(Dialog::Student { draft: Box::new(s.clone()), new_tag: String::new() });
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
                ui.menu_button("Présence", |ui| {
                    for (n, d) in [("Certaine", None), (Doubt::MayLeave.label(), Some(Doubt::MayLeave)), (Doubt::MayCome.label(), Some(Doubt::MayCome))] {
                        let on = ids.iter().filter_map(|i| level.student(*i)).all(|s| s.doubt == d);
                        if ui.selectable_label(on, n).clicked() {
                            self.edit_level(|l| l.students.iter_mut().filter(|s| ids.contains(&s.id)).for_each(|s| s.doubt = d));
                        }
                    }
                    ui.separator();
                    if ui.button("Départ confirmé : supprimer…").clicked() {
                        acts.push(Act::Remove(ids.clone()));
                    }
                });
            }
            if ids.len() > 1 {
                for (n, kind) in [("À séparer", LinkKind::Separate), ("À garder ensemble", LinkKind::Together)] {
                    if ui.button(n).clicked() {
                        self.dialog = Some(Dialog::Link { ids: ids.clone(), kind, reason: String::new() });
                    }
                }
            }
            if ids.iter().any(|i| level.scenario().locked.contains_key(i)) {
                if ui.button("Déverrouiller").clicked() {
                    self.edit_level(|l| l.unlock(&ids));
                }
            } else if ids.iter().any(|i| place.contains_key(i)) && ui.button("Verrouiller").on_hover_text("Décision prise : ces élèves ne bougent plus").clicked() {
                self.dialog = Some(Dialog::Lock { ids: ids.clone(), reason: String::new() });
            }
            if ids.len() > 1 && ui.button("Désélectionner").on_hover_text("Échap").clicked() {
                self.sel.clear();
            }
        });
    }

    /// Tags à portée de clic, pour un ou plusieurs élèves.
    fn quick_marks(&mut self, ui: &mut Ui, level: &Level, tags: &[Tag], ids: &[Id]) {
        let chosen: Vec<&Student> = ids.iter().filter_map(|i| level.student(*i)).collect();
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.spacing_mut().button_padding = vec2(9.0, 3.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.horizontal_wrapped(|ui| {
            for t in tags {
                let all = chosen.iter().all(|s| s.tags.contains(&t.id));
                let some = chosen.iter().any(|s| s.tags.contains(&t.id));
                let text = RichText::new(&t.name).font(bold(13.0)).color(if all { on(rgb(t.color)) } else { INK });
                let b = egui::Button::new(text).fill(if all { rgb(t.color) } else { Color32::from_white_alpha(170) }).stroke(Stroke::new(if some { 2.5 } else { 1.5 }, rgb(t.color)));
                let hint = if all { "Retirer ce tag" } else if some { "Déjà mis à une partie des élèves choisis : le mettre à tous" } else { "Mettre ce tag" };
                if ui.add(b).on_hover_text(hint).clicked() {
                    self.edit_level(|l| {
                        for s in l.students.iter_mut().filter(|s| ids.contains(&s.id)) {
                            if all { s.tags.remove(&t.id) } else { s.tags.insert(t.id) };
                        }
                    });
                }
            }
            if tags.is_empty() && ui.button(RichText::new("Créer des tags").font(bold(13.0))).clicked() {
                self.dialog = Some(Dialog::Tags(tags.to_vec(), String::new()));
            }
        });
        ui.add_space(2.0);
    }

    fn grades(&mut self, ui: &mut Ui, level: &Level, ids: &[Id]) {
        let chosen: Vec<&Student> = ids.iter().filter_map(|i| level.student(*i)).collect();
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.spacing_mut().button_padding = vec2(6.0, 3.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.horizontal(|ui| {
            ui.label("Maîtrise");
            for (i, name) in GRADES.iter().enumerate() {
                let g = i as u8 + 1;
                let all = chosen.iter().all(|s| s.grade == Some(g));
                let (fill, ink) = RAMP[i];
                let text = RichText::new(g.to_string()).font(bold(14.0)).color(if all { ink } else { INK });
                let b = egui::Button::new(text).min_size(vec2(32.0, 24.0)).fill(if all { fill } else { Color32::from_white_alpha(170) }).stroke(Stroke::new(1.5, fill));
                if ui.add(b).on_hover_text(format!("{name} (touche {g} ; 0 pour effacer)")).clicked() {
                    self.grade(if all { None } else { Some(g) });
                }
            }
        });
    }

    /// Même critère sur une ligne : on compare les classes d'un regard horizontal.
    /// Avec `next`, montre les effectifs tels qu'ils seraient après le déplacement visé.
    fn table(&mut self, ui: &mut Ui, level: &Level, rows: &[Row], next: Option<&[Row]>, row_h: f32, hover: Option<Focus>) {
        let w = ui.available_width();
        let n = level.classes.len().max(1) as f32;
        let cell = ((w - 118.0) / n).clamp(20.0, 40.0);
        let first = w - cell * n;
        ui.spacing_mut().item_spacing.y = 0.0;
        // Préfixe commun retiré : « 3eA » devient « A ».
        let names: Vec<&str> = level.classes.iter().map(|c| c.name.strip_prefix(level.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(&c.name)).collect();
        let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
        let p = ui.painter().clone();
        p.text(r.left_center(), Align2::LEFT_CENTER, if next.is_some() { "Aperçu" } else { "Par classe" }, bold(14.0), INK);
        for (i, name) in names.iter().enumerate() {
            let g = line(&p, name, bold(14.0), INK, cell - 2.0);
            p.galley(pos2(r.left() + first + (i as f32 + 0.5) * cell - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, INK);
        }
        for (k, row) in rows.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(w, row_h), Sense::hover());
            let resp = ui.interact(r, EId::unique(("ligne", k)), Sense::hover());
            if row.focus.is_some() && (resp.hovered() || hover == row.focus) {
                p.rect_filled(r.expand2(vec2(6.0, 0.0)), 8.0, Color32::from_white_alpha(170));
            }
            if resp.hovered() {
                self.hover_tag = row.focus;
            }
            p.hline(r.x_range(), r.top(), Stroke::new(1.0, tint(34)));
            let mut x = r.left();
            if row.color != Color32::TRANSPARENT {
                p.circle(pos2(x + 5.0, r.center().y), 4.5, row.color, Stroke::new(1.0, tint(90)));
                x += 15.0;
            }
            let g = line(&p, &row.name, regular(14.0), INK, r.left() + first - x - 4.0);
            p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, INK);
            for (i, was) in row.cells.iter().enumerate() {
                let now: Cell = next.and_then(|n| n.get(k)).map_or(*was, |r| r.cells[i]);
                let c = pos2(r.left() + first + (i as f32 + 0.5) * cell, r.center().y);
                let b = Rect::from_center_size(c, vec2(cell.min(28.0) - 2.0, (row_h - 0.5).min(20.0)));
                let (tone, _) = preview::verdict(*was, now, row.focus);
                let changed = now.0 != was.0 || tone != Tone::Plain;
                // Une case qui change est cerclée ; le rouge et le vert disent dans quel sens.
                let fill = if now.1.is_some() { Some(ALERT) } else if changed { Some(if tone == Tone::Good { GOOD } else { Color32::WHITE }) } else { None };
                if let Some(f) = fill {
                    p.rect_filled(b, 8.0, f);
                }
                if changed {
                    p.rect_stroke(b, 8.0, Stroke::new(2.0, INK), StrokeKind::Outside);
                }
                let white = fill.is_some_and(|f| f != Color32::WHITE);
                let (font, ink) = (if fill.is_some() { bold(14.0) } else { regular(14.0) }, if white { Color32::WHITE } else { INK });
                p.text(c, Align2::CENTER_CENTER, now.0, font, ink);
            }
            let gaps: Vec<String> = level.classes.iter().zip(&row.cells).filter_map(|(c, x)| Some((c, x.1.filter(|g| *g != 0)?))).map(|(c, g)| format!("{} : environ {}", c.name, signed(g))).collect();
            resp.on_hover_text(if gaps.is_empty() { row.name.clone() } else { format!("{}, par rapport à une répartition égale\n{}", row.name, gaps.join("\n")) });
        }
    }

    /// Les cartes suivent le pointeur pendant le glissement.
    fn ghost(&mut self, ctx: &egui::Context, level: &Level, tags: &[Tag]) {
        let Some(d) = egui::DragAndDrop::payload::<Dragged>(ctx) else { return };
        let (Some(at), Some(s)) = (ctx.pointer_latest_pos(), d.0.first().and_then(|i| level.student(*i))) else { return };
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        // Au-dessus des pastilles de classe, la carte descend pour ne pas cacher sa cible.
        let at = if self.stage.is_some() && at.y < EDGE + 46.0 { pos2(at.x, EDGE + 90.0) } else { at };
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, EId::unique("fantome")));
        let grow = 0.85 + 0.15 * ctx.animate_bool_with_time(EId::unique(("prise", s.id)), true, self.time(0.2));
        let r = Rect::from_center_size(at, vec2(82.0, 66.0) * grow);
        p.add(egui::Shadow { offset: [0, 14], blur: 30, spread: 0, color: tint(130) }.as_shape(r, 14.0));
        for (i, id) in d.0.iter().enumerate().skip(1).take(2).collect::<Vec<_>>().into_iter().rev() {
            if let Some(o) = level.student(*id) {
                let r = r.translate(vec2(7.0, -6.0) * i as f32);
                self.portrait(&p, r, o, CornerRadius::same(14));
                p.rect_stroke(r, 14.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
            }
        }
        self.portrait(&p, r, s, CornerRadius::same(14));
        p.rect_stroke(r, 14.0, Stroke::new(2.5, Color32::WHITE), StrokeKind::Outside);
        let text = if d.0.len() > 1 { format!("{} élèves", d.0.len()) } else { short_name(s, &self.twins) };
        let Some(e) = self.effect(level, tags) else {
            let g = line(&p, &text, bold(14.0), Color32::WHITE, 160.0);
            let b = Rect::from_center_size(pos2(r.center().x, r.bottom() + 15.0), g.size() + vec2(18.0, 6.0));
            p.rect_filled(b, 12.0, INK);
            p.galley(b.center() - g.size() / 2.0, g, INK);
            return;
        };
        // L'effet du déplacement, là où se porte déjà le regard.
        let screen = ctx.content_rect().shrink(8.0);
        let most = (screen.width() - 40.0).min(330.0);
        let mut text = vec![line(&p, &format!("{text} vers {}", e.head), bold(15.0), INK, most)];
        text.extend(e.lines.iter().map(|(tone, t)| line(&p, t, if *tone == Tone::Plain { regular(13.5) } else { bold(13.5) }, ink(*tone), most - 14.0)));
        let w = text.iter().enumerate().map(|(i, g)| g.size().x + if i > 0 { 14.0 } else { 0.0 }).fold(0.0, f32::max) + 24.0;
        let h = text.iter().map(|g| g.size().y + 3.0).sum::<f32>() + 13.0;
        let y = if r.bottom() + 8.0 + h <= screen.bottom() { r.bottom() + 8.0 } else { r.top() - 14.0 - h };
        let x = (r.center().x - w / 2.0).clamp(screen.left(), (screen.right() - w).max(screen.left()));
        let b = Rect::from_min_size(pos2(x, y.max(screen.top())), vec2(w, h));
        p.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: tint(110) }.as_shape(b, 14.0));
        p.rect_filled(b, 14.0, Color32::from_white_alpha(248));
        let mut at = b.min + vec2(12.0, 8.0);
        for (i, g) in text.into_iter().enumerate() {
            let h = g.size().y;
            if i > 0 {
                p.circle_filled(at + vec2(4.0, h / 2.0), 3.5, ink(e.lines[i - 1].0));
            }
            p.galley(at + vec2(if i > 0 { 14.0 } else { 0.0 }, 0.0), g, INK);
            at.y += h + 3.0;
        }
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

fn ink(t: Tone) -> Color32 {
    match t {
        Tone::Bad => ALERT,
        Tone::Good => GOOD,
        Tone::Plain => INK,
    }
}

fn new_class(level: &Level) -> Dialog {
    Dialog::Class { id: None, name: format!("{}{}", level.name, class_letter(level.classes.len())), capacity: level.classes.last().map_or(28, |c| c.capacity) }
}

pub fn describe(level: &Level, l: &Link) -> String {
    let n = |id| level.student(id).map_or("?".into(), Student::name);
    let k = if l.kind == LinkKind::Separate { "À séparer" } else { "À garder ensemble" };
    let why = if l.reason.is_empty() { String::new() } else { format!(" ({})", l.reason) };
    format!("{k} : {} et {}{why}", n(l.a), n(l.b))
}

/// Le premier texte qui tient dans la place, sinon le plus court.
fn shortest<'a>(texts: &[&'a str], room: f32, wide: impl Fn(&str) -> f32) -> &'a str {
    texts.iter().find(|t| wide(t) <= room).or(texts.last()).copied().unwrap_or("")
}

/// Présence incertaine.
fn question(p: &egui::Painter, c: Pos2) {
    p.circle(c, 8.0, Color32::WHITE, Stroke::new(1.5, INK));
    p.text(c, Align2::CENTER_CENTER, "?", bold(12.5), INK);
}

fn padlock(p: &egui::Painter, c: Pos2) {
    p.circle_stroke(c - vec2(0.0, 2.0), 3.2, Stroke::new(1.6, INK));
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 2.5), vec2(10.0, 7.5)), 1.5, INK);
}

/// Étiquettes sur une ligne, puis « +n ».
fn chips(p: &Painter, tags: &[(String, Color32)], area: Rect) {
    let max = 1;
    let (h, mut x, mut row) = (16.0, area.left(), 0);
    for (i, (name, color)) in tags.iter().enumerate() {
        let left = tags.len() - i - 1;
        let g = line(p, name, regular(11.0), on(*color), area.width() - 12.0);
        let mut w = g.size().x + 12.0;
        if x > area.left() && x + w > area.right() {
            (row, x) = (row + 1, area.left());
        }
        // Garder la place du « +n » sur la dernière ligne.
        let more = left > 0 && row + 1 >= max;
        if row >= max || (more && x + w > area.right() - 22.0 && x > area.left()) {
            let (r, x) = if row >= max { (max - 1, area.right() - 18.0) } else { (row, x) };
            let at = pos2(x, area.top() + r as f32 * (h + 1.5));
            p.text(at + vec2(2.0, 1.0), Align2::LEFT_TOP, format!("+{}", left + 1), bold(11.0), MUTED);
            return;
        }
        let g = if more && w > area.width() - 22.0 {
            w = area.width() - 22.0;
            line(p, name, regular(11.0), on(*color), w - 12.0)
        } else {
            g
        };
        let r = Rect::from_min_size(pos2(x, area.top() + row as f32 * (h + 1.5)), vec2(w, h));
        p.rect_filled(r, 8.0, *color);
        p.galley(pos2(x + 6.0, r.center().y - g.size().y / 2.0), g, INK);
        x += w + 3.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vignettes_ajustees() {
        // Quatre classes de 28 sur l'écran de départ : tout tient, sans défilement.
        let area = vec2(455.0, 280.0);
        let f = fit(area, 28);
        assert!(28usize.div_ceil(f.cols) as f32 * (f.size.y + SPACE) - SPACE <= area.y, "{f:?}");
        assert!(f.size.x >= 50.0);
        // Peu d'élèves : on montre aussi le nom.
        assert!(fit(area, 6).last);
        // Jamais plus large que la place, même absurde.
        for (w, h, n) in [(40.0, 20.0, 30), (200.0, 100.0, 60), (900.0, 700.0, 1)] {
            let f = fit(vec2(w, h), n);
            assert!(f.cols >= 1 && f.cols as f32 * (f.size.x + SPACE) - SPACE <= w + 0.1, "{f:?}");
        }
    }

    #[test]
    fn une_pastille_n_est_jamais_coupee() {
        let wide = |t: &str| t.chars().count() as f32 * 7.0 + 18.0;
        let texts = ["12 points à regarder", "12 points", "12"];
        let fits: Vec<&str> = [200.0, 100.0, 40.0, 5.0].map(|r| shortest(&texts, r, wide)).into();
        assert_eq!(fits, ["12 points à regarder", "12 points", "12", "12"]);
    }

    #[test]
    fn le_ressort_arrive_a_toute_cadence() {
        for dt in [0.004, 0.0167, 0.05] {
            let (mut at, mut speed, to) = ([0.0, 0.0, 60.0, 60.0], [0.0; 4], [900.0, -400.0, 80.0, 90.0]);
            let mut t = 0.0;
            while !spring(&mut at, &mut speed, to, dt) {
                t += dt;
                assert!(t < 1.2, "trop lent à {dt}");
                assert!(at[0] < 900.0 * 1.12, "rebond trop fort");
            }
            assert_eq!(at, to);
        }
    }
}
