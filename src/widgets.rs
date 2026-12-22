//! Le peu d'éléments dont l'interface est faite : du texte cliquable, des champs, des lignes.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Frame, Margin, Rect, Response, RichText,
    Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, epaint::text::LayoutJob, pos2, vec2,
};

use crate::motion::{self, appear, ease};
use crate::theme::*;

/// Largeur de la colonne des libellés, la même partout.
pub const LABELS: f32 = 124.0;

/// Une zone cliquable, nommée pour les lecteurs d'écran et utilisable au clavier.
pub fn hit(ui: &mut Ui, size: Vec2, label: &str) -> (Rect, Response) {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    named(ui, &r, label);
    (rect, r.on_hover_cursor(CursorIcon::PointingHand))
}

/// Pareil, à un endroit précis (par-dessus une ligne, par exemple).
pub fn hit_at(ui: &mut Ui, rect: Rect, label: &str) -> Response {
    hit_as(ui, rect, ui.scope_id().with(label), label)
}

pub fn hit_as(ui: &mut Ui, rect: Rect, id: egui::Id, label: &str) -> Response {
    let r = ui.interact(rect, id, Sense::click());
    named(ui, &r, label);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

fn named(ui: &Ui, r: &Response, label: &str) {
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, label));
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.0, MUTED), StrokeKind::Inside);
    }
}

pub fn width_of(ui: &Ui, s: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(s.into(), font, TEXT).size().x
}

/// Texte sur une ligne, coupé par « … » s'il dépasse. Renvoie sa largeur.
pub fn line(ui: &Ui, at: egui::Pos2, max: f32, s: &str, font: FontId, color: Color32) -> f32 {
    let mut job = LayoutJob::simple_singleline(s.into(), font, color);
    job.wrap.max_width = max.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = ui.painter().layout_job(job);
    let size = g.size();
    ui.painter().galley(pos2(at.x, at.y - size.y / 2.0), g, color);
    size.x
}

/// Une action : juste un mot, qui s'éclaire au survol.
pub fn link(ui: &mut Ui, label: &str) -> Response {
    link_in(ui, label, MUTED, TEXT)
}

pub fn link_in(ui: &mut Ui, label: &str, idle: Color32, hot: Color32) -> Response {
    let w = width_of(ui, label, text(13.5));
    let (rect, r) = hit(ui, vec2(w, 28.0), label);
    let c = idle.lerp_to_gamma(hot, motion::hover(ui, &r));
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, text(13.5), c);
    r
}

/// Le seul bouton plein : l'action principale d'un écran.
pub fn primary(ui: &mut Ui, label: &str) -> Response {
    let w = width_of(ui, label, strong(13.5));
    let (rect, r) = hit(ui, vec2(w + 30.0, 32.0), label);
    let fill = TEXT.lerp_to_gamma(Color32::WHITE, motion::hover(ui, &r));
    // S'enfonce d'un pixel sous le clic.
    let down = r.is_pointer_button_down_on() as u8 as f32;
    ui.painter().rect_filled(rect.shrink(down), 4.0, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, strong(13.5), BG);
    r
}

pub fn secondary(ui: &mut Ui, label: &str) -> Response {
    let w = width_of(ui, label, text(13.5));
    let (rect, r) = hit(ui, vec2(w + 28.0, 32.0), label);
    let fill = FIELD.lerp_to_gamma(SELECTED, motion::hover(ui, &r));
    let down = r.is_pointer_button_down_on() as u8 as f32;
    ui.painter().rect_filled(rect.shrink(down), 4.0, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, text(13.5), TEXT);
    r
}

fn input<'a>(value: &'a mut String, secret: bool) -> TextEdit<'a> {
    TextEdit::singleline(value)
        .password(secret)
        .margin(Margin::symmetric(9, 6))
        .desired_width(f32::INFINITY)
}

/// Libellé au-dessus du champ.
pub fn field(ui: &mut Ui, label: &str, value: &mut String, secret: bool) -> Response {
    ui.spacing_mut().item_spacing.y = 5.0;
    let l = ui.label(RichText::new(label).size(12.5).color(MUTED));
    let r = ui.add(input(value, secret)).labelled_by(l.id);
    ui.add_space(9.0);
    r
}

/// Libellé dans la colonne de gauche, champ à droite.
pub fn field_row(ui: &mut Ui, label: &str, value: &mut String, secret: bool) -> Response {
    labelled(ui, label, |ui| ui.add(input(value, secret)))
}

pub fn labelled(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let l = ui
            .allocate_ui_with_layout(vec2(LABELS, 30.0), egui::Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(LABELS);
                ui.label(RichText::new(label).color(MUTED))
            })
            .inner;
        add(ui).labelled_by(l.id)
    })
    .inner
}

pub fn heading(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).font(strong(15.0)).color(TEXT));
}

pub fn muted(ui: &mut Ui, s: &str) {
    ui.add(egui::Label::new(RichText::new(s).color(MUTED)).wrap());
}

/// Une phrase au milieu d'un écran vide.
pub fn blank(ui: &mut Ui, s: &str) {
    let r = ui.available_rect_before_wrap();
    let g = ui.painter().layout(s.into(), text(13.5), FAINT, 380.0_f32.min(r.width() - 40.0));
    ui.label(RichText::new("").size(1.0));
    ui.painter().galley(r.center() - g.size() / 2.0, g, FAINT);
}

pub fn modal(ui: &Ui, id: &'static str, width: f32, f: impl FnOnce(&mut Ui)) {
    let t = ease(appear(ui, id, 0, 0.16));
    egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(Color32::from_black_alpha((140.0 * t) as u8))
        .frame(Frame::new().fill(BG).stroke(Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(24).multiply_with_opacity(t))
        .show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.set_opacity(t);
            f(ui);
        });
}

pub fn menu_entry(ui: &mut Ui, label: &str, color: Color32) -> bool {
    let (rect, r) = hit(ui, vec2(ui.available_width(), 28.0), label);
    if r.hovered() {
        ui.painter().rect_filled(rect, 3.0, SELECTED);
    }
    ui.painter().text(rect.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, label, text(13.5), color);
    let clicked = r.clicked();
    if clicked {
        ui.close();
    }
    clicked
}
