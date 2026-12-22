//! Avant d'entrer. La fenêtre est une porte à deux battants : on tape le mot de passe sur la
//! jointure, et elle s'ouvre.

use coffre_core::{MIN_PASSWORD, Vault};
use eframe::egui::{
    self, Align2, CentralPanel, Frame, Key, Rangef, Rect, RichText, ScrollArea, Stroke,
    TextEdit, Ui, pos2, vec2,
};
use zeroize::Zeroizing;

use crate::app::{App, Done, Pick, Session};
use crate::motion::{appear, ease, shake};
use crate::theme::*;
use crate::widgets::*;

/// Les battants qui s'écartent. `t` va de 0 (fermé) à 1 (ouvert).
pub(super) fn doors(ui: &Ui, t: f32) {
    if t >= 1.0 {
        return;
    }
    // Départ lourd, arrivée douce.
    let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
    let all = ui.ctx().content_rect();
    let (mid, gap) = (all.center().y, e * all.height() / 2.0);
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("porte")));
    let edge = Stroke::new(1.0, MUTED);
    p.rect_filled(Rect::from_min_max(all.min, pos2(all.right(), mid - gap)), 0.0, BG);
    p.rect_filled(Rect::from_min_max(pos2(all.left(), mid + gap), all.max), 0.0, BG);
    p.hline(all.x_range(), mid - gap, edge);
    p.hline(all.x_range(), mid + gap, edge);
    ui.ctx().request_repaint();
}

/// Un reflet qui parcourt une ligne : ça travaille.
pub(super) fn sweep(ui: &Ui, x: Rangef, y: f32) {
    let t = (ui.input(|i| i.time) % 1.1) as f32 / 1.1;
    let len = x.span() * 0.22;
    let from = x.min - len + (x.span() + len) * t;
    let p = ui.painter().with_clip_rect(ui.ctx().content_rect());
    p.hline(from..=from + len, y, Stroke::new(1.0, TEXT));
    ui.ctx().request_repaint();
}

/// Une colonne étroite, un peu au-dessus du milieu.
fn column(ui: &mut Ui, width: f32, height: f32, f: impl FnOnce(&mut Ui)) {
    CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
        ui.set_opacity(ease(appear(ui, "colonne", width as u32, 0.3)));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(((ui.available_height() - height) * 0.42).max(10.0));
            ui.horizontal_top(|ui| {
                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(width);
                    f(ui);
                });
            });
        });
    });
}

impl App {
    /// L'erreur, à côté de ce qui l'a causée.
    fn inline_message(&self, ui: &mut Ui) {
        ui.add_space(6.0);
        if let Some((label, _)) = &self.job {
            muted(ui, label);
            ui.ctx().request_repaint();
        } else if let Some((t, error, _)) = &self.toast {
            let c = if *error { RED } else { TEXT };
            ui.add(egui::Label::new(RichText::new(t).color(c)).wrap());
        }
    }

