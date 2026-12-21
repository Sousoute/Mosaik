//! Enregistrement en arrière-plan : l'interface ne se fige jamais pendant l'écriture.
use crate::history::History;
use crate::model::Project;
use crate::store::{Error, Vault};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

enum Cmd {
    Save(u64, Project),
    Switch(PathBuf),
}

pub struct Saver {
    pub path: PathBuf,
    tx: Sender<Cmd>,
    rx: Receiver<(u64, Result<(), Error>)>,
    pub saved: Option<u64>,
    sent: Option<u64>,
    seen: (u64, Instant),
    pub error: Option<String>,
}

impl Saver {
    pub fn new(mut vault: Vault, wake: impl Fn() + Send + 'static) -> Self {
        let path = vault.path.clone();
        let (tx, cmds) = channel();
        let (out, rx) = channel();
        std::thread::spawn(move || {
            for c in cmds {
                match c {
                    Cmd::Switch(p) => vault = vault.copy_to(&p),
                    Cmd::Save(rev, p) => {
                        if out.send((rev, vault.save(&p))).is_err() {
                            return;
                        }
                        wake();
                    }
                }
            }
        });
        Self { path, tx, rx, saved: None, sent: None, seen: (0, Instant::now()), error: None }
    }

    fn receive(&mut self, (rev, r): (u64, Result<(), Error>)) {
        match r {
            Ok(()) => (self.saved, self.error) = (Some(rev), None),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub fn send(&mut self, h: &History) {
        self.sent = Some(h.revision);
        let _ = self.tx.send(Cmd::Save(h.revision, h.get().clone()));
    }

    /// À appeler à chaque image. Renvoie le délai avant le prochain enregistrement utile.
    pub fn tick(&mut self, h: &History) -> Option<Duration> {
        while let Ok(m) = self.rx.try_recv() {
            self.receive(m);
        }
        if self.sent == Some(h.revision) {
            return None;
        }
        if self.seen.0 != h.revision {
            self.seen = (h.revision, Instant::now());
        }
        let wait = Duration::from_millis(700).saturating_sub(self.seen.1.elapsed());
        if wait.is_zero() {
            self.send(h);
            return None;
        }
        Some(wait)
    }

    pub fn switch(&mut self, path: PathBuf, h: &History) {
        self.path = path.clone();
        let _ = self.tx.send(Cmd::Switch(path));
        self.send(h);
    }

    /// Enregistre et attend le résultat. Vrai si tout est sur le disque.
    pub fn flush(&mut self, h: &History) -> bool {
        while let Ok(m) = self.rx.try_recv() {
            self.receive(m);
        }
        if self.saved == Some(h.revision) {
            return true;
        }
        if self.sent != Some(h.revision) || self.error.is_some() {
            self.send(h);
        }
        while self.saved != Some(h.revision) {
            match self.rx.recv_timeout(Duration::from_secs(20)) {
                Ok(m) => {
                    let last = m.0 == h.revision;
                    self.receive(m);
                    if last && self.error.is_some() {
                        return false;
                    }
                }
                Err(_) => {
                    self.error = Some("Le disque ne répond pas.".into());
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fermeture_enregistre_puis_signale_un_echec() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.repart");
        let mut h = History::default();
        let mut s = Saver::new(Vault::create(&f, "x").unwrap(), || ());
        assert!(s.flush(&h));
        h.edit(|p| p.add_level("3e", 1, 28));
        assert!(s.flush(&h));
        assert_eq!(Vault::open(&f, "x").unwrap().1.levels.len(), 1);
        std::fs::write(&f, "modifié ailleurs").unwrap();
        h.edit(|p| p.add_level("4e", 1, 28));
        assert!(!s.flush(&h) && s.error.is_some());
        let g = d.path().join("b.repart");
        s.switch(g.clone(), &h);
        assert!(s.flush(&h));
        assert_eq!(Vault::open(&g, "x").unwrap().1.levels.len(), 2);
    }
}
