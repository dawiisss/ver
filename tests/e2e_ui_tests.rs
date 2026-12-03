use ver::models::{AppConfig, Connection};
use ver::ui::{ConnectionEditor, DiscoveredService, DiscoveryDialog, MainWindow};

#[test]
fn test_main_window_initialization_and_filtering() {
    let conn1 = Connection {
        name: "Web Server".to_string(),
        host: "192.168.1.10".to_string(),
        group: "Web".to_string(),
        ..Default::default()
    };

    let conn2 = Connection {
        name: "Database Server".to_string(),
        host: "10.0.0.20".to_string(),
        group: "Database".to_string(),
        ..Default::default()
    };

    let window = MainWindow::new(vec![conn1, conn2], AppConfig::default());
    assert_eq!(window.filtered_connections().len(), 2);

    let mut window_filtered = MainWindow::new(window.connections.clone(), AppConfig::default());
    window_filtered.set_search_filter("Web");
    let filtered = window_filtered.filtered_connections();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].name, "Web Server");
}

#[test]
fn test_main_window_grouped_connections() {
    let conn1 = Connection {
        name: "App 1".to_string(),
        group: "Production".to_string(),
        ..Default::default()
    };

    let conn2 = Connection {
        name: "App 2".to_string(),
        group: "Production".to_string(),
        ..Default::default()
    };

    let conn3 = Connection {
        name: "Staging 1".to_string(),
        group: "Staging".to_string(),
        ..Default::default()
    };

    let window = MainWindow::new(vec![conn1, conn2, conn3], AppConfig::default());
    let grouped = window.grouped_connections();

    assert_eq!(grouped.len(), 2); // Production, Staging
    assert_eq!(grouped.get("Production").unwrap().len(), 2);
    assert_eq!(grouped.get("Staging").unwrap().len(), 1);
}

#[test]
fn test_connection_editor_dirty_tracking() {
    let conn = Connection::default();
    let mut editor = ConnectionEditor::new(conn, "initial_pass".to_string());
    assert!(!editor.is_dirty);

    editor.update_name("Updated Name");
    assert!(editor.is_dirty);
    assert_eq!(editor.connection.name, "Updated Name");

    editor.update_host("192.168.1.50");
    assert_eq!(editor.connection.host, "192.168.1.50");

    editor.update_port(8080);
    assert_eq!(editor.connection.port, 8080);

    editor.update_password("new_pass_456");
    assert_eq!(editor.password, "new_pass_456");
}

#[test]
fn test_preferences_window_theme_selection() {
    let config = AppConfig::default();
    let mut main_win = MainWindow::new(vec![], config);
    assert_eq!(main_win.config.theme, "default");

    main_win.set_theme("dark");
    assert_eq!(main_win.config.theme, "dark");

    main_win.set_theme("light");
    assert_eq!(main_win.config.theme, "light");
}

#[test]
fn test_discovery_dialog_add_services() {
    let mut dialog = DiscoveryDialog::new();
    assert!(dialog.discovered_services.is_empty());

    dialog.add_service(DiscoveredService {
        name: "Remote Mac".to_string(),
        protocol: "vnc".to_string(),
        host: "macbook.local".to_string(),
        port: 5900,
    });

    assert_eq!(dialog.discovered_services.len(), 1);
    assert_eq!(dialog.discovered_services[0].name, "Remote Mac");
    assert_eq!(dialog.discovered_services[0].protocol, "vnc");
    assert_eq!(dialog.discovered_services[0].port, 5900);
}

