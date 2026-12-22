//! Mode présentation : une ou deux classes en grand, pour un écran projeté.
use super::board::{Act, Dragged, EDGE, GAP, fit};
use super::theme::*;
use super::{Doc, glass};
use crate::model::*;
use eframe::egui::{self, Align2, CornerRadius, Key, Rect, RichText, Sense, Ui, UiBuilder, Vec2, ViewportCommand, pos2, vec2};
use std::collections::BTreeMap;

const BAR: f32 = 46.0;

/// Ce qui est à l'écran, et ce qu'il faudra rétablir en quittant.
pub struct Stage {
    /// Rangs des classes montrées, une ou deux ; le rang suivant la dernière est « À placer ».
    shown: Vec<usize>,
    /// Côté changé en dernier : c'est l'autre qui cédera sa place.
    last: usize,
    rows: bool,
    zoom: f32,
}

/// Le plus fort grossissement qui montre encore toute une classe, noms de famille compris.
/// `screen` est la taille de l'écran sans grossissement.
fn best_zoom(screen: Vec2, students: usize, panes: usize) -> f32 {
    let fits = |z: f32| {
        let s = screen / z;
        let pane = vec2((s.x - 2.0 * EDGE + GAP) / panes as f32 - GAP, s.y - 2.0 * EDGE - BAR - GAP);
        let area = pane - vec2(28.0, 84.0);
        let f = fit(area, students);
        f.last && f.size.x >= 64.0 && students.div_ceil(f.cols) as f32 * (f.size.y + 5.0) - 5.0 <= area.y && s.x >= 640.0
    };
    (0..=40).rev().map(|i| 1.0 + i as f32 * 0.05).find(|z| fits(*z)).unwrap_or(1.0)
}

/// Classes montrées après un pas en avant ou en arrière.
fn step(shown: &[usize], count: usize, forward: bool) -> Vec<usize> {
    let n = shown.len().min(count);
    let last = count - n;
    let first = shown.iter().min().copied().unwrap_or(0).min(last);
    let first = if forward { (first + n).min(last) } else { first.saturating_sub(n) };
    (first..first + n).collect()
}

impl Doc {
    pub fn start_stage(&mut self, ctx: &egui::Context) {
        let n = self.lv().map_or(0, |l| l.classes.len());
        if n == 0 || self.stage.is_some() {
            return;
        }
        self.stage = Some(Stage { shown: (0..n.min(2)).collect(), last: 0, rows: self.rows, zoom: ctx.zoom_factor() });
        self.rows = false;
        self.hide_tags = true;
        self.filter.clear();
        self.search.clear();
        self.sel.clear();
        self.glides.clear();
        self.notice = None;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
    }

    pub fn stop_stage(&mut self, ctx: &egui::Context) {
        let Some(s) = self.stage.take() else { return };
        self.rows = s.rows;
        self.sel.clear();
        self.glides.clear();
        ctx.set_zoom_factor(s.zoom);
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        if self.hide_tags {
            // L'écran est peut-être encore projeté.
            self.say("Les données restent masquées. « Afficher les données » les fait réapparaître.");
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn stage_view(&mut self, ui: &mut Ui, level: &Level, stats: &BTreeMap<Id, Stats>, alerts: &[Alert], tags: &[Tag], acts: &mut Vec<Act>) {
        let ctx = ui.ctx().clone();
        let n = level.classes.len();
        let Some(stage) = &mut self.stage else { return };
        if n == 0 {
            return self.stop_stage(&ctx);
        }
        // Les télécommandes de diaporama envoient Page suivante et Page précédente.
        let press = |keys: &[Key]| keys.iter().any(|k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, *k)));
        if self.dialog.is_none() {
            if press(&[Key::ArrowRight, Key::PageDown, Key::Space]) {
                stage.shown = step(&stage.shown, n, true);
            }
            if press(&[Key::ArrowLeft, Key::PageUp]) {
                stage.shown = step(&stage.shown, n, false);
            }
        }
        // Annuler peut avoir retiré une classe.
        stage.shown.iter_mut().for_each(|i| *i = (*i).min(n));
        stage.shown.dedup();
        let shown = stage.shown.clone();
        let most = level.classes.iter().map(|c| c.capacity.max(stats[&c.id].total)).max().unwrap_or(28);
        let now = ctx.zoom_factor();
        let zoom = best_zoom(ctx.content_rect().size() * now, most, shown.len());
        if (zoom - now).abs() > 0.01 {
            ctx.set_zoom_factor(zoom);
            self.glides.clear();
        }

        let all = ctx.content_rect().shrink(EDGE);
        self.stage_bar(ui, Rect::from_min_size(all.min, vec2(all.width(), BAR)), level, &shown, acts);
        let under = Rect::from_min_max(pos2(all.left(), all.top() + BAR + GAP), all.max);
        let w = (under.width() + GAP) / shown.len() as f32 - GAP;
        for (k, i) in shown.iter().enumerate() {
            let r = Rect::from_min_size(under.min + vec2(k as f32 * (w + GAP), 0.0), vec2(w, under.height()));
            self.pane(ui, r, level, level.classes.get(*i), stats, alerts, tags, None, acts);
        }
    }

