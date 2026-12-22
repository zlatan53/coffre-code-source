//! L'état de l'appli : ouverture, verrouillage, travaux en arrière-plan.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use anyhow::Result;
use coffre_core::{Item, Kdf, Kind, Login, Vault};
use eframe::egui::{self, ColorImage, TextureHandle, Ui};
use zeroize::{Zeroize, Zeroizing};

use crate::autolock::{Situation, should_lock};
use crate::clip::Clip;
use crate::{files, theme};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Logins,
    Photos,
    Documents,
    Settings,
}

/// Les champs secrets des formulaires, effacés de la mémoire dès qu'ils ont servi.
#[derive(Default)]
pub struct Form {
    pub current: String,
    pub password: String,
    pub again: String,
    pub code: String,
    pub use_code: bool,
}

impl Form {
    pub fn wipe(&mut self) {
        for s in [
            &mut self.current,
            &mut self.password,
            &mut self.again,
            &mut self.code,
        ] {
            s.zeroize();
        }
        self.use_code = false;
    }
}

/// Comment une photo arrive en grand.
#[derive(Clone, Copy)]
pub enum Entry {
    /// Depuis cet endroit de la grille.
    Grow(egui::Rect),
    /// Depuis la droite (1) ou la gauche (-1).
    Slide(f32),
}

pub struct Viewer {
    pub entry: Entry,
    pub id: String,
    pub loading: Option<Receiver<Result<ColorImage>>>,
    pub image: Option<TextureHandle>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Column {
    Name,
    Category,
    Expires,
    Size,
}

/// Le document choisi dans le tableau.
pub struct ItemEdit {
    pub item: Item,
    pub date: String,
}

/// Les petites fenêtres des Réglages.
#[derive(Clone, Copy, PartialEq)]
pub enum Sheet {
    Password,
    Recovery,
}

pub enum Confirm {
    Login(String),
    Item(String),
}

/// Tout ce qui n'existe que coffre ouvert : verrouiller = jeter cette structure.
pub struct Session {
    pub vault: Vault,
    pub tab: Tab,
    pub search: String,
    pub draft: Option<Login>,
    /// La fiche affichée est en cours de modification.
    pub editing: bool,
    pub reveal: bool,
    pub gen_len: usize,
    pub gen_symbols: bool,
    pub thumbs: HashMap<String, Option<TextureHandle>>,
    /// Largeur / hauteur de chaque photo, pour composer les rangées.
    pub ratios: HashMap<String, f32>,
    /// Colonne de tri des documents, et si l'ordre est inversé.
    pub sort: (Column, bool),
    /// Description de la photo sous la souris.
    pub hovered: Option<String>,
    /// Quand la porte a commencé à s'ouvrir.
    pub opened_at: Option<f64>,
    pub viewer: Option<Viewer>,
    pub edit: Option<ItemEdit>,
    pub confirm: Option<Confirm>,
    pub sheet: Option<Sheet>,
    /// Ouvert avec la clé de secours : nouveau mot de passe obligatoire.
    pub must_change: bool,
}

impl Session {
    fn new(vault: Vault, must_change: bool) -> Self {
        Self {
            vault,
            tab: Tab::Logins,
            search: String::new(),
            draft: None,
            editing: false,
            reveal: false,
            gen_len: 20,
            gen_symbols: true,
            thumbs: HashMap::new(),
            ratios: HashMap::new(),
            sort: (Column::Expires, false),
            hovered: None,
            opened_at: None,
            viewer: None,
            edit: None,
            confirm: None,
            sheet: None,
            must_change,
        }
    }

