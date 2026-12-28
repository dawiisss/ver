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

// Run persistence checks in a child so parallel tests never share modified environment variables.
#[cfg(target_os = "linux")]
fn in_temporary_config(test: &str) -> bool {
    const CHILD: &str = "VER_CONFIG_TEST_CHILD";
    if let Some(path) = std::env::var_os(CHILD) {
        assert_eq!(
            ver::storage::get_config_dir().unwrap(),
            std::path::Path::new(&path).join("ver")
        );
        return true;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test])
        .env(CHILD, dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && log.contains("1 passed"),
        "{log}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

#[test]
fn iced_preferences_update_and_shutdown() {
    #[cfg(target_os = "linux")]
    if !in_temporary_config("iced_preferences_update_and_shutdown") {
        return;
    }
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

    #[cfg(target_os = "linux")]
    {
        assert!(!app.config.check_updates_on_startup);
        let _ = app.update(Message::Updates(ver::ui::updates::Action::CheckOnStartup(
            true,
        )));
        assert!(ver::load_config().unwrap().check_updates_on_startup);
    }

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

#[test]
fn retry_uses_unsaved_editor_changes_and_clears_the_failure() {
    use ver::ui::session::{FailedSession, SessionViewMessage};
    use ver::ui::window::ActiveModal;

    let mut saved = Connection::new_with_protocol(Protocol::Rdp);
    saved.host = "saved.example.test".into();
    let id = saved.id.clone();
    let mut app = MainWindow::new(vec![saved.clone()], AppConfig::default());
    let mut editor = ConnectionEditor::new(saved, String::new());
    editor.update_host("edited.example.test");
    app.editor = Some(editor);
    app.failed_sessions.insert(
        id.clone(),
        FailedSession::new(id.clone(), "RDP".into(), "Failed".into(), String::new()),
    );

    let _ = app.update(Message::SessionView(SessionViewMessage::Retry(id.clone())));

    assert!(!app.failed_sessions.contains_key(&id));
    let Some(ActiveModal::Credentials(prompt)) = &app.modal else {
        panic!("Expected an RDP credentials prompt");
    };
    assert_eq!(prompt.connection.host, "edited.example.test");
    assert_eq!(app.connections[0].host, "saved.example.test");
}

mod navigation {
    use super::*;
    use ver::ui::editor::EditorMessage;
    use ver::ui::sidebar::SidebarMessage;
    use ver::ui::window::{ActiveModal, Departure, RightPane, ShortcutAction};

    fn window() -> MainWindow {
        let connections = ["alpha", "beta"]
            .into_iter()
            .map(|name| Connection {
                id: name.into(),
                name: name.into(),
                host: format!("{name}.example.test"),
                ..Connection::new_with_protocol(Protocol::Rdp)
            })
            .collect();
        MainWindow::new(connections, AppConfig::default())
    }

    fn select(app: &mut MainWindow, id: &str) {
        let _ = app.update(Message::Sidebar(SidebarMessage::Select(id.into())));
    }

    #[test]
    fn switching_or_quitting_requires_discarding_unsaved_edits() {
        let mut app = window();
        select(&mut app, "alpha");
        let _ = app.update(Message::Editor(EditorMessage::NameChanged("Edited".into())));
        select(&mut app, "alpha");
        assert!(app.modal.is_none());
        select(&mut app, "beta");
        assert!(matches!(
            app.modal,
            Some(ActiveModal::Unsaved(Departure::Select(_)))
        ));
        let _ = app.update(Message::Shortcut(ShortcutAction::Escape));
        assert_eq!(app.editor.as_ref().unwrap().connection.name, "Edited");
        let _ = app.update(Message::Quit);
        assert!(matches!(
            app.modal,
            Some(ActiveModal::Unsaved(Departure::Quit))
        ));
        let _ = app.update(Message::CloseModal);
        select(&mut app, "beta");
        let _ = app.update(Message::DiscardChanges);
        assert_eq!(app.selected_id.as_deref(), Some("beta"));
        assert_eq!(app.connections[0].name, "alpha");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn draft_is_only_persisted_on_save() {
        if !in_temporary_config("navigation::draft_is_only_persisted_on_save") {
            return;
        }
        let mut app = MainWindow::new(
            vec![],
            AppConfig {
                default_protocol: Protocol::Ssh,
                ..Default::default()
            },
        );
        let _ = app.update(Message::Shortcut(ShortcutAction::NewConnection));
        let _ = app.update(Message::Editor(EditorMessage::NameChanged("Büro".into())));
        let _ = app.update(Message::Editor(EditorMessage::HostChanged(
            "127.0.0.1".into(),
        )));
        assert!(!ver::storage::get_connections_file_path().unwrap().exists());
        let _ = app.update(Message::Shortcut(ShortcutAction::SaveEditor));
        let saved = ver::load_connections().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "Büro");
        assert_eq!(app.selected_id.as_ref(), Some(&saved[0].id));
        assert!(!app.editor.as_ref().unwrap().is_dirty);
    }

    #[test]
    fn cancelling_a_draft_returns_to_the_saved_profile() {
        let mut app = window();
        select(&mut app, "beta");
        let _ = app.update(Message::Shortcut(ShortcutAction::NewConnection));
        assert!(app.selected_id.is_none());
        assert!(app.editor.as_ref().unwrap().connection.name.is_empty());
        let _ = app.update(Message::Shortcut(ShortcutAction::SaveEditor));
        assert!(app.editor.as_ref().unwrap().validation_error.is_some());
        let _ = app.update(Message::Editor(EditorMessage::NameChanged("Draft".into())));
        let _ = app.update(Message::Editor(EditorMessage::CancelDraft));
        assert!(matches!(
            app.modal,
            Some(ActiveModal::Unsaved(Departure::CancelDraft))
        ));
        let _ = app.update(Message::DiscardChanges);
        assert_eq!(app.selected_id.as_deref(), Some("beta"));
        assert_eq!(app.right_pane, RightPane::Editor);
        assert_eq!(app.connections.len(), 2);
    }

    #[test]
    fn enter_selects_filtered_result_and_escape_closes_dialog_before_clearing_search() {
        let mut app = window();
        app.set_search_filter("bet");
        let _ = app.update(Message::Sidebar(SidebarMessage::SelectFirst));
        assert_eq!(app.selected_id.as_deref(), Some("beta"));
        let _ = app.update(Message::Shortcut(ShortcutAction::QuickConnect));
        let _ = app.update(Message::Shortcut(ShortcutAction::NewConnection));
        assert!(matches!(app.modal, Some(ActiveModal::QuickConnect(_))));
        assert_eq!(app.selected_id.as_deref(), Some("beta"));
        let _ = app.update(Message::Shortcut(ShortcutAction::Escape));
        assert!(app.modal.is_none());
        assert_eq!(app.search_query, "bet");
        let _ = app.update(Message::Shortcut(ShortcutAction::Escape));
        assert!(app.search_query.is_empty());
    }

    #[test]
    fn late_keyring_result_preserves_typed_password() {
        let mut app = window();
        select(&mut app, "alpha");
        assert!(!app.editor.as_ref().unwrap().password_loaded);
        let _ = app.update(Message::Editor(EditorMessage::PasswordChanged(
            "typed".into(),
        )));
        let _ = app.update(Message::PasswordLoaded {
            conn_id: "alpha".into(),
            generation: 1,
            result: Ok(Some("old".into())),
        });
        let editor = app.editor.as_ref().unwrap();
        assert_eq!(editor.password, "typed");
        assert!(editor.is_dirty);
    }
}

#[test]
fn update_checks_are_opt_in_and_can_retry_without_replacing_an_open_draft() {
    use ver::ui::updates::{Action, State};
    use ver::ui::window::{ActiveModal, ShortcutAction};
    let config: AppConfig = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(!config.check_updates_on_startup);
    let mut app = MainWindow::new(vec![], config);
    let _ = app.update(Message::Shortcut(ShortcutAction::NewConnection));
    app.editor.as_mut().unwrap().update_name("Draft");
    let _ = app.update(Message::Preferences(PreferencesMessage::Updates));
    assert!(matches!(app.modal, Some(ActiveModal::About)));
    assert!(matches!(app.updates, State::Idle));
    let _ = app.update(Message::Updates(Action::Check));
    assert!(matches!(app.updates, State::Checking));
    let _ = app.update(Message::CloseModal);
    let _ = app.update(Message::Updates(Action::Checked(Err("Offline".into()))));
    assert!(matches!(app.updates, State::Failed(_)));
    let _ = app.update(Message::Updates(Action::Check));
    let _ = app.update(Message::Updates(Action::Checked(Ok(None))));
    assert!(matches!(app.updates, State::Current));
    let _ = app.update(Message::Updates(Action::Install));
    assert!(matches!(app.updates, State::Current));
    assert!(app.modal.is_none());
    assert_eq!(app.editor.as_ref().unwrap().connection.name, "Draft");
}

#[test]
fn credential_profiles_crud_links_and_clears_references_on_delete() {
    #[cfg(target_os = "linux")]
    if !in_temporary_config("credential_profiles_crud_links_and_clears_references_on_delete") {
        return;
    }
    use ver::ui::credential_profiles_dialog::CredentialProfilesMessage;
    use ver::ui::editor::{CredentialChoice, EditorMessage};
    use ver::ui::window::{ActiveModal, ModalKind};

    let mut conn = Connection::new_with_protocol(Protocol::Ssh);
    conn.id = "srv-1".into();
    conn.name = "Web 01".into();
    conn.host = "10.0.0.10".into();

    let mut app = MainWindow::new(vec![conn], AppConfig::default());
    let _ = app.update(Message::OpenModal(ModalKind::CredentialProfiles));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::CredentialProfiles(_))
    ));

    let _ = app.update(Message::CredentialProfiles(
        CredentialProfilesMessage::NameChanged("Homelab Root".into()),
    ));
    let _ = app.update(Message::CredentialProfiles(
        CredentialProfilesMessage::UsernameChanged("root".into()),
    ));
    let _ = app.update(Message::CredentialProfiles(
        CredentialProfilesMessage::SshIdentityFileChanged("~/.ssh/homelab".into()),
    ));
    let _ = app.update(Message::CredentialProfiles(CredentialProfilesMessage::Save));

    assert_eq!(app.credential_profiles.len(), 1);
    let prof_id = app.credential_profiles[0].id.clone();
    assert_eq!(app.credential_profiles[0].name, "Homelab Root");

    let _ = app.update(Message::CloseModal);
    let _ = app.update(Message::Sidebar(ver::ui::sidebar::SidebarMessage::Select(
        "srv-1".into(),
    )));
    let _ = app.update(Message::Editor(EditorMessage::CredentialProfileChanged(
        CredentialChoice::Profile {
            id: prof_id.clone(),
            name: "Homelab Root".into(),
        },
    )));
    let _ = app.update(Message::Editor(EditorMessage::Save));
    assert_eq!(
        app.connections[0].credential_profile_id.as_deref(),
        Some(prof_id.as_str())
    );

    // Deleting the profile clears the reference from the connection and open editor.
    let _ = app.update(Message::OpenModal(ModalKind::CredentialProfiles));
    let _ = app.update(Message::CredentialProfiles(
        CredentialProfilesMessage::Delete(prof_id),
    ));
    assert!(app.credential_profiles.is_empty());
    assert_eq!(app.connections[0].credential_profile_id, None);
    assert_eq!(
        app.editor
            .as_ref()
            .unwrap()
            .connection
            .credential_profile_id,
        None
    );
}

