//! La petite fenêtre qui installe ou retire l'appli.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use anyhow::Result;
use eframe::egui::{self, CentralPanel, Frame, Margin, RichText, Stroke, Ui, ViewportCommand};

use super::{gate::sweep, top_bar};
use crate::install::{self, Places};
use crate::motion::{appear, ease};
use crate::theme::{self, *};
use crate::widgets::*;

enum Step {
    Ask,
    Working(Receiver<Result<PathBuf>>),
    Done(PathBuf),
    Failed(String),
}

pub struct Setup {
    at: Places,
    vault: PathBuf,
    removing: bool,
    desktop: bool,
    step: Step,
}

impl Setup {
    pub fn new(cc: &eframe::CreationContext<'_>, at: Places, vault: PathBuf, removing: bool) -> Self {
        theme::install(&cc.egui_ctx);
        #[cfg(not(test))]
        crate::titlebar::install_on(cc);
        // Mise à jour : on respecte le choix d'avant.
        let desktop = !at.installed() || at.has_desktop_link();
        Self { at, vault, removing, desktop, step: Step::Ask }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (at, desktop, removing, ctx) = (self.at.clone(), self.desktop, self.removing, ctx.clone());
        std::thread::spawn(move || {
            let r = if removing {
                install::uninstall(&at).map(|_| at.exe())
            } else {
                std::env::current_exe().map_err(Into::into).and_then(|me| install::install(&at, &me, desktop))
            };
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.step = Step::Working(rx);
    }

    fn body(&mut self, ui: &mut Ui) {
        let update = !self.removing && self.at.installed();
        let (title, about) = match (&self.step, self.removing) {
            (Step::Done(_), true) => ("Coffre est désinstallé", String::new()),
            (Step::Done(_), false) => ("Coffre est installé", "Tu le trouveras dans le menu Démarrer.".into()),
            (_, true) => (
                "Désinstaller Coffre",
                format!(
                    "Tes fichiers restent chiffrés dans {}. Sans l'appli tu ne pourras plus les \
                     lire : remets d'abord à leur place ceux dont tu as besoin.",
                    self.vault.display()
                ),
            ),
            (_, false) if update => ("Mettre à jour Coffre", "Ton coffre et son contenu ne changent pas.".into()),
            _ => ("Installer Coffre", "Pour ton compte Windows, sans droits administrateur.".into()),
        };
        heading(ui, title);
        ui.add_space(2.0);
        muted(ui, &about);
        ui.add_space(12.0);
        let ctx = ui.ctx().clone();
        let close = || ctx.send_viewport_cmd(ViewportCommand::Close);
        match &self.step {
            Step::Working(_) => {
                let y = ui.cursor().top() + 14.0;
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, LINE));
                sweep(ui, ui.max_rect().x_range(), y);
            }
            Step::Done(exe) => {
                let exe = exe.clone();
                if self.removing {
                    if secondary(ui, "Fermer").clicked() {
                        close();
                    }
                } else if primary(ui, "Ouvrir Coffre").clicked() {
                    match std::process::Command::new(exe).spawn() {
                        Ok(_) => close(),
                        Err(e) => self.step = Step::Failed(e.to_string()),
                    }
                }
            }
            Step::Ask | Step::Failed(_) => {
                if let Step::Failed(e) = &self.step {
                    ui.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
                    ui.add_space(4.0);
                }
                if !self.removing {
                    ui.checkbox(&mut self.desktop, "Raccourci sur le Bureau");
                    ui.add_space(8.0);
                }
                let go = ui
                    .horizontal(|ui| {
                        if !self.removing {
                            return primary(ui, if update { "Mettre à jour" } else { "Installer" }).clicked();
                        }
                        let go = secondary(ui, "Désinstaller").clicked();
                        if secondary(ui, "Garder").clicked() {
                            close();
                        }
                        go
                    })
                    .inner;
                if go {
                    self.start(&ctx);
                }
            }
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if let Step::Working(rx) = &self.step
            && let Ok(r) = rx.try_recv()
        {
            self.step = match r {
                Ok(exe) => Step::Done(exe),
                Err(e) => Step::Failed(format!("{e:#}")),
            };
        }
        top_bar(ui, false, |_, _| {}, |_, _| {});
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 40, right: 40, top: 14, bottom: 20 }))
            .show(ui, |ui| {
                let step = std::mem::discriminant(&self.step);
                ui.set_opacity(ease(appear(ui, "etape", step, 0.3)));
                self.body(ui);
            });
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.removing && matches!(self.step, Step::Done(_)) {
            let _ = install::erase_after_exit(&self.at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{accesskit::Role, vec2};
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn window_installs_then_removes() {
        let root = std::env::temp_dir().join(format!("coffre-fenetre-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/captures");
        std::fs::create_dir_all(&out).unwrap();
        for (removing, button, done) in [(false, "Installer", "Ouvrir Coffre"), (true, "Désinstaller", "Fermer")] {
            let at = Places::trial_for_tests(&root);
            let place = at.clone();
            let vault = PathBuf::from("C:\\Users\\moi\\Coffre");
            let mut h = Harness::builder()
                .with_size(vec2(480.0, 270.0))
                .build_eframe(move |cc| Setup::new(cc, place, vault, removing));
            h.run_steps(5);
            h.render().unwrap().save(out.join(format!("s-{}.png", if removing { 3 } else { 1 }))).unwrap();
            h.get_by_role_and_label(Role::Button, button).click();
            let t = std::time::Instant::now();
            while h.query_by_role_and_label(Role::Button, done).is_none() {
                h.run_steps(1);
                if let Step::Failed(e) = &h.state().step {
                    panic!("{e}");
                }
                assert!(t.elapsed().as_secs() < 20);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            h.run_steps(5);
            h.render().unwrap().save(out.join(format!("s-{}.png", if removing { 4 } else { 2 }))).unwrap();
            assert!(at.installed());
        }
        let _ = std::fs::remove_dir_all(root);
        let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey(r"Software\Coffre-essai");
    }
}
