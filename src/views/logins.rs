use std::time::{Duration, Instant};

use coffre_core::{Login, generate_password};
use eframe::egui::{
    self, CentralPanel, Frame, Key, Margin, Modifiers, Panel, Rect, RichText, ScrollArea,
    TextEdit, Ui, pos2, vec2,
};

use super::matches;
use crate::app::{App, Confirm, Session};
use crate::motion::{appear, ease, glide, hover};
use crate::theme::*;
use crate::widgets::*;

/// Longueur × variété. Ne reconnaît pas les mots courants.
fn weak(p: &str) -> bool {
    let has = |f: fn(char) -> bool| p.chars().any(f);
    let set: f32 = [
        (has(|c| c.is_lowercase()), 26.0),
        (has(|c| c.is_uppercase()), 26.0),
        (has(|c| c.is_numeric()), 10.0),
        (has(|c| !c.is_alphanumeric()), 20.0),
    ]
    .iter()
    .filter(|v| v.0)
    .map(|v| v.1)
    .sum();
    !p.is_empty() && (p.chars().count() as f32) * set.max(1.0).log2() < 60.0
}

/// Seulement des adresses web : jamais un programme ou un fichier.
fn web_address(url: &str) -> Option<String> {
    let u = url.trim();
    match u.split_once("://") {
        Some(("http" | "https", _)) => Some(u.into()),
        Some(_) => None,
        None => (u.contains('.') && !u.contains([' ', '\\', ':'])).then(|| format!("https://{u}")),
    }
}

impl App {
    fn copy(&mut self, value: &str, what: &'static str) {
        match self.clip.copy(value) {
            Ok(()) => self.copied = Some((what, Instant::now())),
            Err(e) => self.fail(format!("Copie impossible : {e}")),
        }
    }

    pub(super) fn open_login(&mut self, s: &mut Session, l: Login) {
        if s.dirty() {
            return self.fail("Enregistre ou annule d'abord la fiche en cours.");
        }
        s.editing = l.id.is_empty();
        s.draft = Some(l);
        s.reveal = false;
        self.copied = None;
    }

