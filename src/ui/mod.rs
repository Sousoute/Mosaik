mod board;
mod dialogs;
mod glass;
mod home;
mod preview;
mod quick;
mod splash;
mod stage;
mod theme;
mod tour;

use crate::history::History;
use crate::lock::Lock;
use crate::model::*;
use crate::photos::{self, Loaded};
use crate::saver::Saver;
use crate::store::Vault;
use crate::trombi::{self, Entry};
use crate::{demo, export, import, print, propose};
use dialogs::Dialog;
use eframe::egui::{self, Key, Modifiers};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Résultats des tâches lancées hors du fil d'affichage.
enum Msg {
    NewPath(PathBuf),
    OpenPath(PathBuf),
    Opened(Result<(Vault, Project, Lock), String>),
    List(Result<String, String>),
    /// Élèves lus, et fichiers en échec.
    Trombi(Vec<Entry>, Vec<String>),
    Proposals(Vec<Scenario>),
    Photos(Loaded),
    OnePhoto(Id, Result<Arc<serde_bytes::ByteBuf>, String>),
    CopyPath(PathBuf),
    Exported(Result<PathBuf, String>),
    Printed(Result<PathBuf, String>),
    /// Vrai : la fenêtre de choix n'a manifestement pas pu s'ouvrir.
    Cancelled(bool),
}

const NO_PICKER: &str = "Aucune fenêtre de choix de fichier n'a pu s'ouvrir. Installez le paquet « zenity », ou glissez le fichier sur cette fenêtre.";

#[derive(Clone)]
struct Jobs {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Jobs {
    fn run(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let me = self.clone();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let m = match f() {
                // Personne n'annule en moins d'un quart de seconde.
                Msg::Cancelled(_) => Msg::Cancelled(start.elapsed().as_millis() < 250),
                m => m,
            };
            let _ = me.tx.send(m);
            me.ctx.request_repaint();
        });
    }
}

pub struct App {
    home: home::Home,
    doc: Option<Doc>,
    jobs: Jobs,
    rx: Receiver<Msg>,
    splash: Option<splash::Splash>,
}