    /// La fiche en cours contient-elle des changements non enregistrés ?
    pub fn dirty(&self) -> bool {
        let Some(d) = &self.draft else { return false };
        match self.vault.index().logins.iter().find(|l| l.id == d.id) {
            Some(saved) => saved != d,
            None => *d != Login::default(),
        }
    }
}

pub enum Done {
    Opened(Result<Vault>, bool),
    Created(Result<(Vault, Zeroizing<String>)>),
    Imported(Vec<Result<Item>>),
    Backup(Result<PathBuf>),
    Restored(Result<()>),
    /// Originaux effacés, et ceux qui sont restés (avec la raison).
    Retired { moved: usize, kept: Vec<String>, cloud: bool },
    PutBack(Item, Result<PathBuf>),
    Exported(Result<PathBuf>),
    Outside(Result<()>),
}

pub enum Pick {
    Import(Kind),
    Backup,
    Restore,
    Export(String),
    PutBack(String),
}

pub type After = Box<dyn FnOnce(&mut App, &egui::Context)>;

pub struct App {
    pub dir: PathBuf,
    pub kdf: Kdf,
    pub session: Option<Session>,
    pub form: Form,
    /// Clé de secours à montrer (et à faire recopier) maintenant.
    pub code: Option<Zeroizing<String>>,
    pub job: Option<(&'static str, Receiver<Done>)>,
    pub pick: Option<(Pick, Receiver<Vec<PathBuf>>)>,
    pub toast: Option<(String, bool, Instant)>,
    pub clip: Clip,
    /// Ce qui vient d'être copié, pour l'afficher sur place.
    pub copied: Option<(&'static str, Instant)>,
    pub last_action: Instant,
    /// Actions demandées pendant le dessin, faites juste après.
    pub after: Vec<After>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf, kdf: Kdf) -> Self {
        theme::install(&cc.egui_ctx);
        #[cfg(not(test))]
        crate::titlebar::install_on(cc);
        // Restes d'un plantage : copies déchiffrées à effacer.
        files::wipe_opened(&dir);
        // Un battement par seconde, même fenêtre réduite : verrouillage et presse-papiers.
        #[cfg(not(test))]
        {
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    ctx.request_repaint();
                }
            });
        }
        Self {
            dir,
            kdf,
            session: None,
            form: Form::default(),
            code: None,
            job: None,
            pick: None,
            toast: None,
            clip: Clip::default(),
            copied: None,
            last_action: Instant::now(),
            after: Vec::new(),
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), false, Instant::now()));
    }

    pub fn fail(&mut self, e: impl std::fmt::Display) {
        self.toast = Some((e.to_string(), true, Instant::now()));
    }

    /// Montre l'erreur, ou renvoie la valeur.
    pub fn ok<T>(&mut self, r: Result<T>) -> Option<T> {
        r.map_err(|e| self.fail(format!("{e:#}"))).ok()
    }

    pub fn start(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        work: impl FnOnce() -> Done + Send + 'static,
    ) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.job = Some((label, rx));
    }

    /// Fenêtre Windows de choix de fichier, dans un thread : le verrouillage continue de tourner.
    pub fn ask_path(&mut self, ctx: &egui::Context, pick: Pick, name: Option<String>) {
        if self.pick.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let mode = match pick {
            Pick::Import(_) => 0,
            Pick::Backup | Pick::Restore => 1,
            Pick::Export(_) | Pick::PutBack(_) => 2,
        };
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new();
            let paths = match mode {
                0 => d.pick_files().unwrap_or_default(),
                1 => d.pick_folder().into_iter().collect(),
                _ => d
                    .set_file_name(name.unwrap_or_default())
                    .save_file()
                    .into_iter()
                    .collect(),
            };
            let _ = tx.send(paths);
            ctx.request_repaint();
        });
        self.pick = Some((pick, rx));
    }

    pub fn lock(&mut self, ctx: &egui::Context) {
        if let Some(mut s) = self.session.take() {
            self.commit_edit(&mut s);
            // Une fiche en cours n'est jamais perdue, et n'écrase pas l'originale.
            if s.dirty()
                && let Some(mut d) = s.draft.take()
            {
                d.id.clear();
                d.title = format!("{} (brouillon)", d.title).trim().into();
                let saved = s.vault.save_login(d);
                self.ok(saved);
            }
        }
        if self.code.take().is_some() {
            self.fail("Clé de secours non confirmée : crées-en une nouvelle dans Réglages.");
        }
        self.form.wipe();
        self.pick = None;
        if !files::wipe_opened(&self.dir) {
            self.fail(
                "Un document est encore ouvert dans une autre appli : ferme-la, \
                 sa copie sera effacée au prochain verrouillage ou démarrage.",
            );
        }
        // egui garde l'historique d'annulation des champs de texte.
        ctx.data_mut(|d| d.clear());
    }

    pub fn import(&mut self, ctx: &egui::Context, kind: Kind, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let Some(s) = &self.session else { return };
        let store = s.vault.store().clone();
        let known = s.vault.index().items.clone();
        self.start(ctx, "Chiffrement des fichiers…", move || {
            Done::Imported(paths.iter().map(|p| files::import(&store, kind, p, &known)).collect())
        });
    }

    /// Les fiches sont enregistrées : on peut effacer les originaux, après comparaison.
    fn retire(&mut self, ctx: &egui::Context, items: Vec<Item>, errors: Vec<String>) {
        let Some(s) = &self.session else { return };
        let store = s.vault.store().clone();
        self.start(ctx, "Retrait des originaux…", move || {
            let (mut moved, mut kept, mut cloud) = (0, errors, false);
            for i in items {
                match store.retire_original(&i) {
                    Ok(()) => {
                        moved += 1;
                        cloud |= i.origin.as_deref().is_some_and(files::in_onedrive);
                    }
                    Err(e) => kept.push(format!(
                        "{} est dans le coffre, mais l'original est resté à sa place ({e:#})",
                        i.name
                    )),
                }
            }
            Done::Retired { moved, kept, cloud }
        });
    }

    /// Sort un fichier du coffre : à sa place, ou à `to` si on ne la connaît pas.
    pub fn put_back(&mut self, ctx: &egui::Context, id: &str, to: Option<PathBuf>) {
        let Some(s) = &self.session else { return };
        let Some(item) = s.vault.index().items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        let Some(path) = to.or_else(|| item.origin.as_ref().map(PathBuf::from)) else {
            self.say("Son emplacement d'origine n'est pas connu : choisis où le remettre.");
            return self.ask_path(ctx, Pick::PutBack(item.id), Some(item.name));
        };
        let store = s.vault.store().clone();
        self.start(ctx, "Remise en place…", move || {
            let r = store.write_out(&item, &path);
            Done::PutBack(item, r)
        });
    }

    fn picked(&mut self, ctx: &egui::Context, pick: Pick, paths: Vec<PathBuf>) {
        let Some(first) = paths.first().cloned() else {
            return;
        };
        if let Pick::Restore = pick {
            let dir = self.dir.clone();
            return self.start(ctx, "Restauration…", move || {
                Done::Restored(coffre_core::restore(&first, &dir))
            });
        }
        let Some(s) = &self.session else { return };
        let store = s.vault.store().clone();
        match pick {
            Pick::Import(kind) => self.import(ctx, kind, paths),
            Pick::Backup => {
                let name = chrono::Local::now()
                    .format("Coffre-sauvegarde-%Y-%m-%d-%Hh%M%S")
                    .to_string();
                self.start(ctx, "Sauvegarde et vérification…", move || {
                    Done::Backup(store.backup(&first, &name))
                });
            }
            Pick::Export(id) => {
                if let Some(item) = s.vault.index().items.iter().find(|i| i.id == id).cloned() {
                    self.start(ctx, "Export…", move || {
                        Done::Exported(store.write_out(&item, &first))
                    });
                }
            }
            Pick::PutBack(id) => self.put_back(ctx, &id, Some(first)),
            Pick::Restore => {}
        }
    }

    fn finished(&mut self, ctx: &egui::Context, done: Done) {
        self.last_action = Instant::now();
        match done {
            Done::Opened(r, must_change) => {
                self.form.password.zeroize();
                if let Some(v) = self.ok(r) {
                    self.form.wipe();
                    self.toast = None;
                    if let Some(t) = crate::views::deadline(&v.index().items) {
                        self.say(t);
                    }
                    self.session = Some(Session::new(v, must_change));
                }
            }
            Done::Created(r) => {
                if let Some((v, code)) = self.ok(r) {
                    self.form.wipe();
                    self.toast = None;
                    self.session = Some(Session::new(v, false));
                    self.code = Some(code);
                }
            }
            Done::Imported(results) => {
                let (mut items, mut errors) = (Vec::new(), Vec::new());
                for r in results {
                    match r {
                        Ok(i) => items.push(i),
                        Err(e) => errors.push(format!("{e:#}")),
                    }
                }
                let Some(s) = &mut self.session else { return };
                let added = s.vault.add_items(items.clone());
                if self.ok(added).is_some() {
                    self.retire(ctx, items, errors);
                }
            }
            Done::Retired { moved, kept, cloud } => {
                let mut text = match moved {
                    0 => String::new(),
                    1 => "Fichier déplacé dans le coffre.".into(),
                    n => format!("{n} fichiers déplacés dans le coffre."),
                };
                if cloud {
                    text += " OneDrive en garde une copie dans sa corbeille en ligne : pense à la vider.";
                }
                if kept.is_empty() {
                    self.say(text);
                } else {
                    self.fail(format!("{text} À vérifier : {}.", kept.join(" ; ")).trim());
                }
            }
            Done::PutBack(item, r) => match r {
                Ok(path) => {
                    let Some(s) = &mut self.session else { return };
                    s.thumbs.remove(&item.id);
                    let removed = s.vault.remove_item(&item.id);
                    if self.ok(removed).is_some() {
                        self.say(format!("Remis à sa place : {}", path.display()));
                    }
                }
                Err(e) => {
                    self.fail(format!("{e:#}. Le fichier est toujours dans le coffre : choisis un autre dossier."));
                    self.ask_path(ctx, Pick::PutBack(item.id), Some(item.name));
                }
            },
            Done::Backup(r) => {
                if let Some(p) = self.ok(r) {
                    if let Some(s) = &mut self.session {
                        let now = coffre_core::to_millis(std::time::SystemTime::now());
                        let noted = s.vault.edit(|ix| ix.last_backup = now);
                        self.ok(noted);
                    }
                    self.say(format!("Sauvegarde vérifiée : {}", p.display()));
                }
            }
            Done::Restored(r) => {
                if self.ok(r).is_some() {
                    self.say("Coffre restauré. Ouvre-le avec son mot de passe.");
                }
            }
            Done::Exported(r) => {
                if let Some(p) = self.ok(r) {
                    self.say(format!("Copie NON chiffrée enregistrée : {}", p.display()));
                }
            }
            Done::Outside(r) => {
                if self.ok(r).is_some() {
                    self.say("Copie temporaire ouverte : elle sera effacée au verrouillage.");
                }
            }
        }
    }
}

