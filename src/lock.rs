//! Signale qu'un fichier est ouvert, pour ne pas y travailler à deux sans le savoir.
//! Simple avertissement : c'est `Vault::save` qui empêche d'écraser le travail d'autrui.
use crate::store::sibling;
use chacha20poly1305::aead::{OsRng, rand_core::RngCore};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Intervalle entre deux signes de vie, et silence (en secondes) après lequel on n'y croit plus.
const BEAT: Duration = Duration::from_secs(30);
const STALE: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    id: u64,
    pid: u32,
    /// Début du processus : un numéro peut être réattribué.
    born: u64,
    since: u64,
    beat: u64,
    host: String,
    user: String,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Instant de démarrage d'un processus en cours, d'après /proc.
fn born(pid: u32) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    s.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()
}

/// Un marqueur par poste : partagé, l'un finirait par recouvrir l'autre au mauvais moment.
fn marker(file: &Path, id: u64) -> PathBuf {
    sibling(file, &format!(".ouvert-{id:x}"))
}

impl Holder {
    fn me() -> Self {
        let pid = std::process::id();
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_owned();
        let user = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
        Self { id: OsRng.next_u64(), pid, born: born(pid).unwrap_or(0), since: now(), beat: now(), host, user }
    }

    fn text(&self) -> String {
        let Self { id, pid, born, since, beat, host, user } = self;
        format!("mosaik\n{id}\n{pid}\n{born}\n{since}\n{beat}\n{}\n{}\n", host.replace('\n', " "), user.replace('\n', " "))
    }

    /// Le renommage évite qu'un autre poste lise un texte à moitié écrit. Échec sans gravité :
    /// dans un dossier en lecture seule, on se passe d'avertissement.
    fn write(&self, marker: &Path) {
        let tmp = sibling(marker, ".tmp");
        if std::fs::write(&tmp, self.text()).and_then(|_| std::fs::rename(&tmp, marker)).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    fn read(marker: &Path) -> Option<Self> {
        let s = std::fs::read_to_string(marker).ok()?;
        let mut l = s.lines();
        if l.next()? != "mosaik" {
            return None;
        }
        let mut n = || l.next()?.parse::<u64>().ok();
        let (id, pid, born, since, beat) = (n()?, n()? as u32, n()?, n()?, n()?);
        let mut name = || l.next().unwrap_or("").chars().take(40).collect::<String>();
        Some(Self { id, pid, born, since, beat, host: name(), user: name() })
    }

    fn active(&self) -> bool {
        let me = Self::me();
        if self.host == me.host && self.user == me.user {
            // Même poste : un arrêt brutal ne doit pas bloquer la réouverture.
            return born(self.pid) == Some(self.born);
        }
        now().abs_diff(self.beat) < STALE
    }

    /// « par marie sur pc-salle-12, depuis 5 minutes »
    pub fn describe(&self) -> String {
        let who = if self.user.is_empty() { String::new() } else { format!("par {} ", self.user) };
        let place = if self.host == Self::me().host { "sur cet ordinateur".to_owned() } else { format!("sur « {} »", self.host) };
        let since = match now().saturating_sub(self.since) / 60 {
            0 => "à l'instant".into(),
            1 => "depuis 1 minute".into(),
            m @ 2..=119 => format!("depuis {m} minutes"),
            m => format!("depuis {} heures", m / 60),
        };
        format!("{who}{place}, {since}")
    }
}

/// Postes qui ont ce fichier ouvert. Efface au passage ce qu'un arrêt brutal a laissé.
fn holders(file: &Path) -> Vec<Holder> {
    let Some(name) = file.file_name() else { return vec![] };
    let prefix = format!("{}.ouvert-", name.to_string_lossy());
    let dir = file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let found = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&prefix));
    found
        .filter_map(|e| {
            let h = Holder::read(&e.path())?;
            if !h.active() {
                let _ = std::fs::remove_file(e.path());
                return None;
            }
            Some(h)
        })
        .collect()
}

/// Qui a ce fichier ouvert en ce moment, s'il y a quelqu'un.
pub fn holder(file: &Path) -> Option<Holder> {
    holders(file).into_iter().next()
}

