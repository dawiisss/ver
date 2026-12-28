#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use ver::tray;
use ver::ui::theme;
use ver::ui::{AppBoot, VerApp};
use ver::{load_config, load_connections, load_credentials};

fn main() -> iced::Result {
    let connections = load_connections().unwrap_or_else(|e| {
        eprintln!("Warning: Failed to load connections: {}", e);
        Vec::new()
    });
    let config = load_config().unwrap_or_else(|e| {
        eprintln!("Warning: Failed to load config: {}", e);
        Default::default()
    });
    let credential_profiles = load_credentials().unwrap_or_else(|e| {
        eprintln!("Warning: Failed to load credential profiles: {}", e);
        Vec::new()
    });

    let tray_rx = tray::spawn_tray(&config, &connections);

    let boot = AppBoot {
        connections,
        config,
        credential_profiles,
        tray_rx,
        system_dark: theme::detect_system_dark(),
    };

    iced::daemon(
        move || VerApp::boot(boot.clone()),
        VerApp::update,
        VerApp::view_window,
    )
    .title(VerApp::title_window)
    .theme(VerApp::theme_window)
    .subscription(VerApp::subscription)
    .font(iced_aw::ICED_AW_FONT_BYTES)
    .run()
}
