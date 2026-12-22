//! Les écrans.

mod gate;
mod items;
pub(crate) use items::deadline;
mod logins;
mod settings;
pub mod setup;

use std::time::Duration;

use coffre_core::Kind;
use eframe::egui::{
    self, Align, Align2, CentralPanel, Color32, Frame, Key, Layout, Margin, Modifiers, Panel, Rect,
    RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::app::{App, Pick, Session, Tab};
use crate::motion::{self, appear, ease, glide, toward};
use crate::theme::*;
use crate::titlebar;
use crate::widgets::*;

const BAR: f32 = 44.0;

fn matches(search: &str, fields: &[&str]) -> bool {
    let s = search.trim().to_lowercase();
    s.is_empty() || fields.iter().any(|f| f.to_lowercase().contains(&s))
}

/// Dernière sauvegarde, en mots, et si c'est préoccupant.
fn backup_state(s: &Session) -> (String, bool) {
    let ix = s.vault.index();
    let Some(ms) = ix.last_backup else {
        return ("Jamais sauvegardé".into(), !(ix.items.is_empty() && ix.logins.is_empty()));
    };
    match (chrono::Utc::now().timestamp_millis() - ms).max(0) / 86_400_000 {
        0 => ("Sauvegardé aujourd'hui".into(), false),
        1 => ("Sauvegardé hier".into(), false),
        d => (format!("Sauvegardé il y a {d} jours"), d > 30),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Caption {
    Close,
    Maximize,
    Minimize,
}

/// Les trois boutons de fenêtre, comme ceux de Windows 11.
fn caption(ui: &mut Ui, kind: Caption) -> egui::Response {
    let label = match kind {
        Caption::Close => "Fermer la fenêtre",
        Caption::Maximize => "Agrandir",
        Caption::Minimize => "Réduire",
    };
    let (rect, r) = ui.allocate_exact_size(vec2(46.0, BAR), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let p = ui.painter();
    let mut fg = MUTED;
    if r.hovered() {
        let close = kind == Caption::Close;
        p.rect_filled(rect, 0.0, if close { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { SELECTED });
        fg = if close { Color32::WHITE } else { TEXT };
    }
    // Alignés sur les pixels pour rester nets.
    let ppp = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp + 0.5 / ppp;
    let c = pos2(snap(rect.center().x), snap(rect.center().y));
    let (s, h) = (Stroke::new(1.0, fg), 5.0);
    match kind {
        Caption::Minimize => {
            p.line_segment([c - vec2(h, 0.0), c + vec2(h, 0.0)], s);
        }
        Caption::Maximize if titlebar::is_maximized() => {
            let front = Rect::from_min_size(c + vec2(-h, 2.0 - h), vec2(8.0, 8.0));
            p.rect_stroke(front, 1.0, s, StrokeKind::Middle);
            p.line(vec![c + vec2(2.0 - h, -h), c + vec2(h, -h), c + vec2(h, h - 2.0)], s);
        }
        Caption::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, vec2(2.0 * h, 2.0 * h)), 1.0, s, StrokeKind::Middle);
        }
        Caption::Close => {
            p.line_segment([c - vec2(h, h), c + vec2(h, h)], s);
            p.line_segment([c + vec2(-h, h), c + vec2(h, -h)], s);
        }
    }
    r
}

/// La barre du haut, qui est aussi la barre de titre. `left` et `right` ajoutent à la liste les
/// zones cliquables ; tout le reste déplace la fenêtre.
fn top_bar(
    ui: &mut Ui,
    ruled: bool,
    left: impl FnOnce(&mut Ui, &mut Vec<Rect>),
    right: impl FnOnce(&mut Ui, &mut Vec<Rect>),
) {
    let mut zones = Vec::new();
    Panel::top("barre")
        .exact_size(BAR)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(BG))
        .show(ui, |ui| {
            let bar = ui.max_rect();
            if ruled {
                ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, LINE));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if titlebar::active() {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for kind in [Caption::Close, Caption::Maximize, Caption::Minimize] {
                        if kind == Caption::Maximize && titlebar::fixed_size() {
                            continue;
                        }
                        let r = caption(ui, kind);
                        zones.push(r.rect);
                        if r.clicked() {
                            match kind {
                                Caption::Close => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                                Caption::Maximize => titlebar::toggle_maximize(),
                                Caption::Minimize => titlebar::minimize(),
                            }
                        }
                    }
                }
                ui.add_space(18.0);
                ui.spacing_mut().item_spacing.x = 22.0;
                right(ui, &mut zones);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(20.0);
                    ui.spacing_mut().item_spacing.x = 24.0;
                    left(ui, &mut zones);
                });
            });
        });
    if titlebar::active() {
        let k = ui.ctx().pixels_per_point();
        titlebar::set_zones(
            (BAR * k) as i32,
            zones
                .iter()
                .map(|r| [r.min.x * k, r.min.y * k, r.max.x * k, r.max.y * k].map(|v| v.round() as i32))
                .collect(),
        );
    }
}

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        if self.session.as_ref().is_some_and(|s| !s.must_change) && self.code.is_none() {
            return self.main_screen(ui);
        }
        top_bar(ui, false, |_, _| {}, |_, _| {});
        if self.code.is_some() {
            self.recovery_screen(ui);
        } else if self.session.is_some() {
            self.new_password_screen(ui);
        } else if coffre_core::exists(&self.dir) {
            self.locked_screen(ui);
        } else {
            self.welcome_screen(ui);
        }
    }

    fn main_screen(&mut self, ui: &mut Ui) {
        // Sortie de `self` le temps de dessiner, pour emprunter les deux séparément.
        let Some(mut s) = self.session.take() else { return };
        let now = ui.input(|i| i.time);
        let opened = *s.opened_at.get_or_insert(now);
        if self.job.is_some() {
            ui.disable();
        }
        let (mut lock, find) = ui.input_mut(|i| {
            (i.consume_key(Modifiers::CTRL, Key::L), i.consume_key(Modifiers::CTRL, Key::F))
        });
        let mut backup = false;
        if s.viewer.is_some() {
            self.viewer(ui, &mut s, &mut backup);
        } else {
            self.tabs(ui, &mut s, &mut lock, find);
            self.status(ui, &s, &mut backup);
            let frame = Frame::new().fill(BG);
            CentralPanel::default().frame(frame).show(ui, |ui| {
                ui.set_opacity(ease(appear(ui, "contenu", s.tab as u8, 0.2)));
                match s.tab {
                    Tab::Logins => self.logins(ui, &mut s),
                    Tab::Photos => self.photos(ui, &mut s),
                    Tab::Documents => self.documents(ui, &mut s),
                    Tab::Settings => self.settings(ui, &mut s, &mut backup),
                }
            });
        }
        self.dropped(ui, &mut s);
        if s.confirm.is_some() {
            self.confirm(ui, &mut s);
        }
        if s.sheet.is_some() {
            self.sheet(ui, &mut s);
        }
        self.session = Some(s);
        // Ce qui a besoin de la session dans `self`.
        for a in std::mem::take(&mut self.after) {
            a(self, ui.ctx());
        }
        if backup {
            self.ask_path(ui.ctx(), Pick::Backup, None);
        }
        if lock {
            self.lock(ui.ctx());
        }
        if motion::enabled() {
            gate::doors(ui, ((now - opened) / 0.45) as f32);
        }
    }

    fn tabs(&mut self, ui: &mut Ui, s: &mut Session, lock: &mut bool, find: bool) {
        let mut go = None;
        let (tab, mut add) = (s.tab, false);
        let mut search = std::mem::take(&mut s.search);
        top_bar(
            ui,
            true,
            |ui, zones| {
                let mut under = Rect::NOTHING;
                for (t, name) in [
                    (Tab::Logins, "Mots de passe"),
                    (Tab::Photos, "Photos"),
                    (Tab::Documents, "Documents"),
                    (Tab::Settings, "Réglages"),
                ] {
                    let on = t == tab;
                    let w = width_of(ui, name, text(13.5));
                    let (rect, r) = hit(ui, vec2(w, BAR), name);
                    zones.push(rect.expand2(vec2(12.0, 0.0)));
                    let c = MUTED.lerp_to_gamma(TEXT, toward(ui, r.id, on || r.hovered()));
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, text(13.5), c);
                    if on {
                        under = rect;
                    }
                    if r.clicked() && !on {
                        go = Some(t);
                    }
                }
                // Le trait glisse d'un onglet à l'autre.
                let under = glide(ui, "trait", under, 0.22);
                ui.painter().hline(under.x_range(), under.bottom() - 0.5, Stroke::new(1.0, TEXT));
            },
            |ui, zones| {
                let r = link(ui, "Verrouiller").on_hover_text("Ctrl+L");
                zones.push(r.rect);
                *lock |= r.clicked();
                if tab == Tab::Settings {
                    return;
                }
                let r = link(ui, if tab == Tab::Logins { "Nouveau" } else { "Ajouter" });
                zones.push(r.rect);
                add = r.clicked();
                let r = ui.add(
                    TextEdit::singleline(&mut search)
                        .hint_text(RichText::new("Rechercher").color(FAINT))
                        .margin(Margin::symmetric(9, 5))
                        .desired_width(168.0),
                );
                zones.push(r.rect);
                if find {
                    r.request_focus();
                }
            },
        );
        s.search = search;
        if add {
            match tab {
                Tab::Logins => self.open_login(s, Default::default()),
                Tab::Photos => self.ask_path(ui.ctx(), Pick::Import(Kind::Photo), None),
                _ => self.ask_path(ui.ctx(), Pick::Import(Kind::Document), None),
            }
        }
        if let Some(t) = go
            && self.commit_edit(s)
        {
            s.edit = None;
            s.tab = t;
            s.search.clear();
        }
    }

    /// La ligne du bas : ce qui se passe, sinon ce qu'on regarde ; à droite, la sauvegarde.
    fn status(&mut self, ui: &mut Ui, s: &Session, backup: &mut bool) {
        let about = match s.tab {
            Tab::Logins | Tab::Settings => String::new(),
            Tab::Photos => s.hovered.clone().unwrap_or_else(|| items::summary(s, Kind::Photo)),
            Tab::Documents => items::summary(s, Kind::Document),
        };
        self.status_line(ui, s, &about, backup);
    }

    fn status_line(&mut self, ui: &mut Ui, s: &Session, about: &str, backup: &mut bool) {
        let mut dismiss = false;
        Panel::bottom("etat")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 6)))
            .show(ui, |ui| {
                let top = ui.max_rect().top() - 6.0;
                let all = ui.ctx().content_rect().x_range();
                let p = ui.painter().with_clip_rect(ui.ctx().content_rect());
                p.hline(all, top + 0.5, Stroke::new(1.0, LINE));
                ui.horizontal_top(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        let (state, worry) = backup_state(s);
                        let w = width_of(ui, &state, text(12.5));
                        let (rect, r) = hit(ui, vec2(w, 20.0), &state);
                        let c = if r.hovered() || worry { TEXT } else { FAINT };
                        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, &state, text(12.5), c);
                        *backup |= r.on_hover_text("Sauvegarder maintenant").clicked();
                        ui.add_space(24.0);
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            let say = |ui: &mut Ui, t: &str, c| {
                                ui.add(egui::Label::new(RichText::new(t).size(12.5).color(c)).wrap().sense(Sense::click()))
                            };
                            ui.add_space(2.0);
                            if let Some((label, _)) = &self.job {
                                say(ui, label, TEXT);
                                gate::sweep(ui, all, top + 0.5);
                            } else if let Some((t, error, at)) = &self.toast {
                                let seen = ease(appear(ui, "message", at, 0.25));
                                let c = if *error { RED } else { TEXT };
                                let r = say(ui, t, FAINT.gamma_multiply(0.0).lerp_to_gamma(c, seen));
                                dismiss = r.on_hover_text("Cliquer pour effacer").clicked()
                                    || (!error && at.elapsed() > Duration::from_secs(8));
                            } else {
                                say(ui, about, FAINT);
                            }
                        });
                    });
                });
            });
        if dismiss {
            self.toast = None;
        }
    }

    /// Fichiers glissés sur la fenêtre, depuis n'importe quel onglet.
    fn dropped(&mut self, ui: &mut Ui, s: &mut Session) {
        let (hover, paths) = ui.input(|i| {
            let paths: Vec<_> = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect();
            (!i.raw.hovered_files.is_empty(), paths)
        });
        let kind = match s.tab {
            Tab::Photos => Kind::Photo,
            Tab::Documents => Kind::Document,
            _ if !paths.is_empty() && paths.iter().all(|p| crate::files::looks_like_photo(p)) => Kind::Photo,
            _ => Kind::Document,
        };
        if !paths.is_empty() {
            s.tab = if kind == Kind::Photo { Tab::Photos } else { Tab::Documents };
            self.after.push(Box::new(move |app, ctx| app.import(ctx, kind, paths)));
        }
        if hover {
            let area = ui.ctx().content_rect();
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("depot")));
            p.rect_filled(area, 0.0, BG.gamma_multiply(0.92));
            p.rect_stroke(area.shrink(12.0), 4.0, Stroke::new(1.0, MUTED), StrokeKind::Inside);
            p.text(area.center(), Align2::CENTER_CENTER, "Déposer pour enfermer dans le coffre", text(15.0), TEXT);
        }
    }
}
