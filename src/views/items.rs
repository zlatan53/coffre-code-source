//! Photos et documents.

use std::sync::mpsc::channel;

use chrono::{DateTime, Datelike, Local, NaiveDate};
use coffre_core::{Item, Kind};
use eframe::egui::{
    self, Align2, CentralPanel, Color32, Frame, Key, Margin, Panel, Rect, RichText, ScrollArea,
    Stroke, Ui, pos2, vec2,
};

use super::logins::{arrow, selection};
use super::{matches, top_bar};
use crate::app::{App, Column, Confirm, Done, Entry, ItemEdit, Pick, Session, Viewer};
use crate::files;
use crate::motion::{appear, appear_after, between, ease, hover};
use crate::theme::*;
use crate::widgets::*;

const SOON: i64 = 60;
const MONTHS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre",
    "novembre", "décembre",
];

fn day(d: impl Datelike) -> String {
    format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year())
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%d/%m/%Y").ok()
}

fn expires(item: &Item) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(item.expires.as_deref()?, "%Y-%m-%d").ok()
}

fn days_left(item: &Item) -> Option<i64> {
    Some((expires(item)? - Local::now().date_naive()).num_days())
}

/// Loin : la date, discrète. Proche : le compte à rebours, bien lisible. Passé : en rouge.
fn expiry(item: &Item) -> (String, Color32) {
    let (Some(date), Some(days)) = (expires(item), days_left(item)) else {
        return (String::new(), FAINT);
    };
    match days {
        ..0 => (format!("expiré le {}", date.format("%d/%m/%Y")), RED),
        0 => ("aujourd'hui".into(), RED),
        1 => ("demain".into(), TEXT),
        2..=SOON => (format!("dans {days} jours"), TEXT),
        _ => (day(date), FAINT),
    }
}

/// Ce qu'il faut savoir en ouvrant le coffre.
pub(crate) fn deadline(items: &[Item]) -> Option<String> {
    let i = items.iter().filter(|i| days_left(i).is_some_and(|d| d <= SOON)).min_by_key(|i| days_left(i))?;
    Some(match days_left(i)? {
        ..0 => format!("{} a expiré.", i.name),
        0 => format!("{} expire aujourd'hui.", i.name),
        1 => format!("{} expire demain.", i.name),
        d => format!("{} expire dans {d} jours.", i.name),
    })
}

/// Renommer ne doit pas faire perdre le « .pdf » : Windows ne saurait plus ouvrir le fichier.
fn keep_extension(name: &mut String, before: Option<&Item>) {
    *name = name.trim().into();
    if let Some((_, ext)) = before.and_then(|b| b.name.rsplit_once('.'))
        && !name.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase()))
    {
        *name = format!("{name}.{ext}");
    }
}

fn listed(s: &Session, kind: Kind) -> Vec<Item> {
    let mut v: Vec<Item> = s
        .vault
        .index()
        .items
        .iter()
        .rev()
        .filter(|i| i.kind == kind && matches(&s.search, &[&i.name, &i.category]))
        .cloned()
        .collect();
    if kind == Kind::Photo {
        v.sort_by_key(|i| std::cmp::Reverse(i.modified));
        return v;
    }
    let (column, down) = s.sort;
    v.sort_by_key(|i| i.name.to_lowercase());
    match column {
        Column::Name => {}
        // Les cases vides restent en bas, dans les deux sens.
        Column::Category => v.sort_by_key(|i| i.category.to_lowercase()),
        Column::Expires => v.sort_by_key(|i| i.expires.clone()),
        Column::Size => v.sort_by_key(|i| i.size),
    }
    if down {
        v.reverse();
    }
    v.sort_by_key(|i| match column {
        Column::Category => i.category.is_empty(),
        Column::Expires => i.expires.is_none(),
        _ => false,
    });
    v
}