#[test]
fn preferences_persist_terminal_tray_probe_and_window_geometry() {
    #[cfg(target_os = "linux")]
    if !in_temporary_config("preferences_persist_terminal_tray_probe_and_window_geometry") {
        return;
    }
    use ver::ui::preferences::{ProbeIntervalChoice, TerminalChoice};

    let mut app = MainWindow::new(vec![], AppConfig::default());
    let _ = app.update(Message::Preferences(
        PreferencesMessage::PreferredTerminalChanged(TerminalChoice::Named("alacritty".into())),
    ));
    let _ = app.update(Message::Preferences(
        PreferencesMessage::CloseToTrayToggled(false),
    ));
    let _ = app.update(Message::Preferences(
        PreferencesMessage::ProbeOnStartupToggled(false),
    ));
    let _ = app.update(Message::Preferences(
        PreferencesMessage::ProbeIntervalChanged(ProbeIntervalChoice::Minutes1),
    ));

    assert_eq!(app.config.preferred_terminal, "alacritty");
    assert!(!app.config.close_to_tray);
    assert!(!app.config.probe_on_startup);
    assert_eq!(app.config.probe_interval_secs, 60);

    let win_id = iced::window::Id::unique();
    let _ = app.update(Message::WindowOpened(win_id));
    let _ = app.update(Message::WindowResized(
        win_id,
        iced::Size::new(1340.0, 860.0),
    ));
    let _ = app.update(Message::WindowMoved(iced::Point::new(140.0, 90.0)));
    let _ = app.update(Message::WindowCloseRequested(win_id));

    assert_eq!(app.config.window_width, Some(1340));
    assert_eq!(app.config.window_height, Some(860));
    assert_eq!(app.config.window_x, Some(140));
    assert_eq!(app.config.window_y, Some(90));

    let settings = MainWindow::main_window_settings_for(&app.config);
    assert_eq!(settings.size, iced::Size::new(1340.0, 860.0));
    assert!(matches!(
        settings.position,
        iced::window::Position::Specific(p) if p == iced::Point::new(140.0, 90.0)
    ));

    #[cfg(target_os = "linux")]
    {
        let reloaded = ver::storage::load_config().unwrap();
        assert_eq!(reloaded.preferred_terminal, "alacritty");
        assert!(!reloaded.close_to_tray);
        assert!(!reloaded.probe_on_startup);
        assert_eq!(reloaded.probe_interval_secs, 60);
        assert_eq!(reloaded.window_width, Some(1340));
        assert_eq!(reloaded.window_height, Some(860));
    }
}