    fn stage_bar(&mut self, ui: &mut Ui, r: Rect, level: &Level, shown: &[usize], acts: &mut Vec<Act>) {
        let ctx = ui.ctx().clone();
        glass::panel(ui.painter(), r, 23.0, 0.0);
        ui.scope_builder(UiBuilder::new().id_salt("présentation").max_rect(r.shrink2(vec2(8.0, 7.0))), |ui| {
            ui.spacing_mut().interact_size.y = 32.0;
            ui.spacing_mut().button_padding = vec2(11.0, 6.0);
            ui.spacing_mut().item_spacing.x = 5.0;
            let v = &mut ui.style_mut().visuals.widgets;
            for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
                w.corner_radius = CornerRadius::same(16);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(primary("Quitter")).on_hover_text("Échap").clicked() {
                    return self.stop_stage(&ctx);
                }
                if ui.button(if self.hide_tags { "Afficher les données" } else { "Masquer les données" }).clicked() {
                    self.toggle_hide();
                }
                let two = shown.len() == 2;
                if level.classes.len() > 1 && ui.button(if two { "Une classe" } else { "Deux classes" }).clicked() {
                    let first = shown[0].min(level.classes.len() - if two { 1 } else { 2 });
                    self.stage.as_mut().unwrap().shown = if two { vec![first] } else { vec![first, first + 1] };
                }
                if self.saver.as_ref().is_some_and(|s| s.error.is_some()) {
                    self.save_state(ui);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    egui::ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            self.stage_picks(ui, level, shown, acts);
                        });
                    });
                });
            });
        });
    }

    /// Niveau, scénario, puis une pastille par classe : on clique pour la montrer, on y dépose un élève.
    fn stage_picks(&mut self, ui: &mut Ui, level: &Level, shown: &[usize], acts: &mut Vec<Act>) {
        let ctx = ui.ctx().clone();
        let levels: Vec<String> = self.h.get().levels.iter().map(|l| l.name.clone()).collect();
        if levels.len() > 1 {
            ui.menu_button(RichText::new(&level.name).font(bold(16.0)), |ui| {
                for (i, n) in levels.iter().enumerate() {
                    if ui.selectable_label(i == self.level, n).clicked() {
                        self.level = i;
                        self.sel.clear();
                        self.stage.as_mut().unwrap().shown = (0..shown.len()).collect();
                    }
                }
            });
        }
        if level.scenarios.len() > 1 {
            ui.menu_button(level.scenario().name.clone(), |ui| {
                for (i, s) in level.scenarios.iter().enumerate() {
                    if ui.selectable_label(i == level.active, &s.name).clicked() {
                        self.edit_level(|l| l.active = i);
                    }
                }
            });
        }
        let waiting = level.students.len() - level.scenario().placement.len();
        let names = level.classes.iter().map(|c| (Some(c.id), c.name.clone())).chain((waiting > 0 || shown.contains(&level.classes.len())).then(|| (None, format!("À placer ({waiting})"))));
        for (i, (class, name)) in names.enumerate() {
            let on = shown.contains(&i);
            let g = ui.painter().layout_no_wrap(name.clone(), bold(15.0), INK);
            let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 22.0).max(44.0), 32.0), Sense::click());
            let mut hot = false;
            if let Some(d) = egui::DragAndDrop::payload::<Dragged>(&ctx)
                && ctx.pointer_latest_pos().is_some_and(|p| r.contains(p))
            {
                hot = true;
                self.aim = Some((d.0.clone(), class));
                if ctx.input(|i| i.pointer.any_released()) {
                    acts.push(Act::Move(d.0.clone(), class));
                }
            }
            let (fill, ink) = if on { (INK, egui::Color32::WHITE) } else if hot || resp.hovered() { (egui::Color32::WHITE, INK) } else { (egui::Color32::from_white_alpha(150), INK) };
            ui.painter().rect_filled(r, 16.0, fill);
            if hot {
                ui.painter().rect_stroke(r, 16.0, egui::Stroke::new(2.0, INK), egui::StrokeKind::Inside);
            }
            ui.painter().text(r.center(), Align2::CENTER_CENTER, &name, bold(15.0), ink);
            let say = if on { format!("{name}, affichée") } else { format!("Afficher {name}") };
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, say.clone()));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                // À deux classes, une seule change : l'autre reste en place, « À placer » en priorité.
                let s = self.stage.as_mut().unwrap();
                let pool = s.shown.iter().position(|x| *x == level.classes.len());
                s.last = if s.shown.len() < 2 { 0 } else { 1 - pool.unwrap_or(s.last) };
                s.shown[s.last] = i;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grossissement_adapte_a_l_ecran() {
        for screen in [vec2(1920.0, 1080.0), vec2(1366.0, 768.0), vec2(1280.0, 800.0), vec2(1024.0, 768.0)] {
            for n in [20, 28, 32] {
                let (one, two) = (best_zoom(screen, n, 1), best_zoom(screen, n, 2));
                assert!(one >= two && two >= 1.0, "{screen:?} {n} : {one} {two}");
            }
        }
        // Projeté en 1920 × 1080, le prénom (13,5 pt) d'une classe de 28 dépasse 25 pixels.
        assert!(best_zoom(vec2(1920.0, 1080.0), 28, 1) * 13.5 > 25.0);
    }

    #[test]
    fn on_avance_sans_deborder() {
        assert_eq!(step(&[0, 1], 5, true), [2, 3]);
        assert_eq!(step(&[2, 3], 5, true), [3, 4]);
        assert_eq!(step(&[3, 4], 5, true), [3, 4]);
        assert_eq!(step(&[0, 1], 5, false), [0, 1]);
        assert_eq!(step(&[4], 5, false), [3]);
        assert_eq!(step(&[0, 1], 1, true), [0]);
        // Depuis « À placer », on revient à la dernière classe.
        assert_eq!(step(&[5], 5, true), [4]);
    }
}
