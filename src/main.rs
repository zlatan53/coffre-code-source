#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autolock;
mod clip;
mod files;
mod install;
mod logo;
mod motion;
mod theme;
mod titlebar;
mod views;
mod widgets;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

/// Dans le dossier utilisateur, hors de Documents (souvent envoyé dans OneDrive).
fn vault_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("COFFRE_DIR") {
        return d.into();
    }
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_else(|| ".".into())).join("Coffre")
}

fn window(title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default().with_title(title).with_icon(Arc::new(egui::IconData {
        rgba: logo::logo_rgba(64),
        width: 64,
        height: 64,
    }))
}

fn main() -> eframe::Result {
    let mode = install::mode();
    if mode != install::Mode::App {
        let removing = mode == install::Mode::Uninstall;
        let options = eframe::NativeOptions {
            viewport: window(if removing { "Désinstaller Coffre" } else { "Installer Coffre" })
                .with_inner_size([480.0, 270.0])
                .with_resizable(false)
                .with_maximize_button(false),
            centered: true,
            ..Default::default()
        };
        return eframe::run_native(
            "Installation de Coffre",
            options,
            Box::new(move |cc| {
                let at = install::Places::real()?;
                Ok(Box::new(views::setup::Setup::new(cc, at, vault_dir(), removing)))
            }),
        );
    }
    let options = eframe::NativeOptions {
        viewport: window("Coffre")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([940.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Coffre",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, vault_dir(), Default::default())))),
    )
}