/// Tant qu'il existe, le fichier est signalé comme ouvert.
pub struct Lock {
    stop: Option<Sender<()>>,
    done: Receiver<()>,
    rival: Arc<Mutex<Option<Holder>>>,
}

impl Lock {
    pub fn take(file: &Path, wake: impl Fn() + Send + 'static) -> Self {
        Self::beating(file, BEAT, wake)
    }

    fn beating(file: &Path, every: Duration, wake: impl Fn() + Send + 'static) -> Self {
        let mut me = Holder::me();
        let (file, path) = (file.to_owned(), marker(file, me.id));
        let there = holder(&file);
        let mut told: BTreeSet<u64> = there.iter().map(|h| h.id).chain([me.id]).collect();
        let rival = Arc::new(Mutex::new(there));
        me.write(&path);
        let (stop, wait) = channel();
        let (end, done) = channel::<()>();
        let seen = rival.clone();
        std::thread::spawn(move || {
            let _end = end;
            while let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(every) {
                me.beat = now();
                me.write(&path);
                // Quelqu'un d'autre a ouvert le fichier malgré l'avertissement : on le dit une fois.
                if let Some(h) = holders(&file).into_iter().find(|h| told.insert(h.id)) {
                    *seen.lock().unwrap() = Some(h);
                    wake();
                }
            }
            let _ = std::fs::remove_file(&path);
        });
        Self { stop: Some(stop), done, rival }
    }

    /// Autre personne découverte sur ce fichier ; ne la signale qu'une fois.
    pub fn rival(&self) -> Option<Holder> {
        self.rival.lock().unwrap().take()
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        self.stop = None;
        // Un partage réseau muet ne doit pas empêcher de quitter.
        let _ = self.done.recv_timeout(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUICK: Duration = Duration::from_millis(20);

    fn until(f: impl Fn() -> bool) {
        for _ in 0..200 {
            if f() {
                return;
            }
            std::thread::sleep(QUICK);
        }
        panic!("trop long");
    }

    #[test]
    fn signale_puis_nettoie() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.repart");
        assert_eq!(holder(&f), None);
        let a = Lock::beating(&f, QUICK, || ());
        assert!(a.rival().is_none());
        assert!(holder(&f).unwrap().describe().contains("sur cet ordinateur, à l'instant"));
        drop(a);
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
    }

    #[test]
    fn deux_personnes_sont_prevenues_toutes_les_deux() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.repart");
        let a = Lock::beating(&f, QUICK, || ());
        let b = Lock::beating(&f, QUICK, || ());
        assert!(b.rival().is_some());
        until(|| a.rival().is_some());
        std::thread::sleep(QUICK * 4);
        assert!(a.rival().is_none() && b.rival().is_none(), "une seule fois");
        // La première partie, le fichier reste signalé par l'autre.
        drop(a);
        assert!(holder(&f).is_some());
        drop(b);
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
    }

    #[test]
    fn un_arret_brutal_ou_un_marqueur_abime_ne_bloquent_pas() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.repart");
        let put = |h: &Holder| std::fs::write(marker(&f, 7), h.text()).unwrap();
        let me = Holder::me();
        put(&Holder { born: me.born + 1, ..me.clone() });
        assert_eq!(holder(&f), None, "processus disparu");
        assert!(!marker(&f, 7).exists(), "marqueur périmé effacé");
        let other = Holder { host: "pc-salle-12".into(), user: "marie".into(), since: now() - 300, ..me.clone() };
        put(&other);
        assert_eq!(holder(&f).unwrap().describe(), "par marie sur « pc-salle-12 », depuis 5 minutes");
        put(&Holder { beat: now() - STALE - 1, ..other });
        assert_eq!(holder(&f), None, "plus aucun signe de vie");
        for bad in ["", "mosaik\n1\n", "autre chose"] {
            std::fs::write(marker(&f, 7), bad).unwrap();
            assert_eq!(holder(&f), None);
        }
        // Le marqueur d'un fichier voisin ne compte pas.
        std::fs::write(marker(&d.path().join("aa.repart"), 7), me.text()).unwrap();
        assert_eq!(holder(&f), None);
    }
}
