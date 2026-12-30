#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod embed;
mod generator;
mod geo;
mod i18n;
mod parser;
mod pinger;
mod protocols;
mod runner;
mod sysproxy;
mod theme;
mod types;

use app::VpnApp;
use eframe::egui::Vec2;

fn main() -> eframe::Result<()> {
    // Request administrator rights for TUN mode.
    if !runner::is_admin() {
        runner::restart_as_admin();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(concat!("EROID VPN ", env!("CARGO_PKG_VERSION")))
            .with_inner_size(Vec2::new(400.0, 784.0))
            .with_min_inner_size(Vec2::new(324.0, 360.0)),
        ..Default::default()
    };

    eframe::run_native(
        "EROID VPN",
        options,
        Box::new(|cc| Ok(Box::new(VpnApp::new(cc)))),
    )
}
