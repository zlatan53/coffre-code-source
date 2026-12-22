//! Le moteur du coffre, sans aucune interface.
//!
//! Sur le disque :
//!   coffre.json    la clé du coffre, chiffrée par le mot de passe et par la clé de secours
//!   index.bin      mots de passe, noms de fichiers, dates… (chiffré)
//!   fichiers/*.bin photos et documents (chiffrés, noms aléatoires)

mod crypto;
mod moves;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub use crypto::{Kdf, generate_password};
pub use moves::to_millis;
use crypto::{Key, Slot};

const HEADER: &str = "coffre.json";
const INDEX: &str = "index.bin";
const BLOBS: &str = "fichiers";
const LOCK: &str = "coffre.lock";
/// Un fichier est chiffré d'un bloc, en mémoire.
pub const MAX_FILE: u64 = 1 << 30;
pub const MIN_PASSWORD: usize = 12;

#[derive(Clone, Serialize, Deserialize)]
struct Header {
    version: u32,
    password: Slot,
    recovery: Slot,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Login {
    pub id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Photo,
    Document,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub size: u64,
    pub category: String,
    /// AAAA-MM-JJ
    pub expires: Option<String>,
    pub thumb: bool,
    /// D'où vient le fichier, pour l'y remettre. Absent des coffres créés avant la 0.2.
    #[serde(default)]
    pub origin: Option<String>,
    /// Date du fichier, en millisecondes depuis 1970.
    #[serde(default)]
    pub modified: Option<i64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Index {
    pub logins: Vec<Login>,
    pub items: Vec<Item>,
    /// Dernière sauvegarde réussie (millisecondes depuis 1970).
    #[serde(default)]
    pub last_backup: Option<i64>,
}

/// Accès aux fichiers chiffrés. Clonable, pour travailler dans un autre thread.
#[derive(Clone)]
pub struct Store {
    pub(crate) dir: PathBuf,
    key: Key,
}

pub struct Vault {
    store: Store,
    header: Header,
    kdf: Kdf,
    index: Index,
    /// Verrou du système : libéré tout seul, même si l'appli plante.
    _lock: File,
}

/// Écrit à côté puis remplace : une coupure de courant laisse l'ancien ou le nouveau fichier.
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let write = || -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().with_context(|| format!("impossible d'écrire {}", path.display()))
}

fn take_lock(dir: &Path) -> Result<File> {
    let f = File::create(dir.join(LOCK)).context("dossier du coffre inaccessible")?;
    f.try_lock()
        .map_err(|_| anyhow!("Ce coffre est déjà ouvert dans une autre fenêtre."))?;
    Ok(f)
}

fn check_password(p: &str) -> Result<()> {
    if p.chars().count() < MIN_PASSWORD {
        bail!("Le mot de passe maître doit faire au moins {MIN_PASSWORD} caractères.");
    }
    Ok(())
}

pub fn exists(dir: &Path) -> bool {
    dir.join(HEADER).is_file()
}

impl Store {
    pub(crate) fn blob(&self, id: &str) -> PathBuf {
        self.dir.join(BLOBS).join(format!("{id}.bin"))
    }

    /// Chiffre un fichier (et sa miniature). Il n'apparaît dans le coffre qu'après `Vault::add_items`.
    pub fn put(&self, kind: Kind, name: &str, data: &[u8], thumb: Option<&[u8]>) -> Result<Item> {
        let id = crypto::hex(&crypto::random::<16>()?);
        write_atomic(&self.blob(&id), &crypto::seal(&self.key, &id, data)?)?;
        if let Some(t) = thumb {
            let tid = format!("{id}-mini");
            write_atomic(&self.blob(&tid), &crypto::seal(&self.key, &tid, t)?)?;
        }
        Ok(Item {
            id,
            kind,
            name: name.into(),
            size: data.len() as u64,
            category: String::new(),
            expires: None,
            thumb: thumb.is_some(),
            origin: None,
            modified: None,
        })
    }

    pub fn read(&self, id: &str) -> Result<Zeroizing<Vec<u8>>> {
        let data = fs::read(self.blob(id)).context("fichier absent du coffre")?;
        crypto::open(&self.key, id, &data)
    }

    pub fn read_thumb(&self, id: &str) -> Result<Zeroizing<Vec<u8>>> {
        self.read(&format!("{id}-mini"))
    }