    pub(super) fn logins(&mut self, ui: &mut Ui, s: &mut Session) {
        let mut list: Vec<Login> = s
            .vault
            .index()
            .logins
            .iter()
            .filter(|l| matches(&s.search, &[&l.title, &l.username, &l.url]))
            .cloned()
            .collect();
        list.sort_by_key(|l| l.title.to_lowercase());
        if list.is_empty() && s.draft.is_none() {
            return blank(ui, if s.search.is_empty() { "Aucun mot de passe" } else { "Aucun résultat" });
        }
        let at = list.iter().position(|l| s.draft.as_ref().is_some_and(|d| d.id == l.id));
        let mut open = None;
        if !s.editing && ui.memory(|m| m.focused().is_none()) {
            open = arrow(ui, at, list.len());
            if let Some(i) = at
                && ui.input(|i| i.key_pressed(Key::Enter))
            {
                self.copy(&list[i].password, "Copier le mot de passe");
            }
        }
        Panel::left("fiches")
            .exact_size(300.0)
            .resizable(false)
            .frame(Frame::new().inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    selection(ui, "fiche choisie", at, 32.0, 0.0);
                    for (i, l) in list.iter().enumerate() {
                        let on = at == Some(i);
                        let (rect, r) = hit(ui, vec2(ui.available_width(), 32.0), &l.title);
                        if !on {
                            ui.painter().rect_filled(rect, 4.0, HOVER.gamma_multiply(hover(ui, &r)));
                        }
                        let (x, y, max) = (rect.left() + 12.0, rect.center().y, rect.width() - 24.0);
                        let w = line(ui, pos2(x, y), max, &l.title, text(13.5), TEXT);
                        if max - w > 50.0 {
                            line(ui, pos2(x + w + 10.0, y), max - w - 10.0, &l.username, text(13.0), FAINT);
                        }
                        if r.clicked() && !on {
                            open = Some(i);
                        }
                    }
                });
            });
        if let Some(l) = open.and_then(|i| list.get(i)) {
            self.open_login(s, l.clone());
        }
        CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            if s.draft.is_none() {
                return;
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let id = s.draft.as_ref().map(|d| &d.id);
                let t = ease(appear(ui, "fiche", (id, s.editing), 0.22));
                let left = 36 + (10.0 * (1.0 - t)).round() as i8;
                Frame::new().inner_margin(Margin { left, right: 36, top: 26, bottom: 26 }).show(ui, |ui| {
                    ui.multiply_opacity(t);
                    ui.set_width(ui.available_width().min(520.0));
                    if s.editing { self.login_form(ui, s) } else { self.login_card(ui, s) }
                });
            });
        });
    }

    /// Une valeur qu'on copie en cliquant dessus. `keep` : place laissée à droite.
    fn value(&mut self, ui: &mut Ui, label: &str, shown: RichText, hint: &'static str, keep: f32) -> (Rect, bool) {
        let (rect, r) = hit(ui, vec2(ui.available_width(), 34.0), hint);
        let done = self.copied.is_some_and(|(w, at)| w == hint && at.elapsed() < Duration::from_millis(1800));
        // Le fond déborde un peu à gauche, pour que le texte reste aligné avec le titre.
        let mut back = rect;
        back.min.x -= 10.0;
        // Un éclair à la copie, qui retombe sur la couleur du survol.
        let mut fill = HOVER.gamma_multiply(hover(ui, &r));
        if let Some((_, at)) = self.copied.filter(|_| done) {
            fill = FLASH.lerp_to_gamma(fill, ease(appear(ui, "copie", at, 0.6)));
        }
        ui.painter().rect_filled(back, 4.0, fill);
        let y = rect.center().y;
        line(ui, pos2(rect.left(), y), LABELS, label, text(13.5), MUTED);
        let word = if done { "Copié" } else { hint.split(' ').next().unwrap_or_default() };
        let right = rect.right() - 10.0 - keep;
        let max = right - rect.left() - LABELS - 60.0;
        let g = egui::WidgetText::from(shown.color(TEXT)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            max,
            egui::TextStyle::Body,
        );
        ui.painter().galley(pos2(rect.left() + LABELS, y - g.size().y / 2.0), g, TEXT);
        if r.hovered() || done {
            let w = width_of(ui, word, text(12.5));
            line(ui, pos2(right - w, y), w + 2.0, word, text(12.5), if done { TEXT } else { FAINT });
        }
        (rect, r.clicked())
    }

    fn login_card(&mut self, ui: &mut Ui, s: &mut Session) {
        let Some(d) = s.draft.clone() else { return };
        ui.spacing_mut().item_spacing.y = 0.0;
        heading(ui, &d.title);
        ui.add_space(14.0);
        if !d.username.is_empty() {
            let shown = RichText::new(&d.username);
            if self.value(ui, "Identifiant", shown, "Copier l'identifiant", 0.0).1 {
                self.copy(&d.username, "Copier l'identifiant");
            }
        }
        if !d.password.is_empty() {
            let shown = if s.reveal {
                // Les points laissent place aux lettres, de gauche à droite.
                let n = d.password.chars().count() as f32;
                let clear = (n * appear(ui, "devoile", &d.id, 0.35)).ceil() as usize;
                let letters = d.password.chars().enumerate();
                let shown: String = letters.map(|(i, c)| if i < clear { c } else { '•' }).collect();
                RichText::new(shown).font(mono(13.0))
            } else {
                RichText::new("•".repeat(12))
            };
            let word = if s.reveal { "Masquer" } else { "Afficher" };
            let w = width_of(ui, word, text(12.5));
            let (rect, copy) = self.value(ui, "Mot de passe", shown, "Copier le mot de passe", w + 18.0);
            let show = Rect::from_min_max(pos2(rect.right() - w - 18.0, rect.top()), rect.max);
            let r = hit_at(ui, show, word);
            let c = if r.hovered() { TEXT } else { FAINT };
            line(ui, pos2(rect.right() - w - 10.0, rect.center().y), w + 2.0, word, text(12.5), c);
            if r.clicked() {
                s.reveal = !s.reveal;
            } else if copy {
                self.copy(&d.password, "Copier le mot de passe");
            }
        }
        if !d.url.is_empty() {
            let address = web_address(&d.url);
            let hint = if address.is_some() { "Ouvrir le site" } else { "Copier le site" };
            if self.value(ui, "Site", RichText::new(&d.url), hint, 0.0).1 {
                match address {
                    Some(u) => {
                        self.ok(opener::open_browser(u).map_err(Into::into));
                    }
                    None => self.copy(&d.url, "Copier le site"),
                }
            }
        }
        if !d.notes.is_empty() {
            ui.add_space(6.0);
            labelled(ui, "Notes", |ui| {
                ui.vertical(|ui| {
                    ui.add_space(5.0);
                    ui.add(egui::Label::new(RichText::new(&d.notes).color(TEXT)).wrap())
                })
                .inner
            });
        }
        let same: Vec<&str> = s
            .vault
            .index()
            .logins
            .iter()
            .filter(|l| l.id != d.id && !d.password.is_empty() && l.password == d.password)
            .map(|l| l.title.as_str())
            .collect();
        let mut remarks = Vec::new();
        if weak(&d.password) {
            remarks.push("Ce mot de passe est facile à deviner.".to_owned());
        }
        if !same.is_empty() {
            remarks.push(format!("Il sert aussi pour {}.", same.join(", ")));
        }
        if !remarks.is_empty() {
            ui.add_space(12.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(LABELS);
                muted(ui, &remarks.join(" "));
            });
        }
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            if link(ui, "Modifier").clicked() {
                s.editing = true;
            }
            if link_in(ui, "Supprimer", MUTED, RED).clicked() {
                s.confirm = Some(Confirm::Login(d.id.clone()));
            }
        });
    }

    fn login_form(&mut self, ui: &mut Ui, s: &mut Session) {
        let dirty = s.dirty();
        let Some(d) = &mut s.draft else { return };
        let new = d.id.is_empty();
        heading(ui, if new { "Nouvelle fiche" } else { "Modifier" });
        ui.add_space(8.0);
        let name = field_row(ui, "Nom", &mut d.title, false);
        if new && *d == Login::default() && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.focused) {
            name.request_focus();
        }
        field_row(ui, "Identifiant", &mut d.username, false);
        field_row(ui, "Mot de passe", &mut d.password, !s.reveal);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(LABELS);
            ui.spacing_mut().item_spacing.x = 16.0;
            if link(ui, "Générer").clicked()
                && let Some(p) = self.ok(generate_password(s.gen_len, s.gen_symbols))
            {
                d.password = p.to_string();
                s.reveal = true;
            }
            if link(ui, if s.reveal { "Masquer" } else { "Afficher" }).clicked() {
                s.reveal = !s.reveal;
            }
            ui.add(egui::DragValue::new(&mut s.gen_len).range(8..=64).suffix(" caractères"));
            ui.checkbox(&mut s.gen_symbols, RichText::new("symboles").color(MUTED));
        });
        field_row(ui, "Site", &mut d.url, false);
        labelled(ui, "Notes", |ui| {
            ui.add(
                TextEdit::multiline(&mut d.notes)
                    .margin(Margin::symmetric(9, 6))
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            )
        });
        ui.add_space(12.0);
        let (id, unnamed) = (d.id.clone(), d.title.trim().is_empty());
        let ctrl_s = ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(LABELS);
            ui.spacing_mut().item_spacing.x = 18.0;
            if primary(ui, "Enregistrer").clicked() || ctrl_s {
                if unnamed {
                    self.fail("Il manque un nom.");
                } else if !dirty {
                    (s.editing, s.reveal) = (false, false);
                } else if let Some(d) = s.draft.clone()
                    && let Some(new) = self.ok(s.vault.save_login(d))
                {
                    if let Some(d) = &mut s.draft {
                        d.id = new;
                    }
                    (s.editing, s.reveal) = (false, false);
                    self.toast = None;
                }
            }
            if link(ui, "Annuler").clicked() {
                s.draft = s.vault.index().logins.iter().find(|l| l.id == id).cloned();
                (s.editing, s.reveal) = (false, false);
                self.toast = None;
            }
        });
    }
}

