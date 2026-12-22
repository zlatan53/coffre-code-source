//! Les animations. Toutes partent de deux idées : « depuis quand c'est affiché » (`appear`) et
//! « où ça va » (`glide`). Elles ne redessinent que tant qu'elles durent.

use std::hash::Hash;
use std::sync::LazyLock;

use eframe::egui::{Id, Rect, Response, Ui};

/// Le réglage de Windows « Effets d'animation ».
static ON: LazyLock<bool> = LazyLock::new(|| {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut on = windows::core::BOOL(1);
    let r = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    cfg!(test) || r.is_err() || on.as_bool()
});

pub fn enabled() -> bool {
    *ON
}

pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn now(ui: &Ui) -> (f64, u64) {
    (ui.input(|i| i.time), ui.ctx().cumulative_frame_nr())
}

/// De 0 à 1 depuis que l'élément `id` est à l'écran. Repart s'il disparaît, ou si `key` change.
pub fn appear(ui: &Ui, id: impl Hash + std::fmt::Debug, key: impl Hash, secs: f32) -> f32 {
    appear_after(ui, id, key, 0.0, secs)
}

pub fn appear_after(
    ui: &Ui,
    id: impl Hash + std::fmt::Debug,
    key: impl Hash,
    delay: f32,
    secs: f32,
) -> f32 {
    if !enabled() {
        return 1.0;
    }
    let id = Id::unique("apparition").with(id);
    let key = {
        use std::hash::{DefaultHasher, Hasher};
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        h.finish()
    };
    let (time, frame) = now(ui);
    let start = ui.data_mut(|d| {
        let start = match d.get_temp::<(u64, f64, u64)>(id) {
            Some((k, start, seen)) if k == key && seen + 1 >= frame => start,
            _ => time,
        };
        d.insert_temp(id, (key, start, frame));
        start
    });
    let t = ((time - start) as f32 - delay) / secs;
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    t.clamp(0.0, 1.0)
}

/// Un rectangle qui rejoint sa nouvelle place en glissant.
pub fn glide(ui: &Ui, id: &'static str, target: Rect, secs: f32) -> Rect {
    let id = Id::unique(id);
    let (time, frame) = now(ui);
    let (from, start) = ui.data_mut(|d| {
        let (from, start) = match d.get_temp::<(Rect, Rect, f64, u64)>(id) {
            Some((from, to, start, seen)) if enabled() && seen + 1 >= frame => {
                if to == target {
                    (from, start)
                } else {
                    (between(from, to, ease((time - start) as f32 / secs)), time)
                }
            }
            _ => (target, time - secs as f64),
        };
        d.insert_temp(id, (from, target, start, frame));
        (from, start)
    });
    let t = (time - start) as f32 / secs;
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    between(from, target, ease(t))
}

pub fn between(a: Rect, b: Rect, t: f32) -> Rect {
    if t >= 1.0 {
        return b;
    }
    Rect::from_min_max(a.min.lerp(b.min, t), a.max.lerp(b.max, t))
}

/// Le survol, en fondu : 0 = au repos, 1 = la souris est dessus.
pub fn hover(ui: &Ui, r: &Response) -> f32 {
    toward(ui, r.id, r.hovered() || r.has_focus())
}

pub fn toward(ui: &Ui, id: Id, on: bool) -> f32 {
    let secs = if enabled() { 0.12 } else { 0.0 };
    ui.ctx().animate_bool_with_time(id.with("fondu"), on, secs)
}

/// « Non » de la tête : un décalage qui s'amortit. `key` : ce qui l'a provoqué.
pub fn shake(ui: &Ui, key: impl Hash) -> f32 {
    let t = appear(ui, "refus", key, 0.42);
    (t * std::f32::consts::PI * 6.0).sin() * (1.0 - t).powi(2) * 14.0
}
