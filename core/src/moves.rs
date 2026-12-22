//! Déplacer un fichier dans le coffre, puis le remettre à sa place.
//!
//! La règle : on n'efface un exemplaire qu'après avoir relu l'autre et vérifié qu'il est identique.

use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use crate::{Item, Store};

pub fn to_millis(t: SystemTime) -> Option<i64> {
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as i64)
}

/// `rapport.pdf`, puis `rapport (2).pdf`, `rapport (3).pdf`…
fn numbered(path: &Path, n: u32) -> PathBuf {
    if n < 2 {
        return path.into();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(match path.extension() {
        Some(e) => format!("{stem} ({n}).{}", e.to_string_lossy()),
        None => format!("{stem} ({n})"),
    })
}

impl Store {
    /// Mettre dans le coffre les fichiers du coffre lui-même le détruirait.
    pub fn owns(&self, path: &Path) -> bool {
        match (path.canonicalize(), self.dir.canonicalize()) {
            (Ok(p), Ok(d)) => p.starts_with(d),
            _ => false,
        }
    }

    /// Efface l'original. À n'appeler qu'une fois la fiche enregistrée dans l'index.
    pub fn retire_original(&self, item: &Item) -> Result<()> {
        let path = Path::new(item.origin.as_deref().context("emplacement d'origine inconnu")?);
        if fs::symlink_metadata(path)?.is_symlink() {
            bail!("c'est un lien vers un autre fichier");
        }
        if self.owns(path) {
            bail!("ce fichier fait partie du coffre");
        }
        let ours = self.read(&item.id)?;
        if fs::read(path)? != *ours {
            bail!("il a changé pendant l'ajout");
        }
        fs::remove_file(path).context("Windows refuse de l'effacer (encore ouvert ?)")
    }

    /// Écrit le fichier en clair à `path` et le vérifie. N'écrase jamais rien : le nom est
    /// numéroté s'il est pris. Le coffre n'est pas modifié. Renvoie l'emplacement réel.
    pub fn write_out(&self, item: &Item, path: &Path) -> Result<PathBuf> {
        let data = self.read(&item.id)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("dossier inaccessible : {}", parent.display()))?;
        }
        let (mut file, dest) = Self::create_free(path)?;
        let written = (|| -> Result<()> {
            file.write_all(&data)?;
            if let Some(ms) = item.modified.and_then(|m| u64::try_from(m).ok()) {
                // La date d'origine ; sans gravité si le disque ne sait pas la garder.
                let t = UNIX_EPOCH + Duration::from_millis(ms);
                let _ = file.set_times(FileTimes::new().set_modified(t));
            }
            file.sync_all()?;
            drop(file);
            if fs::read(&dest)? != *data {
                bail!("le fichier relu est différent");
            }
            Ok(())
        })();
        if let Err(e) = written {
            // Créé par nous à l'instant : rien d'autre n'est perdu.
            let _ = fs::remove_file(&dest);
            return Err(e.context(format!("impossible d'écrire {}", dest.display())));
        }
        Ok(dest)
    }

    fn create_free(path: &Path) -> Result<(File, PathBuf)> {
        for n in 1..1000 {
            let p = numbered(path, n);
            match OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(f) => return Ok((f, p)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e).with_context(|| format!("impossible d'écrire {}", p.display())),
            }
        }
        bail!("trop de fichiers portent déjà ce nom")
    }
}
