use gtk::gdk;
use gtk::glib;
use ksni::blocking::TrayMethods;
use libadwaita::prelude::*;
use ver::tray::{TrayMessage, VerTray};
use ver::{load_config, load_connections, ui::apply_theme, ui::MainWindow};

fn ensure_icons_installed() {
    let Some(data_dir) = dirs::data_dir() else {
        return;
    };
    let hicolor = data_dir.join("icons").join("hicolor");
    let dir_256 = hicolor.join("256x256").join("apps");
    let dir_scalable = hicolor.join("scalable").join("apps");
    let dir_pixmaps = data_dir.join("pixmaps");

    let _ = std::fs::create_dir_all(&dir_256);
    let _ = std::fs::create_dir_all(&dir_scalable);
    let _ = std::fs::create_dir_all(&dir_pixmaps);

    let png_dest = dir_256.join("io.github.dawiisss.ver.png");
    if !png_dest.exists() {
        let _ = std::fs::write(
            &png_dest,
            include_bytes!("../data/io.github.dawiisss.ver.png"),
        );
    }

    let svg_dest = dir_scalable.join("io.github.dawiisss.ver.svg");
    if !svg_dest.exists() {
        let _ = std::fs::write(
            &svg_dest,
            include_bytes!("../data/io.github.dawiisss.ver.svg"),
        );
    }

    let pixmap_dest = dir_pixmaps.join("io.github.dawiisss.ver.png");
    if !pixmap_dest.exists() {
        let _ = std::fs::write(
            &pixmap_dest,
            include_bytes!("../data/io.github.dawiisss.ver.png"),
        );
    }
}

fn main() {
    libadwaita::init().expect("Failed to initialize Libadwaita");

    ensure_icons_installed();

    if let Some(display) = gdk::Display::default() {
        let theme = gtk::IconTheme::for_display(&display);
        if let Some(data_dir) = dirs::data_dir() {
            theme.add_search_path(data_dir.join("icons"));
            theme.add_search_path(data_dir.join("icons").join("hicolor"));
            theme.add_search_path(data_dir.join("pixmaps"));
        }
        theme.add_search_path("data");
    }

    gtk::Window::set_default_icon_name("io.github.dawiisss.ver");

    let app = libadwaita::Application::builder()
        .application_id("io.github.dawiisss.ver")
        .build();

    let (tx, rx) = async_channel::unbounded();
    let tray = VerTray {
        tx: tx.clone(),
        entries: Default::default(),
    };
    match tray.spawn() {
        Ok(handle) => ver::tray::attach_handle(handle, tx),
        Err(e) => {
            eprintln!("Warning: StatusNotifierItem system tray unavailable: {}", e);
        }
    }

    let app_clone = app.clone();
    glib::MainContext::default().spawn_local(async move {
        while let Ok(msg) = rx.recv().await {
            match msg {
                TrayMessage::Show => {
                    if let Some(window) = app_clone
                        .active_window()
                        .or_else(|| app_clone.windows().into_iter().next())
                    {
                        window.set_visible(true);
                        window.present();
                    } else {
                        app_clone.activate();
                    }
                }
                TrayMessage::Connect(id) => {
                    // The active window may be a dialog, so look up the main window itself.
                    let main_window = || {
                        app_clone
                            .windows()
                            .into_iter()
                            .find_map(|w| w.downcast::<libadwaita::ApplicationWindow>().ok())
                    };
                    if main_window().is_none() {
                        app_clone.activate();
                    }
                    if let Some(window) = main_window() {
                        window.set_visible(true);
                        window.present();
                        gtk::gio::prelude::ActionGroupExt::activate_action(
                            &window,
                            "launch-connection",
                            Some(&id.to_variant()),
                        );
                    }
                }
                TrayMessage::Quit => {
                    app_clone.quit();
                }
                TrayMessage::Unavailable => {
                    if let Some(window) = app_clone.windows().into_iter().find(|window| {
                        window.is::<libadwaita::ApplicationWindow>() && !window.is_visible()
                    }) {
                        window.present();
                    }
                }
            }
        }
    });

    app.connect_activate(|app| {
        if let Some(window) = app
            .active_window()
            .or_else(|| app.windows().into_iter().next())
        {
            window.set_visible(true);
            window.present();
            return;
        }
        // A file that fails to load is protected from later saves by the storage layer.
        let config = load_config().unwrap_or_else(|error| {
            eprintln!("Could not load configuration: {:#}", error);
            Default::default()
        });
        apply_theme(&config.theme);

        let connections = load_connections().unwrap_or_else(|error| {
            eprintln!("Could not load connections: {:#}", error);
            Default::default()
        });
        let window = MainWindow::build_ui(app, connections, config);
        window.present();
    });

    app.run();
}