pub(super) fn summary(s: &Session, kind: Kind) -> String {
    let all = s.vault.index().items.iter().filter(|i| i.kind == kind);
    let (n, size) = all.fold((0, 0), |(n, t), i| (n + 1, t + i.size));
    let word = if kind == Kind::Photo { "photo" } else { "document" };
    match n {
        0 => String::new(),
        1 => format!("1 {word}, {}", files::human_size(size)),
        _ => format!("{n} {word}s, {}", files::human_size(size)),
    }
}

fn describe(i: &Item) -> String {
    let date = i.modified.and_then(DateTime::from_timestamp_millis).map(|d| day(d.with_timezone(&Local)));
    let parts = [Some(i.name.clone()), date, Some(files::human_size(i.size))];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Découpe des photos en rangées de même largeur. Renvoie (nombre de photos, hauteur).
fn rows(ratios: &[f32], width: f32, target: f32, gap: f32) -> Vec<(usize, f32)> {
    let (mut out, mut n, mut sum) = (Vec::new(), 0, 0.0);
    for r in ratios {
        n += 1;
        sum += r;
        let h = (width - gap * (n - 1) as f32) / sum;
        if h <= target {
            out.push((n, h));
            (n, sum) = (0, 0.0);
        }
    }
    if n > 0 {
        // La dernière rangée ne s'étire pas.
        out.push((n, target));
    }
    out
}

impl App {
    pub(super) fn photos(&mut self, ui: &mut Ui, s: &mut Session) {
        const GAP: f32 = 2.0;
        let before = s.hovered.take();
        let list = listed(s, Kind::Photo);
        if list.is_empty() {
            return blank(ui, if s.search.is_empty() { "Glisse des photos ici" } else { "Aucun résultat" });
        }
        let ratios: Vec<f32> = list
            .iter()
            .map(|i| {
                *s.ratios.entry(i.id.clone()).or_insert_with(|| {
                    let thumb = i.thumb.then(|| s.vault.store().read_thumb(&i.id).ok()).flatten();
                    thumb.and_then(|d| files::ratio(&d)).unwrap_or(1.0).clamp(0.4, 3.0)
                })
            })
            .collect();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            let width = ui.available_width();
            let mut at = 0;
            for (n, h) in rows(&ratios, width, 230.0, GAP) {
                let (row, _) = ui.allocate_exact_size(vec2(width, h), egui::Sense::hover());
                if ui.is_rect_visible(row) {
                    let mut x = row.left();
                    for i in at..at + n {
                        let rect = Rect::from_min_size(pos2(x, row.top()), vec2(ratios[i] * h, h));
                        self.photo(ui, s, &list[i], rect);
                        x += rect.width() + GAP;
                    }
                }
                at += n;
            }
        });
        // La ligne du bas est déjà dessinée : elle se met à jour à l'image suivante.
        if s.hovered != before {
            ui.ctx().request_repaint();
        }
    }

    fn photo(&mut self, ui: &mut Ui, s: &mut Session, item: &Item, rect: Rect) {
        // Pas de `push_id` ici : il ajouterait un espacement par photo.
        let r = hit_as(ui, rect, ui.scope_id().with(&item.id), &item.name);
        let tex = s.thumbs.entry(item.id.clone()).or_insert_with(|| {
            let data = item.thumb.then(|| s.vault.store().read_thumb(&item.id).ok()).flatten()?;
            let img = files::to_texture(&data, 640).ok()?;
            Some(ui.ctx().load_texture("miniature", img, Default::default()))
        });
        // Les photos arrivent en vague, de gauche à droite.
        let delay = (rect.left() - ui.max_rect().left()) / ui.max_rect().width() * 0.18;
        let seen = ease(appear_after(ui, ("photo", &item.id), 0, delay, 0.3));
        let h = hover(ui, &r);
        match tex {
            Some(t) => {
                // Au survol, l'image avance un peu dans son cadre.
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)).shrink(0.018 * ease(h));
                let tint = Color32::WHITE.gamma_multiply(seen);
                egui::Image::new(&*t).uv(uv).tint(tint).paint_at(ui, rect);
            }
            None => {
                ui.painter().rect_filled(rect, 0.0, FIELD.lerp_to_gamma(SELECTED, h).gamma_multiply(seen));
                line(ui, rect.left_bottom() + vec2(12.0, -18.0), rect.width() - 24.0, &item.name, text(12.5), MUTED.gamma_multiply(seen));
            }
        }
        if r.hovered() {
            s.hovered = Some(describe(item));
        }
        r.context_menu(|ui| self.item_menu(ui, s, item));
        if r.clicked() {
            Self::view(ui.ctx(), s, &item.id, Entry::Grow(rect));
        }
    }

    pub(super) fn documents(&mut self, ui: &mut Ui, s: &mut Session) {
        let list = listed(s, Kind::Document);
        if list.is_empty() {
            return blank(ui, if s.search.is_empty() { "Glisse des documents ici" } else { "Aucun résultat" });
        }
        let at = list.iter().position(|i| s.edit.as_ref().is_some_and(|e| e.item.id == i.id));
        let mut pick = None;
        if ui.memory(|m| m.focused().is_none()) {
            pick = arrow(ui, at, list.len());
        }
        if at.is_some() {
            Panel::right("fiche")
                .exact_size(300.0)
                .resizable(false)
                .frame(Frame::new().inner_margin(Margin { left: 22, right: 22, top: 18, bottom: 18 }))
                .show(ui, |ui| ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.inspector(ui, s)));
        }
        CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let full = ui.available_width();
            // Colonnes : départ depuis la droite, le nom prend le reste.
            let size_x = full - 90.0;
            let expires_x = size_x - 150.0;
            let category_x = expires_x - 140.0;
            let (head, _) = ui.allocate_exact_size(vec2(full, 34.0), egui::Sense::hover());
            for (c, label, from, to) in [
                (Column::Name, "Nom", 20.0, category_x),
                (Column::Category, "Catégorie", category_x, expires_x),
                (Column::Expires, "Expire", expires_x, size_x),
                (Column::Size, "Taille", size_x, full - 20.0),
            ] {
                let rect = Rect::from_x_y_ranges(head.left() + from..=head.left() + to, head.y_range());
                let r = hit_at(ui, rect, &format!("Trier par {}", label.to_lowercase()));
                let color = if s.sort.0 == c || r.hovered() { TEXT } else { FAINT };
                if c == Column::Size {
                    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, label, text(12.5), color);
                } else {
                    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, text(12.5), color);
                }
                if r.clicked() {
                    s.sort = (c, s.sort.0 == c && !s.sort.1);
                }
            }
            ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, LINE));
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_space(4.0);
                selection(ui, "document choisi", at, 34.0, 8.0);
                for (i, item) in list.iter().enumerate() {
                    let on = at == Some(i);
                    let (rect, r) = ui.push_id(&item.id, |ui| hit(ui, vec2(full, 34.0), &item.name)).inner;
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    if !on {
                        let fill = HOVER.gamma_multiply(hover(ui, &r));
                        ui.painter().rect_filled(rect.shrink2(vec2(8.0, 0.0)), 4.0, fill);
                    }
                    let (x, y) = (rect.left(), rect.center().y);
                    line(ui, pos2(x + 20.0, y), category_x - 40.0, &item.name, text(13.5), TEXT);
                    line(ui, pos2(x + category_x, y), 130.0, &item.category, text(13.5), MUTED);
                    let (t, c) = expiry(item);
                    line(ui, pos2(x + expires_x, y), 140.0, &t, text(13.5), c);
                    let size = files::human_size(item.size);
                    ui.painter().text(pos2(x + full - 20.0, y), Align2::RIGHT_CENTER, size, text(13.5), MUTED);
                    r.context_menu(|ui| self.item_menu(ui, s, item));
                    if r.double_clicked() {
                        self.open_outside(ui, s, item);
                    } else if r.clicked() && !on {
                        pick = Some(i);
                    }
                }
                ui.add_space(12.0);
            });
        });
        if let Some(item) = pick.and_then(|i| list.get(i))
            && self.commit_edit(s)
        {
            let date = expires(item).map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default();
            s.edit = Some(ItemEdit { item: item.clone(), date });
        }
    }

    /// La fiche du document choisi. Tout s'enregistre en quittant le champ.
    fn inspector(&mut self, ui: &mut Ui, s: &mut Session) {
        let Some(e) = &mut s.edit else { return };
        ui.multiply_opacity(ease(appear(ui, "document", &e.item.id, 0.22)));
        let mut left = field(ui, "Nom", &mut e.item.name, false).lost_focus();
        left |= field(ui, "Catégorie", &mut e.item.category, false).lost_focus();
        left |= field(ui, "Date d'expiration (jj/mm/aaaa)", &mut e.date, false).lost_focus();
        if let Some(o) = &e.item.origin {
            ui.add_space(2.0);
            ui.label(RichText::new("Emplacement d'origine").size(12.5).color(MUTED));
            ui.add(egui::Label::new(RichText::new(o).size(12.5).color(FAINT)).wrap());
        }
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let id = e.item.id.clone();
        if left {
            self.commit_edit(s);
        }
        let Some(item) = s.vault.index().items.iter().find(|i| i.id == id).cloned() else { return };
        if link_in(ui, "Ouvrir", TEXT, Color32::WHITE).on_hover_text("Copie en lecture seule, effacée au verrouillage").clicked() {
            self.open_outside(ui, s, &item);
        }
        if link_in(ui, "Remettre à sa place", TEXT, Color32::WHITE).clicked() {
            self.later_put_back(&item);
        }
        if link_in(ui, "Exporter une copie", TEXT, Color32::WHITE).clicked() {
            self.ask_path(ui.ctx(), Pick::Export(item.id.clone()), Some(item.name.clone()));
        }
        if link_in(ui, "Supprimer", TEXT, RED).clicked() {
            s.confirm = Some(Confirm::Item(item.id.clone()));
        }
    }

    /// Enregistre la fiche ouverte si elle a changé. `false` : elle est invalide, on y reste.
    pub(crate) fn commit_edit(&mut self, s: &mut Session) -> bool {
        let Some(e) = &mut s.edit else { return true };
        let before = s.vault.index().items.iter().find(|i| i.id == e.item.id);
        let Some(before) = before.cloned() else {
            s.edit = None;
            return true;
        };
        let date = parse_date(&e.date);
        if date.is_none() && !e.date.trim().is_empty() {
            self.fail("Date invalide : écris-la comme 31/12/2030.");
            return false;
        }
        if e.item.name.trim().is_empty() {
            e.item.name = before.name.clone();
        }
        keep_extension(&mut e.item.name, Some(&before));
        e.item.category = e.item.category.trim().into();
        e.item.expires = date.map(|d| d.format("%Y-%m-%d").to_string());
        if (&e.item.name, &e.item.category, &e.item.expires) == (&before.name, &before.category, &before.expires) {
            self.clear_error();
            return true;
        }
        let r = s.vault.add_items(vec![e.item.clone()]);
        let saved = self.ok(r).is_some();
        if saved {
            self.clear_error();
        }
        saved
    }

    fn clear_error(&mut self) {
        if self.toast.as_ref().is_some_and(|t| t.1) {
            self.toast = None;
        }
    }

    fn later_put_back(&mut self, item: &Item) {
        let id = item.id.clone();
        self.after.push(Box::new(move |app, ctx| app.put_back(ctx, &id, None)));
    }

    fn open_outside(&mut self, ui: &Ui, s: &Session, item: &Item) {
        let (store, dir, item) = (s.vault.store().clone(), self.dir.clone(), item.clone());
        self.start(ui.ctx(), "Ouverture…", move || {
            Done::Outside(files::open_outside(&store, &dir, &item))
        });
    }

    fn item_menu(&mut self, ui: &mut Ui, s: &mut Session, item: &Item) {
        ui.set_width(190.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        if menu_entry(ui, "Ouvrir avec Windows", TEXT) {
            self.open_outside(ui, s, item);
        }
        if menu_entry(ui, "Remettre à sa place", TEXT) {
            self.later_put_back(item);
        }
        if menu_entry(ui, "Exporter une copie", TEXT) {
            self.ask_path(ui.ctx(), Pick::Export(item.id.clone()), Some(item.name.clone()));
        }
        if menu_entry(ui, "Supprimer", TEXT) {
            s.confirm = Some(Confirm::Item(item.id.clone()));
        }
    }

    fn view(ctx: &egui::Context, s: &mut Session, id: &str, entry: Entry) {
        let (tx, rx) = channel();
        let (store, ctx, key) = (s.vault.store().clone(), ctx.clone(), id.to_owned());
        std::thread::spawn(move || {
            let _ = tx.send(store.read(&key).and_then(|d| files::to_texture(&d, 2560)));
            ctx.request_repaint();
        });
        s.viewer = Some(Viewer { id: id.into(), loading: Some(rx), image: None, entry });
    }

    pub(super) fn viewer(&mut self, ui: &mut Ui, s: &mut Session, backup: &mut bool) {
        let list = listed(s, Kind::Photo);
        let Some(v) = &mut s.viewer else { return };
        let Some(at) = list.iter().position(|i| i.id == v.id) else {
            s.viewer = None;
            ui.ctx().request_repaint();
            return;
        };
        let item = &list[at];
        if let Some(Ok(r)) = v.loading.as_ref().map(|rx| rx.try_recv()) {
            v.loading = None;
            v.image = r.ok().map(|i| ui.ctx().load_texture("photo", i, Default::default()));
        }
        let (loading, image, entry) = (v.loading.is_some(), v.image.clone(), v.entry);
        // En attendant la photo : sa miniature, déjà en mémoire.
        let image = image.or_else(|| s.thumbs.get(&item.id).cloned().flatten());
        let blocked = s.confirm.is_some();
        let (mut close, mut step) = ui.input(|i| {
            let key = |k| !blocked && i.key_pressed(k);
            (key(Key::Escape), key(Key::ArrowRight) as i32 - key(Key::ArrowLeft) as i32)
        });
        let mut act = 0;
        top_bar(
            ui,
            false,
            |ui, zones| {
                let r = link(ui, "Retour").on_hover_text("Échap");
                zones.push(r.rect);
                close |= r.clicked();
            },
            |ui, zones| {
                for (n, label) in [(1, "Supprimer"), (2, "Ouvrir avec Windows"), (3, "Remettre à sa place")] {
                    let r = link_in(ui, label, MUTED, if n == 1 { RED } else { TEXT });
                    zones.push(r.rect);
                    if r.clicked() {
                        act = n;
                    }
                }
            },
        );
        match act {
            1 => s.confirm = Some(Confirm::Item(item.id.clone())),
            2 => self.open_outside(ui, s, item),
            3 => self.later_put_back(item),
            _ => {}
        }
        let about = format!("{} sur {}, {}", at + 1, list.len(), describe(item));
        self.status_line(ui, s, &about, backup);
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
            let all = ui.available_rect_before_wrap();
            match &image {
                Some(t) => {
                    let size = t.resolution_vec2();
                    let fit = (all.width() / size.x).min((all.height() - 12.0) / size.y);
                    let place = Rect::from_center_size(all.center(), size * fit);
                    let t01 = ease(appear(ui, "en grand", &item.id, 0.28));
                    let (rect, tint) = match entry {
                        // Elle grandit depuis sa place dans la grille.
                        Entry::Grow(from) => (between(from, place, t01), Color32::WHITE),
                        // Ou arrive du côté où on va.
                        Entry::Slide(d) => {
                            let shift = vec2(d * 48.0 * (1.0 - t01), 0.0);
                            (place.translate(shift), Color32::WHITE.gamma_multiply(t01))
                        }
                    };
                    egui::Image::new(t).tint(tint).paint_at(ui, rect);
                }
                None if loading => {}
                None => {
                    ui.painter().text(
                        all.center(),
                        Align2::CENTER_CENTER,
                        "Pas d'aperçu pour ce format",
                        text(13.5),
                        FAINT,
                    );
                }
            }
            if list.len() < 2 {
                return;
            }
            // Toute la moitié gauche ou droite sert à changer de photo.
            for (half, label, d) in [
                (all.split_left_right_at_fraction(0.5).0, "Précédente", -1),
                (all.split_left_right_at_fraction(0.5).1, "Suivante", 1),
            ] {
                let r = hit_at(ui, half, label);
                if r.hovered() {
                    let k = d as f32;
                    let x = if d < 0 { all.left() + 24.0 } else { all.right() - 24.0 };
                    let c = pos2(x, all.center().y);
                    for (w, color) in [(4.0, Color32::from_black_alpha(120)), (1.5, Color32::WHITE)] {
                        ui.painter().line(
                            vec![c + vec2(-5.0 * k, -10.0), c + vec2(5.0 * k, 0.0), c + vec2(-5.0 * k, 10.0)],
                            Stroke::new(w, color),
                        );
                    }
                }
                if r.clicked() {
                    step = d;
                }
            }
        });
        if close {
            s.viewer = None;
        } else if step != 0 && list.len() > 1 {
            let next = (at as i32 + step).rem_euclid(list.len() as i32) as usize;
            Self::view(ui.ctx(), s, &list[next].id, Entry::Slide(step as f32));
        }
    }

    pub(super) fn confirm(&mut self, ui: &mut Ui, s: &mut Session) {
        let ix = s.vault.index();
        let (name, file) = match &s.confirm {
            Some(Confirm::Login(id)) => (ix.logins.iter().find(|l| l.id == *id).map(|l| l.title.clone()), false),
            Some(Confirm::Item(id)) => (ix.items.iter().find(|i| i.id == *id).map(|i| i.name.clone()), true),
            None => (None, false),
        };
        let name = name.unwrap_or_default();
        let (mut yes, mut no) = (false, false);
        modal(ui, "supprimer", 380.0, |ui| {
            heading(ui, &format!("Supprimer {name} ?"));
            muted(ui, if file {
                "Ce fichier n'existe plus que dans le coffre. Sans sauvegarde, il sera perdu."
            } else {
                "Sans sauvegarde, cette fiche sera perdue."
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                yes = secondary(ui, "Supprimer définitivement").clicked();
                no = secondary(ui, "Garder").clicked();
            });
        });
        no |= ui.input(|i| i.key_pressed(Key::Escape));
        if yes {
            let r = match &s.confirm {
                Some(Confirm::Login(id)) => {
                    let r = s.vault.edit(|ix| ix.logins.retain(|l| l.id != *id));
                    if r.is_ok() {
                        s.draft = None;
                    }
                    r
                }
                Some(Confirm::Item(id)) => {
                    s.thumbs.remove(id);
                    s.edit = None;
                    s.vault.remove_item(id)
                }
                None => Ok(()),
            };
            if self.ok(r).is_some() {
                self.say(format!("{name} est supprimé."));
            }
        }
        if yes || no {
            s.confirm = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_rows_fill_the_width() {
        let ratios = [1.5, 0.7, 1.5, 1.5, 0.7, 1.5, 3.0, 1.0];
        let r = rows(&ratios, 1000.0, 230.0, 2.0);
        assert_eq!(r.iter().map(|x| x.0).sum::<usize>(), ratios.len());
        let mut at = 0;
        for (n, h) in &r[..r.len() - 1] {
            let w: f32 = ratios[at..at + n].iter().map(|x| x * h).sum::<f32>() + 2.0 * (n - 1) as f32;
            assert!((w - 1000.0).abs() < 0.5, "{w}");
            assert!(*h <= 230.0);
            at += n;
        }
    }
}