    fn read_index(&self) -> Result<Index> {
        let data = fs::read(self.dir.join(INDEX)).context("index du coffre absent")?;
        let plain =
            crypto::open(&self.key, "index", &data).context("L'index du coffre est abîmé")?;
        Ok(serde_json::from_slice(&plain)?)
    }

    /// Copie le coffre (toujours chiffré) dans un nouveau dossier de `parent`, puis relit et
    /// déchiffre tout ce qui a été copié : une sauvegarde non vérifiée n'en est pas une.
    pub fn backup(&self, parent: &Path, name: &str) -> Result<PathBuf> {
        let index = self.read_index()?;
        let inside = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a.starts_with(b),
            _ => false,
        };
        if inside(parent, &self.dir) {
            bail!("Choisis un dossier en dehors du coffre.");
        }
        let dest = parent.join(name);
        fs::create_dir(&dest).with_context(|| format!("impossible de créer {}", dest.display()))?;
        let done = self.copy_and_verify(&index, &dest);
        if let Err(e) = done {
            // `dest` vient d'être créé par nous : rien d'autre à l'intérieur.
            let _ = fs::remove_dir_all(&dest);
            return Err(e.context("Sauvegarde annulée"));
        }
        Ok(dest)
    }

    fn copy_and_verify(&self, index: &Index, dest: &Path) -> Result<()> {
        fs::create_dir(dest.join(BLOBS))?;
        let copy = Store {
            dir: dest.into(),
            key: self.key.clone(),
        };
        for item in &index.items {
            let mut ids = vec![item.id.clone()];
            if item.thumb {
                ids.push(format!("{}-mini", item.id));
            }
            for id in ids {
                fs::copy(self.blob(&id), copy.blob(&id))
                    .with_context(|| format!("copie de « {} »", item.name))?;
                copy.read(&id)
                    .with_context(|| format!("vérification de « {} »", item.name))?;
            }
        }
        fs::copy(self.dir.join(INDEX), dest.join(INDEX))?;
        copy.read_index()?;
        let header = fs::read(self.dir.join(HEADER))?;
        write_atomic(&dest.join(HEADER), &header)?;
        if fs::read(dest.join(HEADER))? != header {
            bail!("l'en-tête copié est différent");
        }
        Ok(())
    }
}

/// Remet une sauvegarde en place. Refuse d'écraser un coffre existant.
pub fn restore(from: &Path, dir: &Path) -> Result<()> {
    if exists(dir) {
        bail!("Il y a déjà un coffre ici.");
    }
    if !exists(from) || !from.join(INDEX).is_file() {
        bail!("Ce dossier n'est pas une sauvegarde de coffre.");
    }
    fs::create_dir_all(dir.join(BLOBS))?;
    for f in fs::read_dir(from.join(BLOBS))? {
        let f = f?;
        fs::copy(f.path(), dir.join(BLOBS).join(f.file_name()))?;
    }
    fs::copy(from.join(INDEX), dir.join(INDEX))?;
    // L'en-tête en dernier : tant qu'il manque, le coffre « n'existe pas » et on peut réessayer.
    write_atomic(&dir.join(HEADER), &fs::read(from.join(HEADER))?)
}

impl Vault {
    /// Renvoie aussi la clé de secours, à montrer une seule fois.
    pub fn create(dir: &Path, password: &str, kdf: Kdf) -> Result<(Self, Zeroizing<String>)> {
        check_password(password)?;
        fs::create_dir_all(dir.join(BLOBS)).context("impossible de créer le dossier du coffre")?;
        let lock = take_lock(dir)?;
        if exists(dir) {
            bail!("Il y a déjà un coffre ici.");
        }
        let key = Zeroizing::new(crypto::random::<32>()?);
        let code = crypto::recovery_code()?;
        let header = Header {
            version: 1,
            password: Slot::wrap(&key, password, "mot de passe", kdf)?,
            recovery: Slot::wrap(&key, &crypto::normalize_recovery(&code), "secours", kdf)?,
        };
        let vault = Self {
            store: Store {
                dir: dir.into(),
                key,
            },
            header,
            kdf,
            index: Index::default(),
            _lock: lock,
        };
        vault.write_index(&vault.index)?;
        vault.write_header(&vault.header)?;
        Ok((vault, code))
    }

    pub fn unlock(dir: &Path, password: &str, kdf: Kdf) -> Result<Self> {
        Self::open(dir, kdf, "Mot de passe incorrect.", |h| {
            h.password.unwrap(password, "mot de passe")
        })
    }

