//! Fichier chiffré : en-tête (8) | sel (16) | nonce (24) | CBOR chiffré.
use crate::model::Project;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload, rand_core::RngCore};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const MAGIC: &[u8; 8] = b"REPART01";
const HEAD: usize = 8 + 16 + 24;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Mot de passe erroné ou contenu altéré : le chiffrement ne permet pas de distinguer.
    BadPassword,
    NotOurs,
    /// Le fichier a changé sur le disque depuis notre dernière lecture ou écriture.
    Changed,
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::BadPassword => f.write_str("Mot de passe incorrect, ou fichier endommagé."),
            Error::NotOurs => f.write_str("Ce fichier n'est pas un fichier de répartition."),
            Error::Changed => f.write_str(
                "Le fichier a été modifié ailleurs. Rien n'a été écrasé : enregistrez une copie de votre version.",
            ),
            Error::Io(e) => write!(f, "Lecture ou écriture impossible : {e}"),
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

pub struct Vault {
    pub path: PathBuf,
    key: Zeroizing<[u8; 32]>,
    salt: [u8; 16],
    /// En-tête de la version que nous connaissons sur le disque.
    last: Option<[u8; HEAD]>,
}

fn derive(password: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let mut key = Zeroizing::new([0; 32]);
    let params = argon2::Params::new(64 * 1024, 3, 1, Some(32)).expect("paramètres valides");
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|e| Error::Io(e.to_string()))?;
    Ok(key)
}

pub fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut n = path.as_os_str().to_owned();
    n.push(suffix);
    n.into()
}

/// Écrit à côté puis renomme : une coupure de courant laisse l'ancienne version intacte.
fn write_atomic(path: &Path, data: &[&[u8]]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = sibling(path, ".tmp");
    let r = (|| {
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        for d in data {
            f.write_all(d)?;
        }
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        if let Some(d) = path.parent().and_then(|d| File::open(d).ok()) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

impl Vault {
    pub fn create(path: &Path, password: &str) -> Result<Self, Error> {
        let mut salt = [0; 16];
        OsRng.fill_bytes(&mut salt);
        Ok(Self { path: path.into(), key: derive(password, &salt)?, salt, last: None })
    }

    pub fn open(path: &Path, password: &str) -> Result<(Self, Project), Error> {
        let data = fs::read(path)?;
        if data.len() < HEAD || &data[..8] != MAGIC {
            return Err(Error::NotOurs);
        }
        let salt: [u8; 16] = data[8..24].try_into().unwrap();
        let key = derive(password, &salt)?;
        let plain = XChaCha20Poly1305::new(Key::from_slice(&*key))
            .decrypt(XNonce::from_slice(&data[24..HEAD]), Payload { msg: &data[HEAD..], aad: &data[..24] })
            .map(Zeroizing::new)
            .map_err(|_| Error::BadPassword)?;
        let mut p: Project = ciborium::from_reader(&plain[..]).map_err(|e| Error::Io(e.to_string()))?;
        p.levels.iter_mut().for_each(|l| l.sanitize());
        // État du début de séance, seulement une fois le fichier reconnu valide.
        let _ = write_atomic(&sibling(path, ".bak"), &[&data]);
        let last = Some(data[..HEAD].try_into().unwrap());
        Ok((Self { path: path.into(), key, salt, last }, p))
    }

    /// Même contenu et même mot de passe, à un autre emplacement (choisi par l'utilisateur).
    pub fn copy_to(&self, path: &Path) -> Self {
        Self { path: path.into(), key: self.key.clone(), salt: self.salt, last: None }
    }

    pub fn save(&mut self, p: &Project) -> Result<(), Error> {
        if let Some(last) = &self.last {
            let mut head = [0; HEAD];
            match File::open(&self.path) {
                Ok(mut f) => {
                    if f.read_exact(&mut head).is_err() || head != *last {
                        return Err(Error::Changed);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        let mut plain = Zeroizing::new(vec![]);
        ciborium::into_writer(p, &mut *plain).map_err(|e| Error::Io(e.to_string()))?;
        let mut head = [0; HEAD];
        head[..8].copy_from_slice(MAGIC);
        head[8..24].copy_from_slice(&self.salt);
        OsRng.fill_bytes(&mut head[24..]);
        let body = XChaCha20Poly1305::new(Key::from_slice(&*self.key))
            .encrypt(XNonce::from_slice(&head[24..]), Payload { msg: &plain, aad: &head[..24] })
            .map_err(|_| Error::Io("chiffrement".into()))?;
        write_atomic(&self.path, &[&head, &body])?;
        self.last = Some(head);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Project {
        let mut p = Project::default();
        p.add_level("NomTresReconnaissable", 2, 28);
        p.levels[0].students.push(crate::model::Student {
            photo: Some(std::sync::Arc::new(serde_bytes::ByteBuf::from(vec![7; 50]))),
            doubt: Some(crate::model::Doubt::MayLeave),
            ..Default::default()
        });
        p
    }

    #[test]
    fn aller_retour_chiffre() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.repart");
        Vault::create(&f, "secret").unwrap().save(&sample()).unwrap();
        let raw = fs::read(&f).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"NomTresR"));
        assert_eq!(Vault::open(&f, "secret").unwrap().1, sample());
        assert_eq!(Vault::open(&f, "autre").err(), Some(Error::BadPassword));
        assert_eq!(fs::read(&f).unwrap(), raw);
        assert_eq!(fs::read(d.path().join("a.repart.bak")).unwrap(), raw);
        // Fichiers abîmés ou étrangers
        let mut bad = raw.clone();
        *bad.last_mut().unwrap() ^= 1;
        fs::write(&f, &bad).unwrap();
        assert_eq!(Vault::open(&f, "secret").err(), Some(Error::BadPassword));
        assert_eq!(fs::read(d.path().join("a.repart.bak")).unwrap(), raw);
        fs::write(&f, b"Nom;Prenom").unwrap();
        assert_eq!(Vault::open(&f, "secret").err(), Some(Error::NotOurs));
    }

    #[test]
    fn refuse_d_ecraser_une_autre_version() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.repart");
        Vault::create(&f, "x").unwrap().save(&sample()).unwrap();
        let (mut a, _) = Vault::open(&f, "x").unwrap();
        let (mut b, _) = Vault::open(&f, "x").unwrap();
        a.save(&sample()).unwrap();
        a.save(&sample()).unwrap();
        let theirs = fs::read(&f).unwrap();
        assert_eq!(b.save(&sample()), Err(Error::Changed));
        assert_eq!(fs::read(&f).unwrap(), theirs);
        b.copy_to(&d.path().join("b.repart")).save(&sample()).unwrap();
        assert!(Vault::open(&d.path().join("b.repart"), "x").is_ok());
    }

    /// Fichier réellement produit par la version 1.0.0 (élèves inventés).
    #[test]
    fn fichier_de_la_version_1_0() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("v1.repart");
        fs::write(&f, include_bytes!("../tests/v1.0.repart")).unwrap();
        let p = Vault::open(&f, "motdepasse").unwrap().1;
        assert_eq!(p.levels[0].students.len(), 5);
        assert!(p.levels[0].scenarios.iter().any(|s| !s.placement.is_empty()));
        assert!(!p.tags.is_empty() && !p.tags[0].need);
    }

    #[test]
    fn dossier_absent_signale() {
        let mut v = Vault::create(Path::new("/nulle/part/a.repart"), "x").unwrap();
        assert!(matches!(v.save(&sample()), Err(Error::Io(_))));
    }
}