pub struct Doc {
    h: History,
    /// Absent pour l'exemple fictif.
    saver: Option<Saver>,
    /// Signale aux autres postes que le fichier est ouvert.
    lock: Option<Lock>,
    tour: Option<tour::Tour>,
    level: usize,
    sel: BTreeSet<Id>,
    anchor: Option<Id>,
    search: String,
    filter: BTreeSet<Id>,
    hide_tags: bool,
    /// Tableau montré sans les élèves dont la présence est incertaine.
    without: bool,
    /// Scénario comparé à celui qui est affiché.
    versus: usize,
    rows: bool,
    side: f32,
    /// Hauteur de la fiche à l'image précédente.
    card_h: f32,
    /// Déplacement visé en ce moment : élèves, classe d'arrivée.
    aim: Option<(Vec<Id>, Option<Id>)>,
    stage: Option<stage::Stage>,
    calm: bool,
    twins: BTreeSet<Id>,
    glides: HashMap<Id, board::Glide>,
    /// Niveau et scénario affichés à l'image précédente.
    shown: (usize, usize),
    wave: bool,
    /// Apparition du dialogue ouvert, de 0 à 1.
    fade: f32,
    hover_tag: Option<board::Focus>,
    dialog: Option<Dialog>,
    notice: Option<(String, bool)>,
    busy: bool,
    leaving: bool,
    textures: HashMap<Id, (Arc<serde_bytes::ByteBuf>, egui::TextureHandle)>,
    jobs: Jobs,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, arg: Option<PathBuf>) -> Self {
        theme::install(&cc.egui_ctx);
        let (tx, rx) = channel();
        let mut home = home::Home::default();
        if let Some(p) = arg {
            if p.exists() { home.ask_open(p) } else { home.ask_new(p) }
        }
        let splash = if home::flag(home::CALM) { None } else { splash::Splash::new(&cc.egui_ctx) };
        Self { home, doc: None, jobs: Jobs { tx, ctx: cc.egui_ctx.clone() }, rx, splash }
    }

    /// Sans fichier : l'exemple fictif, avec ou sans guide.
    fn enter(&mut self, p: Project, file: Option<(Vault, Lock)>, guide: bool) {
        let ctx = self.jobs.ctx.clone();
        let (vault, lock) = file.unzip();
        let tour = guide.then(|| tour::Tour::new(&p));
        self.doc = Some(Doc {
            h: History::new(p),
            saver: vault.map(|v| Saver::new(v, move || ctx.request_repaint())),
            lock,
            tour,
            level: 0,
            sel: Default::default(),
            anchor: None,
            search: String::new(),
            filter: Default::default(),
            hide_tags: false,
            without: false,
            versus: usize::MAX,
            rows: false,
            side: 330.0,
            card_h: 40.0,
            aim: None,
            stage: None,
            calm: home::flag(home::CALM),
            twins: Default::default(),
            glides: Default::default(),
            shown: (0, 0),
            wave: false,
            fade: 0.0,
            hover_tag: None,
            dialog: None,
            notice: None,
            busy: false,
            leaving: false,
            textures: Default::default(),
            jobs: self.jobs.clone(),
        });
        self.home = Default::default();
    }

    fn receive(&mut self, m: Msg) {
        match (m, &mut self.doc) {
            (Msg::NewPath(p), None) => self.home.ask_new(p),
            (Msg::OpenPath(p), None) => self.home.ask_open(p),
            (Msg::Opened(r), None) => match r {
                Ok((v, p, lock)) => {
                    home::remember(&v.path);
                    self.enter(p, Some((v, lock)), false);
                }
                Err(e) => self.home.fail(e),
            },
            (Msg::Cancelled(true), None) => self.home.fail(NO_PICKER.into()),
            (Msg::Cancelled(false), None) => self.home.busy = false,
            (m, Some(d)) => d.receive(m),
            _ => {}
        }
    }
}

impl App {
    fn screen(&mut self, ui: &mut egui::Ui) {
        while let Ok(m) = self.rx.try_recv() {
            self.receive(m);
        }
        let ctx = ui.ctx().clone();
        glass::wallpaper(ui.painter());
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        let closing = ctx.input(|i| i.viewport().close_requested());
        let Some(d) = &mut self.doc else {
            if let Some(p) = dropped.into_iter().find(|p| p.extension().is_some_and(|e| e == "repart")) {
                self.home.ask_open(p);
            }
            if let Some(guide) = self.home.show(ui, &self.jobs) {
                if guide {
                    home::set_flag(home::GUIDE, true);
                }
                self.enter(demo::project(), None, guide);
            }
            return;
        };
        if !dropped.is_empty() && d.dialog.is_none() {
            d.dropped(dropped);
        }
        if (closing || d.leaving)
            && let Some(s) = &mut d.saver
            && !s.flush(&d.h)
        {
            d.leaving = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            d.dialog = Some(Dialog::SaveFailed);
        }
        if d.leaving {
            self.doc = None;
            ctx.request_repaint();
            return;
        }
        d.show(ui);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.screen(ui);
        if self.splash.as_mut().is_some_and(|s| !s.show(ui.ctx())) {
            self.splash = None;
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Some(d) = &mut self.doc
            && let Some(s) = &mut d.saver
        {
            s.flush(&d.h);
        }
        // Retire aussitôt le signe « fichier ouvert ».
        self.doc = None;
    }
}

impl Doc {
    fn lv(&self) -> Option<&Level> {
        self.h.get().levels.get(self.level)
    }

    /// Niveau tel qu'on l'affiche : sans les élèves incertains si on l'a demandé.
    fn seen(&self) -> Option<Level> {
        self.lv().map(|l| if self.without { l.certain() } else { l.clone() })
    }

    fn edit_level<R>(&mut self, f: impl FnOnce(&mut Level) -> R) -> Option<R> {
        let i = self.level;
        self.h.edit(|p| p.levels.get_mut(i).map(f))
    }