impl eframe::App for App {
    /// Tourne aussi quand la fenêtre est réduite, contrairement à `ui`.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.clip.tick();
        if let Some((_, rx)) = &self.job {
            match rx.try_recv() {
                Ok(done) => {
                    self.job = None;
                    self.finished(ctx, done);
                }
                Err(TryRecvError::Disconnected) => {
                    self.job = None;
                    self.fail("L'opération s'est interrompue.");
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some((_, rx)) = &self.pick {
            match rx.try_recv() {
                Ok(paths) => {
                    let (pick, _) = self.pick.take().unwrap();
                    self.picked(ctx, pick, paths);
                }
                Err(TryRecvError::Disconnected) => self.pick = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(s) = &self.session
            && self.job.is_none()
        {
            let (focused, minimized) =
                ctx.input(|i| (i.viewport().focused, i.viewport().minimized));
            let now = Situation {
                idle: self.last_action.elapsed(),
                focused: focused.unwrap_or(true),
                minimized: minimized.unwrap_or(false),
                viewing_photo: s.viewer.is_some(),
            };
            if should_lock(&now) {
                self.lock(ctx);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if ui.input(|i| !i.events.is_empty()) {
            self.last_action = Instant::now();
        }
        self.show(ui);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.clip.clear();
        self.lock(&egui::Context::default());
    }
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;
