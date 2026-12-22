use eframe::egui::{Frame, Key, Margin, RichText, ScrollArea, Ui};

use super::backup_state;
use crate::app::{App, Session, Sheet};
use crate::theme::*;
use crate::widgets::*;

fn section(ui: &mut Ui, head: &str, about: &str, label: &str) -> bool {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(RichText::new(head).font(strong(13.5)).color(TEXT));
    muted(ui, about);
    ui.add_space(6.0);
    let clicked = secondary(ui, label).clicked();
    ui.add_space(30.0);
    clicked
}

impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui, s: &mut Session, backup: &mut bool) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: 20, right: 20, top: 26, bottom: 20 }).show(ui, |ui| {
                ui.set_width(ui.available_width().min(480.0));
                let (state, _) = backup_state(s);
                *backup |= section(
                    ui,
                    "Sauvegarde",
                    &format!(
                        "{state}. Tes fichiers n'existent que dans ce coffre : garde une copie, \
                         chiffrée elle aussi, sur une clé USB ou un disque externe."
                    ),
                    "Sauvegarder",
                );
                if section(ui, "Mot de passe maître", "Celui qui ouvre le coffre.", "Changer") {
                    s.sheet = Some(Sheet::Password);
                }
                if section(
                    ui,
                    "Clé de secours",
                    "À renouveler si tu l'as perdue ou si quelqu'un l'a vue. L'ancienne n'ouvrira plus ce coffre.",
                    "Renouveler",
                ) {
                    s.sheet = Some(Sheet::Recovery);
                }
                ui.label(RichText::new("Emplacement").font(strong(13.5)).color(TEXT));
                muted(ui, &format!("{}. Ne déplace rien dans ce dossier.", self.dir.display()));
            });
        });
    }

    pub(super) fn sheet(&mut self, ui: &mut Ui, s: &mut Session) {
        let Some(sheet) = s.sheet else { return };
        let mut close = ui.input(|i| i.key_pressed(Key::Escape));
        modal(ui, "reglage", 330.0, |ui| {
            let password = sheet == Sheet::Password;
            heading(ui, if password { "Changer le mot de passe" } else { "Renouveler la clé de secours" });
            ui.add_space(8.0);
            field(ui, "Mot de passe actuel", &mut self.form.current, true);
            if password {
                close |= self.new_password_fields(ui, s);
            } else if primary(ui, "Créer la nouvelle clé").clicked() {
                let r = s
                    .vault
                    .check_current_password(&self.form.current)
                    .and_then(|_| s.vault.renew_recovery());
                self.code = self.ok(r);
                close |= self.code.is_some();
            }
            ui.add_space(4.0);
            close |= link(ui, "Annuler").clicked();
            self.sheet_message(ui);
        });
        if close {
            self.form.wipe();
            s.sheet = None;
        }
    }
}