    pub(super) fn welcome_screen(&mut self, ui: &mut Ui) {
        column(ui, 330.0, 360.0, |ui| {
            heading(ui, "Créer le coffre");
            muted(
                ui,
                "Un seul mot de passe à retenir. Quatre ou cinq mots sans rapport entre eux font \
                 une phrase facile à retenir et très difficile à deviner.",
            );
            ui.add_space(14.0);
            field(ui, "Mot de passe maître", &mut self.form.password, true);
            let last = field(ui, "Encore une fois", &mut self.form.again, true);
            let enter = last.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                if (primary(ui, "Créer le coffre").clicked() || enter) && self.new_password_ok() {
                    let (dir, kdf) = (self.dir.clone(), self.kdf);
                    let pw = Zeroizing::new(self.form.password.clone());
                    self.start(ui.ctx(), "Création du coffre…", move || {
                        Done::Created(Vault::create(&dir, &pw, kdf))
                    });
                }
                if link(ui, "Restaurer une sauvegarde").clicked() {
                    self.ask_path(ui.ctx(), Pick::Restore, None);
                }
            });
            self.inline_message(ui);
        });
    }

    /// Règles communes à la création et au changement de mot de passe.
    fn new_password_ok(&mut self) -> bool {
        if self.form.password.chars().count() < MIN_PASSWORD {
            self.fail(format!("Il faut au moins {MIN_PASSWORD} caractères."));
        } else if self.form.password != self.form.again {
            self.fail("Les deux mots de passe sont différents.");
        } else {
            return true;
        }
        false
    }

    pub(super) fn locked_screen(&mut self, ui: &mut Ui) {
        let with_code = self.form.use_code;
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
            let all = ui.ctx().content_rect();
            let (cx, mid) = (all.center().x, all.center().y);
            // Les battants se rejoignent : la jointure se trace depuis le milieu.
            let half = all.width() / 2.0 * ease(appear(ui, "jointure", 0, 0.6));
            ui.painter().hline(cx - half..=cx + half, mid, Stroke::new(1.0, LINE));
            ui.set_opacity(ease(appear(ui, "saisie", with_code, 0.35)));
            let refused = self.toast.as_ref().filter(|t| t.1).map(|t| t.2);
            let dx = refused.map_or(0.0, |at| shake(ui, at));
            if self.job.is_some() {
                sweep(ui, all.x_range(), mid);
            }
            let label = if with_code { "Clé de secours" } else { "Mot de passe maître" };
            let w = width_of(ui, label, text(13.5));
            let l = ui.put(
                Rect::from_center_size(pos2(cx, mid + 24.0), vec2(w + 4.0, 20.0)),
                egui::Label::new(RichText::new(label).color(MUTED)).extend(),
            );
            let value = if with_code { &mut self.form.code } else { &mut self.form.password };
            let r = ui
                .put(
                    Rect::from_min_max(pos2(cx - 330.0, mid - 52.0), pos2(cx + 330.0, mid - 6.0))
                        .translate(vec2(dx, 0.0)),
                    TextEdit::singleline(value)
                        .password(!with_code)
                        .frame(Frame::NONE)
                        .font(text(if with_code { 20.0 } else { 26.0 }))
                        .align(egui::Align2::CENTER_CENTER)
                        .desired_width(660.0),
                )
                .labelled_by(l.id);
            let typed = !value.is_empty();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            // Seulement si la fenêtre est active : sinon la demande se répète sans fin.
            if ui.input(|i| i.focused)
                && ui.memory(|m| m.focused().is_none())
                && self.job.is_none()
                && !r.lost_focus()
            {
                r.request_focus();
            }
            if r.changed() {
                self.toast = None;
            }
            let mut open = enter && typed;
            let below = pos2(cx, mid + 58.0);
            if self.job.is_some() {
                // Le reflet sur la jointure suffit.
            } else if let Some((t, error, _)) = &self.toast {
                let c = if *error { RED } else { TEXT };
                let g = ui.painter().layout(t.clone(), text(13.5), c, 460.0);
                ui.painter().galley(below - vec2(g.size().x / 2.0 - dx, 10.0), g, c);
            } else if typed {
                let rect = Rect::from_center_size(below, vec2(70.0, 28.0));
                let r = hit_at(ui, rect, "Ouvrir");
                let c = if r.hovered() { egui::Color32::WHITE } else { TEXT };
                ui.painter().text(below, Align2::CENTER_CENTER, "Ouvrir", strong(13.5), c);
                open |= r.clicked();
            }
            if open {
                let (dir, kdf) = (self.dir.clone(), self.kdf);
                let typed = if with_code { &self.form.code } else { &self.form.password };
                let secret = Zeroizing::new(typed.clone());
                self.start(ui.ctx(), "Ouverture…", move || {
                    let r = if with_code {
                        Vault::unlock_with_recovery(&dir, &secret, kdf)
                    } else {
                        Vault::unlock(&dir, &secret, kdf)
                    };
                    Done::Opened(r, with_code)
                });
            }
            let other = if with_code { "Utiliser le mot de passe" } else { "Mot de passe oublié" };
            let w = width_of(ui, other, text(13.0));
            let at = pos2(cx, all.bottom() - 34.0);
            let r = hit_at(ui, Rect::from_center_size(at, vec2(w + 12.0, 28.0)), other);
            let c = if r.hovered() { TEXT } else { FAINT };
            ui.painter().text(at, Align2::CENTER_CENTER, other, text(13.0), c);
            if r.clicked() {
                self.form.wipe();
                self.toast = None;
                self.form.use_code = !with_code;
            }
        });
    }

    pub(super) fn recovery_screen(&mut self, ui: &mut Ui) {
        let Some(code) = self.code.clone() else { return };
        column(ui, 430.0, 380.0, |ui| {
            heading(ui, "Clé de secours");
            muted(
                ui,
                "Écris-la sur papier : elle ouvre le coffre si tu oublies ton mot de passe, et elle \
                 ne sera plus jamais affichée. Sans l'un ni l'autre, tout est perdu.",
            );
            ui.add_space(22.0);
            // En deux lignes de 4 groupes, plus faciles à recopier.
            let (a, b) = code.split_at(20);
            for line in [a.trim_end_matches('-'), b] {
                ui.label(RichText::new(line.replace('-', "  ")).font(mono(23.0)).color(TEXT));
            }
            ui.add_space(22.0);
            field(ui, "Recopie les 4 derniers caractères", &mut self.form.code, false);
            if primary(ui, "C'est noté").clicked() {
                if self.form.code.trim().eq_ignore_ascii_case(&code[code.len() - 4..]) {
                    self.code = None;
                    self.form.wipe();
                    self.toast = None;
                } else {
                    self.fail("Ce ne sont pas les 4 derniers caractères.");
                }
            }
            self.inline_message(ui);
        });
    }

    pub(super) fn new_password_screen(&mut self, ui: &mut Ui) {
        let Some(mut s) = self.session.take() else { return };
        column(ui, 330.0, 300.0, |ui| {
            heading(ui, "Nouveau mot de passe");
            muted(ui, "La clé de secours que tu viens d'utiliser reste valable.");
            ui.add_space(14.0);
            self.new_password_fields(ui, &mut s);
            self.inline_message(ui);
        });
        self.session = Some(s);
    }

    /// `true` quand le mot de passe vient d'être changé.
    pub(super) fn new_password_fields(&mut self, ui: &mut Ui, s: &mut Session) -> bool {
        field(ui, "Nouveau mot de passe maître", &mut self.form.password, true);
        field(ui, "Encore une fois", &mut self.form.again, true);
        ui.add_space(4.0);
        if !primary(ui, "Changer le mot de passe").clicked() || !self.new_password_ok() {
            return false;
        }
        let checked = match s.must_change {
            true => Ok(()),
            false => s.vault.check_current_password(&self.form.current),
        };
        let done = checked.and_then(|_| s.vault.set_password(&self.form.password));
        if self.ok(done).is_none() {
            return false;
        }
        s.must_change = false;
        self.form.wipe();
        self.say("Mot de passe changé. Tes anciennes sauvegardes gardent l'ancien.");
        true
    }

    pub(super) fn sheet_message(&self, ui: &mut Ui) {
        self.inline_message(ui);
    }
}