#[test]
fn sidebar_filters_collapsible_groups_tags_notes_and_context_menu() {
    #[cfg(target_os = "linux")]
    if !in_temporary_config("sidebar_filters_collapsible_groups_tags_notes_and_context_menu") {
        return;
    }
    use ver::prober::HostStatus;
    use ver::ui::editor::EditorMessage;
    use ver::ui::sidebar::{ProtocolFilter, SidebarMessage};
    use ver::ui::window::{ActiveModal, ContextMenuAction, ShortcutAction};

    let mut c1 = Connection::new_with_protocol(Protocol::Ssh);
    c1.id = "ssh-1".into();
    c1.name = "Bastion".into();
    c1.host = "10.0.0.1".into();
    c1.group = "Prod".into();

    let mut c2 = Connection::new_with_protocol(Protocol::Rdp);
    c2.id = "rdp-1".into();
    c2.name = "Workstation".into();
    c2.host = "10.0.0.2".into();
    c2.group = "Office".into();

    let mut app = MainWindow::new(vec![c1, c2], AppConfig::default());
    app.host_statuses
        .insert("ssh-1".into(), HostStatus::Online { latency_ms: 4 });

    // Edit tags and notes in editor.
    let _ = app.update(Message::Sidebar(SidebarMessage::Select("ssh-1".into())));
    let _ = app.update(Message::Editor(EditorMessage::TagsChanged(
        "prod, #gateway".into(),
    )));
    let _ = app.update(Message::Editor(EditorMessage::NotesAction(
        iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(
            std::sync::Arc::new("Primary jump box".into()),
        )),
    )));
    let _ = app.update(Message::Editor(EditorMessage::Save));
    assert_eq!(app.connections[0].tags, vec!["prod", "gateway"]);
    assert_eq!(app.connections[0].notes, "Primary jump box");

    // Collapsible groups persist in config.
    let _ = app.update(Message::Sidebar(SidebarMessage::ToggleGroup("Prod".into())));
    assert!(app.config.is_group_collapsed("Prod"));
    let _ = app.update(Message::Sidebar(SidebarMessage::ToggleGroup("Prod".into())));
    assert!(!app.config.is_group_collapsed("Prod"));

    // Filter chips & Escape reset.
    let _ = app.update(Message::Sidebar(SidebarMessage::ProtocolFilterChanged(
        ProtocolFilter::Ssh,
    )));
    let _ = app.update(Message::Sidebar(SidebarMessage::ToggleOnlineOnly));
    assert_eq!(app.sidebar_filter.protocol, ProtocolFilter::Ssh);
    assert!(app.sidebar_filter.online_only);

    // Context menu open, Escape dismisses menu first, then second Escape resets filters.
    let _ = app.update(Message::CursorMoved(iced::Point::new(120.0, 220.0)));
    let _ = app.update(Message::Sidebar(SidebarMessage::OpenContextMenu(
        "rdp-1".into(),
    )));
    assert!(app.context_menu.is_some());
    let _ = app.update(Message::Shortcut(ShortcutAction::Escape));
    assert!(app.context_menu.is_none());
    assert!(app.sidebar_filter.online_only);
    let _ = app.update(Message::Shortcut(ShortcutAction::Escape));
    assert!(!app.sidebar_filter.online_only);
    assert_eq!(app.sidebar_filter.protocol, ProtocolFilter::All);

    // Context menu actions: Pin and Delete prompt.
    let _ = app.update(Message::ContextMenu(ContextMenuAction::TogglePin(
        "rdp-1".into(),
    )));
    assert!(app.connections[1].pinned);
    let _ = app.update(Message::ContextMenu(ContextMenuAction::Delete(
        "rdp-1".into(),
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ConfirmDelete { ref conn_id, .. }) if conn_id == "rdp-1"
    ));
}
