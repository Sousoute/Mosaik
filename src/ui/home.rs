use super::theme::*;
use super::{Jobs, Msg};
use crate::lock::{self, Holder, Lock};
use crate::model::Project;
use crate::store::Vault;
use eframe::egui::{self, Align2, Key, TextEdit, vec2};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Home {
    /// Fichier en attente de mot de passe ; vrai = à créer.
    ask: Option<(PathBuf, bool)>,
    pass: String,
    again: String,
    error: Option<String>,
    pub busy: bool,
    recent: Option<Option<PathBuf>>,
    focus: bool,
    /// Qui a déjà ce fichier ouvert, et quand on l'a vérifié.
    held: Option<Holder>,
    looked: Option<f64>,
}

fn recent_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(base.join("mosaik/dernier-fichier"))
}

/// Réglages gardés d'une fois sur l'autre : la présence du fichier vaut « oui ».
pub const CALM: &str = "animations-reduites";
pub const GUIDE: &str = "guide-vu";

pub fn flag(name: &str) -> bool {
    recent_file().is_some_and(|f| f.with_file_name(name).exists())
}

pub fn set_flag(name: &str, on: bool) {
    if let Some(f) = recent_file().map(|f| f.with_file_name(name)) {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = if on { std::fs::write(f, "") } else { std::fs::remove_file(f) };
    }
}

pub fn remember(p: &Path) {
    if let Some(f) = recent_file() {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let p = std::path::absolute(p).unwrap_or(p.into());
        let _ = std::fs::write(f, p.to_string_lossy().as_bytes());
    }
}

impl Home {
    pub fn ask_open(&mut self, p: PathBuf) {
        *self = Self { ask: Some((p, false)), focus: true, ..Default::default() };
    }

    pub fn ask_new(&mut self, mut p: PathBuf) {
        self.busy = false;
        if p.extension().is_none_or(|e| e != "repart") {
            p.as_mut_os_string().push(".repart");
            // Le sélecteur de fichiers n'a pas pu demander confirmation pour ce nom complété.
            if p.exists() {
                return self.fail(format!("{} existe déjà. Choisissez un autre nom.", p.display()));
            }
        }
        *self = Self { ask: Some((p, true)), focus: true, ..Default::default() };
    }

    pub fn fail(&mut self, e: String) {
        self.busy = false;
        self.error = Some(e);
        self.focus = true;
    }