#[test]
fn test_discovery_dialog_filter_already_added() {
    use ver::models::{Connection, Protocol};

    let mut dialog = DiscoveryDialog::new();
    dialog.add_service(DiscoveredService {
        name: "Remote Mac".to_string(),
        protocol: "vnc".to_string(),
        host: "macbook.local".to_string(),
        port: 5900,
    });
    dialog.add_service(DiscoveredService {
        name: "Work Server".to_string(),
        protocol: "ssh".to_string(),
        host: "192.168.1.50".to_string(),
        port: 22,
    });

    let mut existing_conn = Connection::new_with_protocol(Protocol::Vnc);
    existing_conn.host = "macbook.local".to_string();
    existing_conn.port = 5900;

    let unadded = dialog.filter_unadded(&[existing_conn]);
    assert_eq!(unadded.len(), 1);
    assert_eq!(unadded[0].name, "Work Server");
    assert_eq!(unadded[0].host, "192.168.1.50");
}

#[test]
fn test_active_session_tracking() {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let is_running_1 = Arc::new(AtomicBool::new(true));
    let is_running_2 = Arc::new(AtomicBool::new(false));

    let mut sessions: HashMap<String, Arc<AtomicBool>> = HashMap::new();
    sessions.insert("conn-1".to_string(), is_running_1.clone());
    sessions.insert("conn-2".to_string(), is_running_2.clone());

    assert!(sessions
        .get("conn-1")
        .map(|s| s.load(Ordering::SeqCst))
        .unwrap_or(false));
    assert!(!sessions
        .get("conn-2")
        .map(|s| s.load(Ordering::SeqCst))
        .unwrap_or(false));
    assert!(!sessions
        .get("conn-3")
        .map(|s| s.load(Ordering::SeqCst))
        .unwrap_or(false));

    // Simulate session termination
    is_running_1.store(false, Ordering::SeqCst);
    assert!(!sessions
        .get("conn-1")
        .map(|s| s.load(Ordering::SeqCst))
        .unwrap_or(false));
}

fn find_widget(
    widget: &gtk::Widget,
    matches: &impl Fn(&gtk::Widget) -> bool,
) -> Option<gtk::Widget> {
    use gtk::prelude::*;
    if matches(widget) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_widget(&widget, matches) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
#[ignore = "Requires a GTK display server"]
fn gtk_quick_connect_rejects_a_superseded_target() {
    use gtk::prelude::*;
    use libadwaita as adw;
    use libadwaita::prelude::PreferencesRowExt;
    use std::{cell::RefCell, rc::Rc};
    use ver::{ui::QuickConnectDialog, Protocol};

    adw::init().unwrap();
    let parent = gtk::Window::new();
    let submitted = Rc::new(RefCell::new(Vec::new()));
    let connect = submitted.clone();
    let save = submitted.clone();
    QuickConnectDialog::show(
        &parent,
        Protocol::Rdp,
        move |conn, _| connect.borrow_mut().push(("connect", conn)),
        move |conn, _| {
            save.borrow_mut().push(("save", conn));
            false // Keep the dialog open for the next submission.
        },
    );
    let dialog = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.title().as_deref() == Some("Quick Connect"))
        .unwrap();
    let entry = |title: &str| {
        find_widget(dialog.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<adw::EntryRow>()
                .is_some_and(|row| row.title() == title)
        })
        .unwrap()
        .downcast::<adw::EntryRow>()
        .unwrap()
    };
    let button = |label: &str| {
        find_widget(dialog.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<gtk::Button>()
                .is_some_and(|b| b.label().as_deref() == Some(label))
        })
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
    };
    let target = entry("Target Address");
    let host = entry("Host");
    let connect = button("Connect");
    let save = button("Save & Connect");
    let banner = find_widget(dialog.upcast_ref(), &|widget| widget.is::<adw::Banner>())
        .unwrap()
        .downcast::<adw::Banner>()
        .unwrap();

    target.set_text("ssh://alice@first.example.test:2222");
    assert_eq!(host.text(), "first.example.test");
    assert!(connect.is_sensitive() && save.is_sensitive());
    target.set_text("rdp://second.example.test:invalid");
    assert!(banner.is_revealed());
    assert!(host.text().is_empty());
    assert!(!connect.is_sensitive() && !save.is_sensitive());
    save.emit_clicked();
    connect.emit_clicked();
    assert!(submitted.borrow().is_empty());

    target.set_text("vnc://second.example.test:5999");
    assert!(!banner.is_revealed());
    save.emit_clicked();
    host.set_text("manual.example.test");
    assert!(target.text().is_empty());
    assert!(!banner.is_revealed());
    connect.emit_clicked();
    let submissions = submitted.borrow();
    assert_eq!(submissions.len(), 2);
    for ((action, conn), expected) in submissions.iter().zip([
        ("save", "second.example.test"),
        ("connect", "manual.example.test"),
    ]) {
        assert_eq!((*action, conn.host.as_str()), expected);
        assert_eq!((conn.protocol, conn.port), (Protocol::Vnc, 5999));
        assert!(conn.username.is_empty());
    }
}