    pub fn unlock_with_recovery(dir: &Path, code: &str, kdf: Kdf) -> Result<Self> {
        let code = crypto::normalize_recovery(code);
        Self::open(dir, kdf, "Clé de secours incorrecte.", |h| {
            h.recovery.unwrap(&code, "secours")
        })
    }

    fn open(
        dir: &Path,
        kdf: Kdf,
        wrong: &str,
        unwrap: impl Fn(&Header) -> Result<Option<Key>>,
    ) -> Result<Self> {
        let lock = take_lock(dir)?;
        let header: Header = serde_json::from_slice(&fs::read(dir.join(HEADER))?)
            .context("L'en-tête du coffre est abîmé")?;
        if header.version != 1 {
            bail!("Ce coffre vient d'une version plus récente de l'appli.");
        }
        let key = unwrap(&header)?.ok_or_else(|| anyhow!("{wrong}"))?;
        let store = Store {
            dir: dir.into(),
            key,
        };
        let index = store.read_index()?;
        Ok(Self {
            store,
            header,
            kdf,
            index,
            _lock: lock,
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// Modifie l'index. La mémoire ne change que si l'écriture a réussi.
    pub fn edit(&mut self, change: impl FnOnce(&mut Index)) -> Result<()> {
        let mut next = self.index.clone();
        change(&mut next);
        self.write_index(&next)?;
        self.index = next;
        Ok(())
    }

    /// Ajoute, ou remplace si l'identifiant existe déjà. Renvoie l'identifiant.
    pub fn save_login(&mut self, mut login: Login) -> Result<String> {
        if login.id.is_empty() {
            login.id = crypto::hex(&crypto::random::<16>()?);
        }
        let id = login.id.clone();
        self.edit(|ix| match ix.logins.iter_mut().find(|l| l.id == login.id) {
            Some(l) => *l = login,
            None => ix.logins.push(login),
        })?;
        Ok(id)
    }

    /// Ajoute, ou met à jour si l'identifiant est déjà là.
    pub fn add_items(&mut self, items: Vec<Item>) -> Result<()> {
        self.edit(|ix| {
            for item in items {
                match ix.items.iter_mut().find(|i| i.id == item.id) {
                    Some(i) => *i = item,
                    None => ix.items.push(item),
                }
            }
        })
    }

    /// L'index d'abord : au pire il reste un fichier chiffré inutile, jamais une fiche sans fichier.
    pub fn remove_item(&mut self, id: &str) -> Result<()> {
        self.edit(|ix| ix.items.retain(|i| i.id != id))?;
        let _ = fs::remove_file(self.store.blob(&format!("{id}-mini")));
        fs::remove_file(self.store.blob(id)).context("fichier chiffré non supprimé")
    }

    pub fn check_current_password(&self, password: &str) -> Result<()> {
        match self.header.password.unwrap(password, "mot de passe")? {
            Some(_) => Ok(()),
            None => bail!("Mot de passe actuel incorrect."),
        }
    }

    /// Seule la clé est rechiffrée, pas les fichiers.
    pub fn set_password(&mut self, new: &str) -> Result<()> {
        check_password(new)?;
        let mut h = self.header.clone();
        h.password = Slot::wrap(&self.store.key, new, "mot de passe", self.kdf)?;
        self.write_header(&h)?;
        self.header = h;
        Ok(())
    }

    /// Nouvelle clé de secours ; l'ancienne n'ouvre plus ce coffre.
    pub fn renew_recovery(&mut self) -> Result<Zeroizing<String>> {
        let code = crypto::recovery_code()?;
        let mut h = self.header.clone();
        h.recovery = Slot::wrap(
            &self.store.key,
            &crypto::normalize_recovery(&code),
            "secours",
            self.kdf,
        )?;
        self.write_header(&h)?;
        self.header = h;
        Ok(code)
    }

    fn write_header(&self, h: &Header) -> Result<()> {
        write_atomic(&self.store.dir.join(HEADER), &serde_json::to_vec_pretty(h)?)
    }

    fn write_index(&self, ix: &Index) -> Result<()> {
        let plain = Zeroizing::new(serde_json::to_vec(ix)?);
        write_atomic(
            &self.store.dir.join(INDEX),
            &crypto::seal(&self.store.key, "index", &plain)?,
        )
    }
}

#[cfg(test)]
mod tests;