    /// Si l'utilisateur demande l'exemple fictif : avec le guide ou non.
    pub fn show(&mut self, ui: &mut egui::Ui, jobs: &Jobs) -> Option<bool> {
        let mut demo = None;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::Area::new(egui::Id::unique("accueil")).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                let size: Option<egui::Rect> = ui.data(|d| d.get_temp(egui::Id::unique("accueil-cadre")));
                if let Some(r) = size {
                    super::glass::panel(ui.painter(), r, 28.0, 0.25);
                }
                let r = egui::Frame::new().inner_margin(36).show(ui, |ui| {
                    ui.set_width(430.0);
                    ui.label(egui::RichText::new("Mosaïk").font(bold(32.0)));
                    ui.label("Composer les classes, élève par élève");
                    if self.ask.is_some() { self.password(ui, jobs) } else { demo = self.choices(ui, jobs) }
                    if let Some(e) = &self.error {
                        ui.colored_label(ALERT, e);
                    }
                });
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("accueil-cadre"), r.response.rect));
                if size != Some(r.response.rect) {
                    ui.ctx().request_repaint();
                }
            });
        });
        demo
    }

    fn choices(&mut self, ui: &mut egui::Ui, jobs: &Jobs) -> Option<bool> {
        ui.label(muted(concat!("Version ", env!("CARGO_PKG_VERSION"), ". Tout reste sur cet ordinateur, dans un fichier chiffré.")));
        ui.add_space(12.0);
        let wide = vec2(ui.available_width(), 42.0);
        let recent = self.recent.get_or_insert_with(|| {
            let p = PathBuf::from(std::fs::read_to_string(recent_file()?).ok()?);
            p.exists().then_some(p)
        });
        if let Some(p) = recent.clone() {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if ui.add_sized(wide, primary(&format!("Reprendre « {name} »"))).clicked() {
                self.ask_open(p);
                return None;
            }
        }
        // Au tout premier lancement, le guide passe devant.
        let first = recent.is_none() && !flag(GUIDE);
        if first && ui.add_sized(wide, primary("Découvrir Mosaïk pas à pas")).clicked() {
            return Some(true);
        }
        let filter = ("Classes (.repart)", &["repart"]);
        ui.add_enabled_ui(!self.busy, |ui| {
            if ui.add_sized(wide, egui::Button::new("Créer un fichier…")).clicked() {
                self.busy = true;
                jobs.run(move || {
                    let d = rfd::FileDialog::new().add_filter(filter.0, filter.1).set_file_name("classes.repart");
                    d.save_file().map_or(Msg::Cancelled(false), Msg::NewPath)
                });
            }
            if ui.add_sized(wide, egui::Button::new("Ouvrir un fichier…")).clicked() {
                self.busy = true;
                jobs.run(move || {
                    let d = rfd::FileDialog::new().add_filter(filter.0, filter.1);
                    d.pick_file().map_or(Msg::Cancelled(false), Msg::OpenPath)
                });
            }
        });
        ui.add_space(6.0);
        let mut demo = None;
        ui.horizontal(|ui| {
            if ui.link("Essayer avec des élèves fictifs").clicked() {
                demo = Some(false);
            }
            if !first {
                ui.add_space(10.0);
                if ui.link("Suivre le guide").clicked() {
                    demo = Some(true);
                }
            }
        });
        demo
    }

    fn password(&mut self, ui: &mut egui::Ui, jobs: &Jobs) {
        let (path, new) = self.ask.clone().unwrap();
        ui.label(muted(path.display().to_string()));
        if !new {
            let now = ui.input(|i| i.time);
            if self.looked.is_none_or(|t| now - t > 3.0) {
                (self.held, self.looked) = (lock::holder(&path), Some(now));
            }
            if let Some(h) = &self.held {
                ui.add_space(6.0);
                ui.colored_label(ALERT, format!("Déjà ouvert {}.", h.describe()));
                ui.label("Attendez sa fermeture : à deux, une seule des versions pourra être enregistrée dans ce fichier.");
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
            }
        }
        ui.add_space(12.0);
        ui.label(if new { "Choisissez un mot de passe (8 caractères au moins)" } else { "Mot de passe" });
        let w = ui.available_width();
        let first = ui.add(TextEdit::singleline(&mut self.pass).password(true).desired_width(w));
        if std::mem::take(&mut self.focus) {
            first.request_focus();
        }
        let mut enter = first.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut ok = !self.pass.is_empty();
        if new {
            ui.label("Une seconde fois");
            let r = ui.add(TextEdit::singleline(&mut self.again).password(true).desired_width(w));
            enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ok = self.pass.chars().count() >= 8 && self.pass == self.again;
            if !self.again.is_empty() && self.pass != self.again {
                ui.colored_label(ALERT, "Les deux mots de passe diffèrent.");
            }
            ui.label("Notez-le en lieu sûr : sans lui, personne ne pourra rouvrir le fichier.");
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let go = ui.add_enabled(ok && !self.busy, primary(if new { "Créer" } else if self.held.is_some() { "Ouvrir quand même" } else { "Ouvrir" })).clicked();
            if ui.button("Retour").clicked() {
                *self = Self::default();
                return;
            }
            if (go || enter) && ok && !self.busy {
                self.busy = true;
                self.error = None;
                let pass = std::mem::take(&mut self.pass);
                let ctx = jobs.ctx.clone();
                self.again.clear();
                jobs.run(move || {
                    let r = if new {
                        Vault::create(&path, &pass).and_then(|mut v| {
                            let p = Project::default();
                            v.save(&p).map(|_| (v, p))
                        })
                    } else {
                        Vault::open(&path, &pass)
                    };
                    Msg::Opened(r.map_err(|e| e.to_string()).map(|(v, p)| {
                        let lock = Lock::take(&path, move || ctx.request_repaint());
                        (v, p, lock)
                    }))
                });
            }
            if self.busy {
                ui.spinner();
            }
        });
    }
}