#[test]
#[ignore = "Requires a GTK display server"]
fn gtk_launch_preferences_and_shutdown() {
    use gtk::prelude::*;
    use gtk::{gio, glib};
    use libadwaita as adw;
    use libadwaita::prelude::{ComboRowExt, PreferencesRowExt};
    use std::os::unix::fs::PermissionsExt;

    const CHILD: &str = "VER_GTK_SMOKE_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let terminal = dir.path().join("ptyxis");
        std::fs::write(&terminal, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&terminal, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut path = vec![dir.path().to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "gtk_launch_preferences_and_shutdown",
                "--ignored",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("XDG_CONFIG_HOME", dir.path())
            .env("PATH", std::env::join_paths(path).unwrap())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    adw::init().unwrap();
    let app = adw::Application::builder()
        .application_id("io.github.dawiisss.ver.SmokeTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let had_window = std::rc::Rc::new(std::cell::Cell::new(false));
    let activated = had_window.clone();
    let shutdown = std::rc::Rc::new(std::cell::Cell::new(false));
    let shutdown_observed = shutdown.clone();
    app.connect_shutdown(move |_| shutdown_observed.set(true));

    app.connect_activate(move |app| {
        let conn = Connection {
            name: "SSH fixture".into(),
            host: "127.0.0.1".into(),
            ..Connection::new_with_protocol(ver::Protocol::Ssh)
        };
        let window = MainWindow::build_ui(app, vec![conn.clone()], AppConfig::default());
        window.present();
        let prefs_button = find_widget(window.upcast_ref(), &|widget| {
            widget.is::<gtk::Button>()
                && widget.tooltip_text().as_deref() == Some("Preferences (Ctrl+,)")
        })
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
        prefs_button.emit_clicked();
        let prefs = gtk::Window::list_toplevels()
            .into_iter()
            .find_map(|window| window.downcast::<adw::PreferencesWindow>().ok())
            .unwrap();
        let theme = find_widget(prefs.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<adw::ComboRow>()
                .is_some_and(|row| row.title() == "Application Theme")
        })
        .unwrap()
        .downcast::<adw::ComboRow>()
        .unwrap();

        theme.set_selected(1);
        gio::prelude::ActionGroupExt::activate_action(
            &window,
            "launch-connection",
            Some(&conn.id.to_variant()),
        );
        assert!(find_widget(window.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<gtk::Button>()
                .is_some_and(|button| button.label().as_deref() == Some("Disconnect"))
        })
        .is_some());
        let saved = ver::load_config().unwrap();
        assert_eq!(saved.theme, "dark");
        assert_eq!(saved.last_connected_id.as_deref(), Some(conn.id.as_str()));

        theme.set_selected(2);
        prefs.close();
        let id = conn.id;
        let app = app.clone();
        let activated = activated.clone();
        glib::idle_add_local_once(move || {
            let saved = ver::load_config().unwrap();
            assert_eq!(saved.theme, "light");
            assert_eq!(saved.recent_connection_ids, [id]);
            activated.set(true);
            app.quit();
        });
    });
    assert_eq!(app.run_with_args::<&str>(&[]), glib::ExitCode::SUCCESS);
    assert!(had_window.get());
    assert!(shutdown.get());
}
