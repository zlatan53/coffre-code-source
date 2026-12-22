//! Installation et désinstallation, pour ton compte seulement, sans droits administrateur.
//!
//! Il n'y a qu'un exécutable : nommé `CoffreSetup.exe`, il propose de s'installer ; installé,
//! c'est l'appli ; lancé par Windows avec `--uninstall`, il se retire.
//! Rien ici ne touche au dossier du coffre (`%USERPROFILE%\Coffre`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_UserProgramFiles, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::{GUID, HSTRING, Interface, w};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const EXE: &str = "coffre.exe";
const LINK: &str = "Coffre.lnk";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Coffre";

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    App,
    Install,
    Uninstall,
}

pub fn mode() -> Mode {
    let has = |flag| std::env::args().any(|a| a == flag);
    let named_setup = std::env::current_exe().ok().is_some_and(|p| is_setup(&p));
    match () {
        _ if has("--uninstall") => Mode::Uninstall,
        _ if named_setup => Mode::Install,
        _ => Mode::App,
    }
}

/// « CoffreSetup.exe », mais aussi « CoffreSetup (1).exe » renommé par le navigateur.
fn is_setup(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("coffresetup"))
}

/// Où vont les choses.
#[derive(Clone)]
pub struct Places {
    pub dir: PathBuf,
    start_menu: PathBuf,
    desktop: PathBuf,
    key: String,
    /// Dossier d'essai : on ignore le Coffre peut-être ouvert à côté.
    trial: bool,
}

fn known(id: &GUID) -> Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as _));
        Ok(s?.into())
    }
}

impl Places {
    pub fn real() -> Result<Self> {
        if let Some(d) = std::env::var_os("COFFRE_ESSAI_INSTALL") {
            return Ok(Self::trial(Path::new(&d)));
        }
        Ok(Self {
            dir: known(&FOLDERID_UserProgramFiles)?.join("Coffre"),
            start_menu: known(&FOLDERID_Programs)?,
            desktop: known(&FOLDERID_Desktop)?,
            key: UNINSTALL.into(),
            trial: false,
        })
    }

    /// Tout dans un dossier, et une clé de registre à part.
    fn trial(root: &Path) -> Self {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        Self {
            dir: root.join("programme"),
            start_menu: root.join("menu"),
            desktop: root.join("bureau"),
            key: format!(r"Software\Coffre-essai\{name}"),
            trial: true,
        }
    }

    #[cfg(test)]
    pub fn trial_for_tests(root: &Path) -> Self {
        Self::trial(root)
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE)
    }

    pub fn installed(&self) -> bool {
        self.exe().exists()
    }

    pub fn has_desktop_link(&self) -> bool {
        self.desktop.join(LINK).exists()
    }

    fn check_closed(&self) -> Result<()> {
        // La classe des fenêtres de l'appli : un dossier « Coffre » ouvert ne compte pas.
        if !self.trial && unsafe { FindWindowW(w!("Window Class"), w!("Coffre")) }.is_ok() {
            bail!("Coffre est ouvert. Ferme-le, puis recommence.");
        }
        Ok(())
    }
}

/// Raccourci `.lnk`, créé par Windows lui-même.
fn shortcut(lnk: &Path, target: &Path) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)?;
    }
    Ok(())
}

/// Copie `source` à sa place, avec les raccourcis et l'entrée dans « Applications installées ».
pub fn install(at: &Places, source: &Path, desktop: bool) -> Result<PathBuf> {
    at.check_closed()?;
    let exe = at.exe();
    let bytes = std::fs::read(source).context("Lecture de l'installateur impossible")?;
    std::fs::create_dir_all(&at.dir)
        .with_context(|| format!("Impossible de créer {}", at.dir.display()))?;
    // À côté d'abord : une copie interrompue ne laisse pas une appli abîmée.
    let new = at.dir.join("coffre.nouveau");
    std::fs::write(&new, &bytes).context("Copie impossible")?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::remove_file(&new);
        return Err(e).context("Impossible de remplacer l'ancienne version. Ferme Coffre, puis recommence");
    }

    std::fs::create_dir_all(&at.start_menu)?;
    shortcut(&at.start_menu.join(LINK), &exe).context("Raccourci du menu Démarrer")?;
    if desktop {
        std::fs::create_dir_all(&at.desktop)?;
        shortcut(&at.desktop.join(LINK), &exe).context("Raccourci du Bureau")?;
    } else {
        let _ = std::fs::remove_file(at.desktop.join(LINK));
    }

    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(&at.key)?;
    key.set_value("DisplayName", &"Coffre")?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
    key.set_value("DisplayIcon", &exe.display().to_string())?;
    key.set_value("InstallLocation", &at.dir.display().to_string())?;
    key.set_value("UninstallString", &format!("\"{}\" --uninstall", exe.display()))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    key.set_value("EstimatedSize", &((bytes.len() / 1024) as u32))?;
    Ok(exe)
}

/// Retire tout, sauf l'exécutable en cours : `erase_after_exit` s'en charge.
pub fn uninstall(at: &Places) -> Result<()> {
    at.check_closed()?;
    for folder in [&at.start_menu, &at.desktop] {
        let _ = std::fs::remove_file(folder.join(LINK));
    }
    match RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&at.key) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Un programme ne peut pas s'effacer lui-même : un `cmd` caché le fait juste après sa sortie.
/// Seulement `coffre.exe`, puis le dossier s'il est vide.
pub fn erase_after_exit(at: &Places) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("cmd")
        // `raw_arg` : `cmd` ne comprend pas les guillemets échappés que `arg` produirait.
        .raw_arg(format!(
            "/d /c \"ping 127.0.0.1 -n 3 > nul & del /q \"{}\" & rmdir \"{}\"\"",
            at.exe().display(),
            at.dir.display()
        ))
        .current_dir(std::env::temp_dir())
        .creation_flags(NO_WINDOW)
        .spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_updates_and_leaves_nothing_but_your_files() {
        let root = std::env::temp_dir().join(format!("coffre install é {}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let at = Places::trial(&root);
        let source = root.join("CoffreSetup (1).exe");
        assert!(is_setup(&source) && !is_setup(&at.exe()));

        std::fs::write(&source, b"version 1").unwrap();
        install(&at, &source, true).unwrap();
        assert!(at.has_desktop_link() && at.start_menu.join(LINK).exists());

        // Mise à jour, sans le raccourci du Bureau.
        std::fs::write(&source, b"version 2").unwrap();
        install(&at, &source, false).unwrap();
        assert_eq!(std::fs::read(at.exe()).unwrap(), b"version 2");
        assert!(!at.has_desktop_link());
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&at.key).unwrap();
        let cmd: String = key.get_value("UninstallString").unwrap();
        assert!(cmd.ends_with("coffre.exe\" --uninstall"));

        // Un fichier à toi rangé là par erreur survit.
        std::fs::write(at.dir.join("photo.jpg"), b"x").unwrap();
        uninstall(&at).unwrap();
        erase_after_exit(&at).unwrap().wait().unwrap();
        assert!(!at.exe().exists() && !at.start_menu.join(LINK).exists());
        assert!(at.dir.join("photo.jpg").exists());
        assert!(RegKey::predef(HKEY_CURRENT_USER).open_subkey(&at.key).is_err());

        std::fs::remove_file(at.dir.join("photo.jpg")).unwrap();
        erase_after_exit(&at).unwrap().wait().unwrap();
        assert!(!at.dir.exists());
        let _ = std::fs::remove_dir_all(root);
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey(r"Software\Coffre-essai");
    }
}
