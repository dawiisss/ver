use ver::models::{AppConfig, Connection, Protocol};
use ver::ui::preferences::{PreferencesMessage, ThemeChoice};
use ver::ui::quick_connect::{QuickConnectDialog, QuickConnectMessage};
use ver::ui::{ConnectionEditor, DiscoveredService, DiscoveryDialog, MainWindow, Message};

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

    is_running_1.store(false, Ordering::SeqCst);
    assert!(!sessions
        .get("conn-1")
        .map(|s| s.load(Ordering::SeqCst))
        .unwrap_or(false));
}

#[test]
fn iced_quick_connect_rejects_a_superseded_target() {
    let mut qc = QuickConnectDialog::new(Protocol::Rdp);

    qc.apply(QuickConnectMessage::TargetChanged(
        "ssh://alice@first.example.test:2222".to_string(),
    ));
    assert_eq!(qc.host, "first.example.test");
    assert_eq!(qc.protocol, Protocol::Ssh);
    assert_eq!(qc.port_text, "2222");
    assert!(qc.can_submit());

    // Entering an invalid target must clear the superseded host and block submission.
    qc.apply(QuickConnectMessage::TargetChanged(
        "rdp://second.example.test:invalid".to_string(),
    ));
    assert!(qc.error.is_some());
    assert!(qc.host.is_empty());
    assert!(!qc.can_submit());
    assert!(qc.build_connection().is_err());

    // Entering a valid target recovers cleanly.
    qc.apply(QuickConnectMessage::TargetChanged(
        "vnc://second.example.test:5999".to_string(),
    ));
    assert!(qc.error.is_none());
    let (conn1, _) = qc.build_connection().unwrap();
    assert_eq!(conn1.host, "second.example.test");
    assert_eq!((conn1.protocol, conn1.port), (Protocol::Vnc, 5999));
    assert!(conn1.username.is_empty());

    // Editing host manually clears target_address while keeping protocol/port.
    qc.apply(QuickConnectMessage::HostChanged(
        "manual.example.test".to_string(),
    ));
    assert!(qc.target_address.is_empty());
    assert!(qc.error.is_none());
    let (conn2, _) = qc.build_connection().unwrap();
    assert_eq!(conn2.host, "manual.example.test");
    assert_eq!((conn2.protocol, conn2.port), (Protocol::Vnc, 5999));
}

#[test]
fn iced_preferences_update_and_shutdown() {
    let mut app = MainWindow::new(vec![], AppConfig::default());
    assert_eq!(app.config.theme, "default");

    let _ = app.update(Message::Preferences(PreferencesMessage::ThemeChanged(
        ThemeChoice::Dark,
    )));
    assert_eq!(app.config.theme, "dark");

    let _ = app.update(Message::Preferences(
        PreferencesMessage::DefaultProtocolChanged(Protocol::Ssh),
    ));
    assert_eq!(app.config.default_protocol, Protocol::Ssh);

    app.shutdown_all_sessions();
    assert!(app.pending_tunnels.is_empty());
}

#[test]
fn iced_failed_session_retains_error_reason_and_logs() {
    use ver::ui::session::{ExternalSessionEvent, SessionBusEvent};
    use ver::ui::window::RightPane;

    let mut conn = Connection::new_with_protocol(Protocol::Rdp);
    conn.name = "Broken RDP".to_string();
    conn.host = "192.0.2.1".to_string();
    let conn_id = conn.id.clone();

    let mut app = MainWindow::new(vec![conn.clone()], AppConfig::default());
    // Simulate a tracked child exiting non-zero after logging stderr.
    #[cfg(unix)]
    let child = std::process::Command::new("sh")
        .args(["-c", "exit 0"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    #[cfg(windows)]
    let child = std::process::Command::new("cmd")
        .args(["/C", "exit 0"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let (tx, _rx) = async_channel::bounded(8);
    let session = ver::ui::session::start_tracking(child, None, &conn, 42, tx);
    app.active_sessions.insert(conn_id.clone(), session);
    app.right_pane = RightPane::Session(conn_id.clone());

    let _ = app.update(Message::SessionEvent(SessionBusEvent {
        conn_id: conn_id.clone(),
        token: 42,
        event: ExternalSessionEvent::Log("ERRCONNECT_AUTHENTICATION_FAILED\n".to_string()),
    }));
    let _ = app.update(Message::SessionEvent(SessionBusEvent {
        conn_id: conn_id.clone(),
        token: 42,
        event: ExternalSessionEvent::Exit {
            success: false,
            exit_code: Some(131),
            handed_off: false,
        },
    }));

    assert!(!app.active_sessions.contains_key(&conn_id));
    assert_eq!(app.right_pane, RightPane::Session(conn_id.clone()));
    let failed = app
        .failed_sessions
        .get(&conn_id)
        .expect("failed session should be preserved for user inspection");
    assert!(failed.reason.contains("131"));
    assert!(failed.log_text.contains("ERRCONNECT_AUTHENTICATION_FAILED"));
    assert_eq!(failed.summary_line(), "ERRCONNECT_AUTHENTICATION_FAILED");
    assert!(app.toasts.iter().any(|t| t.is_error));
}

#[test]
fn iced_rdp_without_password_opens_credentials_prompt() {
    use ver::ui::editor::EditorMessage;
    use ver::ui::window::ActiveModal;

    let mut conn = Connection::new_with_protocol(Protocol::Rdp);
    conn.name = "Windows Box".to_string();
    conn.host = "192.168.50.5".to_string();
    conn.username = "alice".to_string();
    conn.advanced_settings.rdp_domain = "CORP".to_string();

    let mut app = MainWindow::new(vec![conn.clone()], AppConfig::default());
    app.selected_id = Some(conn.id.clone());
    app.editor = Some(ConnectionEditor::new(conn, String::new()));

    let _ = app.update(Message::Editor(EditorMessage::Connect));

    match &app.modal {
        Some(ActiveModal::Credentials(prompt)) => {
            assert_eq!(prompt.username, "alice");
            assert_eq!(prompt.domain, "CORP");
            assert!(prompt.is_saved_connection);
            assert!(!prompt.remember);
        }
        other => panic!("Expected Credentials modal, got {:?}", other),
    }
}