/// Le fond de la ligne choisie, qui glisse d'une ligne à l'autre. À dessiner avant les lignes.
pub(super) fn selection(ui: &Ui, id: &'static str, at: Option<usize>, row: f32, inset: f32) {
    let Some(i) = at else { return };
    // Relatif au début de la liste, pour ne pas glisser quand on fait défiler.
    let origin = ui.cursor().min.to_vec2();
    let place = Rect::from_min_size(pos2(inset, i as f32 * row), vec2(ui.available_width() - 2.0 * inset, row));
    ui.painter().rect_filled(glide(ui, id, place, 0.16).translate(origin), 4.0, SELECTED);
}

/// Flèches haut et bas dans une liste.
pub(super) fn arrow(ui: &Ui, at: Option<usize>, len: usize) -> Option<usize> {
    let d = ui.input(|i| i.key_pressed(Key::ArrowDown) as i32 - i.key_pressed(Key::ArrowUp) as i32);
    if d == 0 || len == 0 {
        return None;
    }
    let next = match at {
        Some(i) => (i as i32 + d).clamp(0, len as i32 - 1) as usize,
        None => 0,
    };
    (at != Some(next)).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_open() {
        assert_eq!(web_address("discord.com").as_deref(), Some("https://discord.com"));
        assert!(web_address("https://a.fr/x").is_some());
        for bad in ["file:///C:/x.exe", "C:\\x.exe", "javascript:alert(1)", "calc"] {
            assert!(web_address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn weak_passwords() {
        assert!(weak("soleil12"));
        assert!(!weak("hLET+wA&hjq@@vULD9q#"));
        assert!(!weak("girafe violette tournevis"));
    }
}