    fn say(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), false));
    }
    fn fail(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), true));
    }

    fn receive(&mut self, m: Msg) {
        self.busy = false;
        match m {
            Msg::List(Ok(text)) => self.dialog = Some(Dialog::Import(import::parse(&text))),
            Msg::List(Err(e)) | Msg::Exported(Err(e)) | Msg::Printed(Err(e)) | Msg::OnePhoto(_, Err(e)) => self.fail(e),
            Msg::Exported(Ok(p)) => self.say(format!("Classes exportées dans {}", p.display())),
            Msg::Trombi(entries, problems) if entries.is_empty() => {
                self.fail(format!("Trombinoscope non lu. {}", problems.join(" ; ")))
            }
            Msg::Trombi(entries, problems) => self.dialog = Some(Dialog::Trombi { entries, problems }),
            Msg::Printed(Ok(p)) => {
                let opened = std::process::Command::new("xdg-open").arg(&p).spawn();
                let how = if opened.is_ok() { "Imprimez-le depuis la fenêtre qui s'ouvre." } else { "Ouvrez-le pour l'imprimer." };
                self.say(format!("PDF enregistré dans {}. {how}", p.display()));
            }
            Msg::Proposals(v) => {
                let class = v.first().and_then(|s| s.placement.values().next().copied());
                let at = self.h.get().levels.iter().position(|l| l.classes.iter().any(|c| Some(c.id) == class));
                let Some(i) = at else { return self.fail("Aucune proposition : vérifiez que le niveau a des classes et des élèves.") };
                self.level = i;
                self.edit_level(|l| {
                    for mut s in v {
                        // Le tableau a pu changer pendant le calcul.
                        s.placement.retain(|id, c| l.students.iter().any(|x| x.id == *id) && l.classes.iter().any(|x| x.id == *c));
                        s.locked.retain(|id, _| s.placement.contains_key(id));
                        l.scenarios.push(s);
                    }
                });
                self.dialog = Some(Dialog::Scenarios);
            }
            Msg::Photos(l) => {
                let n = l.photos.len();
                self.h.edit(|p| {
                    // Les identifiants sont uniques dans tout le fichier.
                    for s in p.levels.iter_mut().flat_map(|l| &mut l.students) {
                        if let Some((_, ph)) = l.photos.iter().find(|x| x.0 == s.id) {
                            s.photo = Some(ph.clone());
                        }
                    }
                });
                if l.problems.is_empty() {
                    self.say(format!("{n} photos associées."));
                } else {
                    self.dialog = Some(Dialog::Report {
                        title: format!("{n} photos associées, {} à vérifier", l.problems.len()),
                        intro: "Pour ces fichiers, ouvrez la fiche de l'élève (double-clic) et choisissez la photo à la main.".into(),
                        lines: l.problems,
                    });
                }
            }
            Msg::OnePhoto(id, Ok(ph)) => {
                if let Some(Dialog::Student { draft, .. }) = &mut self.dialog
                    && draft.id == id
                {
                    draft.photo = Some(ph);
                }
            }
            Msg::CopyPath(p) => {
                if let Some(s) = &mut self.saver {
                    let ctx = self.jobs.ctx.clone();
                    self.lock = Some(Lock::take(&p, move || ctx.request_repaint()));
                    s.switch(p, &self.h);
                    self.say("Vous travaillez maintenant dans la copie.");
                }
            }
            Msg::Cancelled(true) => self.fail(NO_PICKER),
            _ => {}
        }
    }

    fn dropped(&mut self, files: Vec<PathBuf>) {
        if self.lv().is_none() {
            return self.fail("Créez d'abord un niveau.");
        }
        if files.iter().all(|f| f.is_dir() || photos::is_image(f)) {
            self.load_photos(files);
        } else if files.iter().all(|f| is_pdf(f)) {
            self.busy = true;
            self.jobs.run(move || read_trombis(&files));
        } else {
            self.read_list(files[0].clone());
        }
    }

    fn read_list(&mut self, f: PathBuf) {
        self.busy = true;
        self.jobs.run(move || Msg::List(read_list(&f)));
    }

    fn load_photos(&mut self, files: Vec<PathBuf>) {
        let Some(l) = self.lv() else { return };
        let students: Vec<Student> =
            l.students.iter().map(|s| Student { photo: None, ..s.clone() }).collect();
        self.busy = true;
        self.jobs.run(move || Msg::Photos(photos::load(&files, &students)));
    }

    fn pick_list(&mut self) {
        self.jobs.run(|| {
            match rfd::FileDialog::new().set_title("Liste exportée de Pronote").add_filter("Liste CSV ou texte", &["csv", "txt", "tsv"]).pick_file() {
                Some(f) => Msg::List(read_list(&f)),
                None => Msg::Cancelled(false),
            }
        });
    }

    fn pick_trombis(&mut self) {
        self.busy = true;
        self.jobs.run(|| {
            match rfd::FileDialog::new().set_title("Trombinoscopes Pronote").add_filter("PDF", &["pdf"]).pick_files() {
                Some(f) => read_trombis(&f),
                None => Msg::Cancelled(false),
            }
        });
    }

    fn pick_photos(&mut self) {
        let Some(l) = self.lv() else { return };
        let students: Vec<Student> =
            l.students.iter().map(|s| Student { photo: None, ..s.clone() }).collect();
        self.jobs.run(move || {
            match rfd::FileDialog::new().set_title("Dossier contenant les photos").pick_folder() {
                Some(f) => Msg::Photos(photos::load(&[f], &students)),
                None => Msg::Cancelled(false),
            }
        });
    }

    fn pick_copy(&mut self) {
        self.jobs.run(|| {
            match rfd::FileDialog::new().set_title("Enregistrer une copie").set_file_name("classes-copie.repart").save_file() {
                Some(f) => Msg::CopyPath(f),
                None => Msg::Cancelled(false),
            }
        });
    }

    fn export(&mut self, with_tags: bool) {
        let Some(l) = self.lv() else { return };
        let data = export::csv(l, &self.h.get().tags, with_tags);
        let name = format!("{} - {}.csv", l.name, l.scenario().name).replace('/', "-");
        self.jobs.run(move || {
            match rfd::FileDialog::new().set_title("Exporter les classes").set_file_name(name).save_file() {
                Some(f) => Msg::Exported(
                    std::fs::write(&f, data).map(|_| f).map_err(|e| format!("Export impossible : {e}")),
                ),
                None => Msg::Cancelled(false),
            }
        });
    }

    fn move_to(&mut self, ids: &[Id], class: Option<Id>) {
        let kept = self.edit_level(|l| l.place(ids, class)).unwrap_or(0);
        if kept > 0 {
            self.say(if kept == 1 {
                "Un élève verrouillé est resté en place. « Déverrouiller » permet de le déplacer."
            } else {
                "Les élèves verrouillés sont restés en place. « Déverrouiller » permet de les déplacer."
            });
        }
    }

    fn grade(&mut self, g: Option<u8>) {
        let ids = self.sel.clone();
        self.edit_level(|l| l.students.iter_mut().filter(|s| ids.contains(&s.id)).for_each(|s| s.grade = g));
    }

    fn propose(&mut self, redo: bool) {
        let Some(l) = self.lv().cloned() else { return };
        let tags = self.h.get().tags.clone();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        self.busy = true;
        self.jobs.run(move || Msg::Proposals(propose::propose(&l, &tags, redo, seed)));
    }

    fn print(&mut self) {
        let Some(l) = self.lv().cloned() else { return };
        let name = format!("{} - {}.pdf", l.name, l.scenario().name).replace('/', "-");
        self.jobs.run(move || {
            let data = match print::pdf(&l) {
                Ok(d) => d,
                Err(e) => return Msg::Printed(Err(e)),
            };
            match rfd::FileDialog::new().set_title("Imprimer les classes").set_file_name(name).save_file() {
                Some(f) => Msg::Printed(std::fs::write(&f, data).map(|_| f).map_err(|e| format!("Enregistrement impossible : {e}"))),
                None => Msg::Cancelled(false),
            }
        });
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(s) = &mut self.saver
            && let Some(d) = s.tick(&self.h)
        {
            ctx.request_repaint_after(d);
        }
        if let Some(r) = self.lock.as_ref().and_then(Lock::rival) {
            self.fail(format!("Ce fichier est aussi ouvert {}. À deux, une seule des versions pourra y être enregistrée : l'autre devra l'être dans une copie.", r.describe()));
        }
        if self.dialog.is_none() && !ctx.egui_wants_keyboard_input() {
            let cmd = Modifiers::COMMAND;
            if ctx.input_mut(|i| i.consume_key(cmd | Modifiers::SHIFT, Key::Z) || i.consume_key(cmd, Key::Y)) {
                self.h.redo();
            }
            if ctx.input_mut(|i| i.consume_key(cmd, Key::Z)) {
                self.h.undo();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                // Un premier Échap lâche ce que l'on tient, le suivant quitte la présentation.
                let busy = !self.sel.is_empty() || egui::DragAndDrop::has_any_payload(&ctx);
                self.sel.clear();
                egui::DragAndDrop::clear_payload(&ctx);
                if !busy {
                    self.stop_stage(&ctx);
                }
            }
            if !self.hide_tags && !self.sel.is_empty() {
                if let Some(d) = ctx.input(|i| i.events.iter().find_map(digit)) {
                    self.grade((d > 0).then_some(d));
                }
            }
        }
        // Annuler peut avoir retiré un niveau, un tag ou des élèves.
        self.level = self.level.min(self.h.get().levels.len().saturating_sub(1));
        self.without &= self.lv().is_some_and(|l| l.students.iter().any(|s| s.doubt.is_some()));
        let gone = self.without;
        let ids: BTreeSet<Id> = self.lv().map(|l| l.students.iter().filter(|s| !gone || s.doubt.is_none()).map(|s| s.id).collect()).unwrap_or_default();
        self.sel.retain(|i| ids.contains(i));
        let tags = &self.h.get().tags;
        self.filter.retain(|f| tags.iter().any(|t| t.id == *f));

        self.board(ui);
        self.tour(&ctx);
        self.dialogs(&ctx);
    }
}

