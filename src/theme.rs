//! Le thème : des gris, une police, et rien d'autre. La couleur vient des photos.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    Shadow, Stroke, TextStyle, Visuals, epaint::text::VariationCoords, vec2,
};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const BG: Color32 = rgb(0x14, 0x14, 0x13);
pub const FIELD: Color32 = rgb(0x1f, 0x1f, 0x1d);
pub const HOVER: Color32 = rgb(0x1c, 0x1c, 0x1a);
pub const SELECTED: Color32 = rgb(0x2a, 0x2a, 0x27);
/// L'éclair quand on copie une valeur.
pub const FLASH: Color32 = rgb(0x4c, 0x4c, 0x46);
pub const LINE: Color32 = rgb(0x2b, 0x2b, 0x28);

pub const TEXT: Color32 = rgb(0xea, 0xe9, 0xe4);
pub const MUTED: Color32 = rgb(0x9c, 0x9b, 0x94);
pub const FAINT: Color32 = rgb(0x7d, 0x7c, 0x75);
/// Réservé à ce qui est perdu, expiré ou raté.
pub const RED: Color32 = rgb(0xea, 0x76, 0x69);


pub fn text(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Segoe UI Variable, dessinée pour les petites tailles (`opsz`) ; Segoe UI avant Windows 11.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |file: &str| std::fs::read(format!("{dir}\\Fonts\\{file}")).ok();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (key, family, weight, old) in [
        ("texte", FontFamily::Proportional, 400.0, "segoeui.ttf"),
        ("fort", FontFamily::Name("strong".into()), 600.0, "seguisb.ttf"),
    ] {
        let mut chain = fallback.clone();
        let data = match load("SegUIVar.ttf") {
            Some(bytes) => {
                let mut d = FontData::from_owned(bytes);
                d.tweak = FontTweak {
                    coords: VariationCoords::new([(b"wght", weight), (b"opsz", 10.5)]),
                    ..Default::default()
                };
                Some(d)
            }
            None => load(old).map(FontData::from_owned),
        };
        if let Some(d) = data {
            fonts.font_data.insert(key.into(), Arc::new(d));
            chain.insert(0, key.into());
        }
        fonts.families.insert(family, chain);
    }
    if let Some(bytes) = load("CascadiaMono.ttf") {
        fonts.font_data.insert("mono".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    fonts
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, strong(15.0)),
            (TextStyle::Body, text(13.5)),
            (TextStyle::Button, text(13.5)),
            (TextStyle::Small, text(12.0)),
            (TextStyle::Monospace, mono(12.5)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.interact_size = vec2(36.0, 28.0);
        style.spacing.menu_margin = Margin::same(4);
        style.spacing.scroll.fade.strength = 0.0;
        style.animation_time = 0.1;

        let mut v = Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = BG;
        v.extreme_bg_color = FIELD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(5);
        v.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(110) };
        v.window_shadow = v.popup_shadow;
        v.selection.bg_fill = rgb(0x4a, 0x4a, 0x45);
        v.selection.stroke = Stroke::new(1.0, MUTED);
        v.text_cursor.stroke = Stroke::new(1.5, TEXT);
        // Pendant un travail, l'interface est figée mais ne change pas d'aspect.
        v.disabled_alpha = 1.0;

        let r = CornerRadius::same(4);
        let w = &mut v.widgets;
        for (s, fill, fg) in [
            (&mut w.noninteractive, BG, TEXT),
            (&mut w.inactive, FIELD, TEXT),
            (&mut w.hovered, SELECTED, TEXT),
            (&mut w.active, SELECTED, TEXT),
            (&mut w.open, SELECTED, TEXT),
        ] {
            s.bg_fill = fill;
            s.weak_bg_fill = fill;
            s.bg_stroke = Stroke::NONE;
            s.fg_stroke = Stroke::new(1.0, fg);
            s.corner_radius = r;
            s.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        style.visuals = v;
    });
}