/// Chiffre tapé, de 0 à 4. On lit aussi la touche physique : sur un clavier français, « 1 » s'écrit
/// « & » sans Maj.
fn digit(e: &egui::Event) -> Option<u8> {
    match e {
        egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } if !modifiers.command && !modifiers.alt => {
            [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4].iter().position(|k| k == key || Some(*k) == *physical_key).map(|d| d as u8)
        }
        _ => None,
    }
}

fn is_pdf(f: &std::path::Path) -> bool {
    f.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn read_trombis(files: &[PathBuf]) -> Msg {
    let (mut entries, mut problems) = (vec![], vec![]);
    for f in files {
        match std::fs::read(f).map_err(|e| e.to_string()).and_then(trombi::load) {
            Ok(v) => entries.extend(v),
            Err(e) => problems.push(format!("{} : {e}", f.file_name().unwrap_or_default().to_string_lossy())),
        }
    }
    Msg::Trombi(entries, problems)
}

fn read_list(f: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(f).map_err(|e| format!("Lecture impossible : {e}"))?;
    if bytes.starts_with(b"PK") || bytes.starts_with(&[0xd0, 0xcf]) || bytes.starts_with(b"%PDF") {
        return Err("Ce fichier n'est pas un CSV. Pour un classeur, copiez le tableau et utilisez « Coller une liste » ; pour un PDF, « Trombinoscope Pronote ».".into());
    }
    if bytes.starts_with(b"REPART") || (bytes.contains(&0) && encoding_rs::Encoding::for_bom(&bytes).is_none()) {
        return Err("Ce fichier n'est pas une liste d'élèves.".into());
    }
    Ok(import::decode(&bytes))
}
