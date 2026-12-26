use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::alignment::Vertical;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::mouse;
use iced::widget::{
    button, column, container, mouse_area, operation, row, rule, space, stack, text, tooltip,
};
use iced::{
    clipboard, event, system, window, Alignment, Element, Event, Length, Subscription, Task, Theme,
};

use crate::importers::{export_connections_json, export_rdp_file, merge_imported_connections};
use crate::launcher::{self, SshTunnel};
use crate::models::{recent_connections, AppConfig, Connection, Protocol};
use crate::network;
use crate::prober::{probe_host_async, spawn_batch_probe, HostStatus};
use crate::secrets;
use crate::storage;
use crate::tray::{self, TrayMessage};
use crate::ui::components::{
    info_banner, modal_overlay, toast_stack, toolbar_icon_button, ToastItem,
};
use crate::ui::credentials_dialog::{CredentialsMessage, CredentialsPrompt};
use crate::ui::discovery::{DiscoveryMessage, DiscoveryModalState, ScanEvent};
use crate::ui::editor::{ConnectionEditor, EditorMessage};
use crate::ui::export_dialog::{ExportDialog, ExportMessage};
use crate::ui::icons::{colored_icon, icon, IconKind};
use crate::ui::import_dialog::{ImportDialog, ImportMessage};
use crate::ui::preferences::{PreferencesMessage, PreferencesWindow};
use crate::ui::quick_connect::{self, QuickConnectDialog, QuickConnectMessage};
use crate::ui::session::{
    self, ActiveSession, ExternalSessionEvent, FailedSession, PendingTunnel, SessionBusEvent,
    SessionViewMessage,
};
use crate::ui::shortcuts::ShortcutsDialog;
use crate::ui::sidebar::{self, SidebarMessage};
use crate::ui::theme::{self, VerColors};

#[derive(Debug, Clone)]
pub enum ActiveModal {
    QuickConnect(QuickConnectDialog),
    Credentials(Box<CredentialsPrompt>),
    Discovery(DiscoveryModalState),
    Import(ImportDialog),
    Export(ExportDialog),
    Preferences,
    Shortcuts,
    About,
    ConfirmDelete { conn_id: String, conn_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RightPane {
    Welcome,
    Editor,
    Session(String),
}

#[derive(Clone)]
pub struct AppBoot {
    pub connections: Vec<Connection>,
    pub config: AppConfig,
    pub tray_rx: Option<async_channel::Receiver<TrayMessage>>,
    pub system_dark: bool,
}

pub struct VerApp {
    pub connections: Vec<Connection>,
    pub config: AppConfig,
    pub selected_id: Option<String>,
    pub search_query: String,
    pub editor: Option<ConnectionEditor>,
    pub right_pane: RightPane,
    pub modal: Option<ActiveModal>,
    pub host_statuses: HashMap<String, HostStatus>,
    pub active_sessions: HashMap<String, ActiveSession>,
    pub failed_sessions: HashMap<String, FailedSession>,
    pub pending_tunnels: HashMap<String, PendingTunnel>,
    pub toasts: Vec<ToastItem>,
    pub corrupt_banner: Option<String>,
    pub system_dark: bool,
    pub window_id: Option<window::Id>,
    password_gen: u64,
    next_toast_id: u64,
    next_session_token: u64,
    tray_rx: Option<async_channel::Receiver<TrayMessage>>,
    session_tx: async_channel::Sender<SessionBusEvent>,
    session_rx: async_channel::Receiver<SessionBusEvent>,
    discovery_tx: async_channel::Sender<(u64, ScanEvent)>,
    discovery_rx: async_channel::Receiver<(u64, ScanEvent)>,
    probe_tx: async_channel::Sender<(String, HostStatus)>,
    probe_rx: async_channel::Receiver<(String, HostStatus)>,
}

/// Type alias preserved for backward compatibility with existing tests.
pub type MainWindow = VerApp;

#[derive(Clone)]
pub struct TunnelBox(pub Arc<Mutex<Option<SshTunnel>>>);

impl std::fmt::Debug for TunnelBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TunnelBox(..)")
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(window::Id),
    WindowClosed(window::Id),
    WindowCloseRequested(window::Id),
    DragWindow,
    DragResizeWindow(window::Direction),
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindowButton,
    SystemThemeChanged(iced::theme::Mode),
    Sidebar(SidebarMessage),
    Editor(EditorMessage),
    SessionView(SessionViewMessage),
    QuickConnect(QuickConnectMessage),
    Credentials(CredentialsMessage),
    Discovery(DiscoveryMessage),
    Import(ImportMessage),
    Export(ExportMessage),
    Preferences(PreferencesMessage),
    OpenModal(ModalKind),
    CloseModal,
    ConfirmDelete,
    DismissCorruptBanner,
    DismissToast(u64),
    RefreshProbes,
    ProbeUpdate(String, HostStatus),
    WolPollFinished {
        conn_id: String,
        conn_name: String,
        status: HostStatus,
    },
    PasswordLoaded {
        conn_id: String,
        generation: u64,
        result: Result<Option<String>, String>,
    },
    LaunchPasswordLoaded {
        conn: Connection,
        result: Result<Option<String>, String>,
    },
    TunnelOpened {
        conn: Connection,
        pass: String,
        result: Result<TunnelBox, String>,
    },
    SessionEvent(SessionBusEvent),
    Tray(TrayMessage),
    BrowseResult {
        target: BrowseTarget,
        path: Option<PathBuf>,
    },
    Shortcut(ShortcutAction),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    QuickConnect,
    Discovery,
    Import,
    Export,
    Preferences,
    Shortcuts,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseTarget {
    RdpSharedFolder,
    SshIdentityFile,
    SshTunnelIdentityFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    QuickConnect,
    NewConnection,
    SaveEditor,
    FocusSearch,
    SelectPrev,
    SelectNext,
    Preferences,
    Discovery,
    Import,
    Export,
    Refresh,
    Quit,
    ConnectSelected,
    DeleteSelected,
    TogglePinSelected,
    Shortcuts,
    Escape,
}

impl VerApp {
    /// Headless constructor (used by unit and integration tests).
    pub fn new(connections: Vec<Connection>, config: AppConfig) -> Self {
        let (session_tx, session_rx) = async_channel::bounded(512);
        let (discovery_tx, discovery_rx) = async_channel::bounded(512);
        let (probe_tx, probe_rx) = async_channel::bounded(512);
        let corrupt_banner = if storage::was_corrupt_backup_failed() {
            Some(
                "Warning: connections.json was corrupt and could not be backed up automatically."
                    .to_string(),
            )
        } else if storage::was_corrupt_backup_created() {
            Some(
                "Notice: connections.json was unreadable and backed up before resetting."
                    .to_string(),
            )
        } else {
            None
        };

        Self {
            connections,
            config,
            selected_id: None,
            search_query: String::new(),
            editor: None,
            right_pane: RightPane::Welcome,
            modal: None,
            host_statuses: HashMap::new(),
            active_sessions: HashMap::new(),
            failed_sessions: HashMap::new(),
            pending_tunnels: HashMap::new(),
            toasts: Vec::new(),
            corrupt_banner,
            system_dark: theme::detect_system_dark(),
            window_id: None,
            password_gen: 0,
            next_toast_id: 1,
            next_session_token: 1,
            tray_rx: None,
            session_tx,
            session_rx,
            discovery_tx,
            discovery_rx,
            probe_tx,
            probe_rx,
        }
    }

    pub fn main_window_settings() -> window::Settings {
        let icon = tray::decode_rgba_png(include_bytes!("../../data/io.github.dawiisss.ver.png"))
            .and_then(|(w, h, rgba)| window::icon::from_rgba(rgba, w, h).ok());
        window::Settings {
            size: iced::Size::new(1120.0, 740.0),
            min_size: Some(iced::Size::new(820.0, 560.0)),
            decorations: false,
            icon,
            exit_on_close_request: false,
            ..Default::default()
        }
    }

    fn open_or_focus_window(&mut self) -> Task<Message> {
        if let Some(id) = self.window_id {
            return window::gain_focus(id);
        }
        let (id, task) = window::open(Self::main_window_settings());
        self.window_id = Some(id);
        task.map(Message::WindowOpened)
    }

    pub fn boot(boot: AppBoot) -> (Self, Task<Message>) {
        let mut app = Self::new(boot.connections, boot.config);
        app.tray_rx = boot.tray_rx;
        app.system_dark = boot.system_dark;

        tray::update_launch_menu(&app.config, &app.connections);

        let open_task = app.open_or_focus_window();
        let mut tasks = vec![open_task, system::theme().map(Message::SystemThemeChanged)];

        app.trigger_probes();

        // Select first connection if available
        let first_id = {
            let mut sorted: Vec<&Connection> = app.connections.iter().collect();
            sorted.sort_by(|a, b| sidebar::compare_connections(a, b));
            sorted.first().map(|c| c.id.clone())
        };
        if let Some(id) = first_id {
            tasks.push(app.select_connection(id));
        }

        // Auto-connect last session if enabled (falling back to recent saved sessions)
        if let Some(conn) = app.config.auto_connect_target(&app.connections).cloned() {
            tasks.push(app.begin_launch_saved(conn));
        }

        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        "VER — Very Easy Remote Manager".to_string()
    }

    pub fn title_window(&self, _window: window::Id) -> String {
        self.title()
    }

    pub fn theme(&self) -> Theme {
        theme::resolve_theme(&self.config.theme, self.system_dark)
    }

    pub fn theme_window(&self, _window: window::Id) -> Theme {
        self.theme()
    }

    pub fn view_window(&self, _window: window::Id) -> Element<'_, Message> {
        self.view()
    }

    pub fn set_search_filter(&mut self, query: &str) {
        self.search_query = query.to_string();
    }

    pub fn set_theme(&mut self, theme_name: &str) {
        self.config.theme = theme_name.to_string();
    }

    pub fn filtered_connections(&self) -> Vec<&Connection> {
        self.connections
            .iter()
            .filter(|c| sidebar::matches_query(c, &self.search_query))
            .collect()
    }

    pub fn grouped_connections(&self) -> BTreeMap<String, Vec<&Connection>> {
        let mut map: BTreeMap<String, Vec<&Connection>> = BTreeMap::new();
        for conn in self.filtered_connections() {
            map.entry(conn.effective_group().to_string())
                .or_default()
                .push(conn);
        }
        map
    }

    fn push_toast(&mut self, message: impl Into<String>, is_error: bool) -> Task<Message> {
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        self.toasts.push(ToastItem {
            id,
            message: message.into(),
            is_error,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        let delay = if is_error {
            Duration::from_secs(7)
        } else {
            Duration::from_millis(3500)
        };
        Task::perform(
            async move {
                tokio::time::sleep(delay).await;
                id
            },
            Message::DismissToast,
        )
    }

    fn trigger_probes(&mut self) {
        if self.connections.is_empty() {
            return;
        }
        let targets: Vec<(String, String, u16)> = self
            .connections
            .iter()
            .filter(|c| !c.host.trim().is_empty())
            .map(|c| {
                self.host_statuses.insert(c.id.clone(), HostStatus::Probing);
                (c.id.clone(), c.host.clone(), c.resolve_port())
            })
            .collect();

        spawn_batch_probe(
            targets,
            Duration::from_millis(1200),
            16,
            self.probe_tx.clone(),
        );
    }

    fn select_connection(&mut self, conn_id: String) -> Task<Message> {
        let Some(conn) = self.connections.iter().find(|c| c.id == conn_id).cloned() else {
            return Task::none();
        };
        self.selected_id = Some(conn_id.clone());

        let mut editor = ConnectionEditor::new(conn.clone(), String::new());
        editor.password_loaded = conn.protocol == Protocol::Ssh;
        self.editor = Some(editor);

        if self.active_sessions.contains_key(&conn_id)
            || self.pending_tunnels.contains_key(&conn_id)
            || self.failed_sessions.contains_key(&conn_id)
        {
            self.right_pane = RightPane::Session(conn_id.clone());
        } else {
            self.right_pane = RightPane::Editor;
        }

        if conn.protocol == Protocol::Ssh {
            return Task::none();
        }

        self.password_gen = self.password_gen.wrapping_add(1);
        let generation = self.password_gen;
        let id_for_fetch = conn_id.clone();
        Task::perform(
            async move {
                let res = secrets::get_password(&id_for_fetch)
                    .await
                    .map_err(|e| format!("{:#}", e));
                (id_for_fetch, generation, res)
            },
            |(conn_id, generation, result)| Message::PasswordLoaded {
                conn_id,
                generation,
                result,
            },
        )
    }

    fn create_new_connection(&mut self) -> Task<Message> {
        let mut conn = Connection::new_with_protocol(self.config.default_protocol);
        conn.name = "New Connection".to_string();
        conn.advanced_settings.vnc_color_level = self.config.default_vnc_color_level;
        let id = conn.id.clone();

        if let Err(err) = storage::update_connections(&mut self.connections, |list| {
            list.push(conn.clone());
        }) {
            return self.push_toast(format!("Failed to save new connection: {:#}", err), true);
        }

        tray::update_launch_menu(&self.config, &self.connections);
        self.selected_id = Some(id);
        let mut editor = ConnectionEditor::new(conn, String::new());
        editor.is_dirty = true;
        self.editor = Some(editor);
        self.right_pane = RightPane::Editor;
        Task::none()
    }

    fn save_current_editor(&mut self) -> Task<Message> {
        let Some(editor) = self.editor.as_mut() else {
            return Task::none();
        };
        if let Err(err) = editor.validate() {
            editor.validation_error = Some(err.clone());
            return self.push_toast(err, true);
        }

        let updated = editor.connection.clone();
        let password = editor.password.clone();
        let password_loaded = editor.password_loaded;
        let is_ssh = updated.protocol == Protocol::Ssh;

        if let Err(err) = storage::update_connections(&mut self.connections, |list| {
            if let Some(existing) = list.iter_mut().find(|c| c.id == updated.id) {
                *existing = updated.clone();
            } else {
                list.push(updated.clone());
            }
        }) {
            return self.push_toast(format!("Failed to save connection: {:#}", err), true);
        }

        editor.is_dirty = false;
        tray::update_launch_menu(&self.config, &self.connections);

        let toast_task = self.push_toast(format!("Saved '{}'", updated.name), false);

        if is_ssh || !password_loaded {
            return toast_task;
        }

        let id = updated.id.clone();
        let secret_task = Task::perform(
            async move {
                if password.is_empty() {
                    secrets::delete_password(&id).await
                } else {
                    secrets::set_password(&id, &password).await
                }
            },
            |res| {
                if let Err(err) = res {
                    eprintln!("Keyring save error: {:#}", err);
                }
                Message::DismissToast(0)
            },
        );
        Task::batch([toast_task, secret_task])
    }

    fn duplicate_selected(&mut self) -> Task<Message> {
        let Some(src) = self.editor.as_ref().map(|e| e.connection.clone()) else {
            return Task::none();
        };
        let mut copy = src.clone();
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name = format!("{} (Copy)", src.name);
        let new_id = copy.id.clone();

        if let Err(err) = storage::update_connections(&mut self.connections, |list| {
            list.push(copy);
        }) {
            return self.push_toast(format!("Failed to duplicate: {:#}", err), true);
        }

        tray::update_launch_menu(&self.config, &self.connections);
        let t1 = self.select_connection(new_id);
        let t2 = self.push_toast("Duplicated connection", false);
        Task::batch([t1, t2])
    }

    fn delete_connection(&mut self, conn_id: String) -> Task<Message> {
        if let Some(session) = self.active_sessions.remove(&conn_id) {
            session.disconnect();
        }
        self.failed_sessions.remove(&conn_id);
        if let Some(pending) = self.pending_tunnels.remove(&conn_id) {
            pending.cancel();
        }

        let removed_name = self
            .connections
            .iter()
            .find(|c| c.id == conn_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();

        if let Err(err) = storage::update_connections(&mut self.connections, |list| {
            list.retain(|c| c.id != conn_id);
        }) {
            return self.push_toast(format!("Failed to delete: {:#}", err), true);
        }

        let _ = storage::update_config(&mut self.config, |cfg| {
            cfg.recent_connection_ids.retain(|id| id != &conn_id);
            if cfg.last_connected_id.as_deref() == Some(conn_id.as_str()) {
                cfg.last_connected_id = None;
            }
        });
        tray::update_launch_menu(&self.config, &self.connections);

        if self.selected_id.as_deref() == Some(conn_id.as_str()) {
            self.selected_id = None;
            self.editor = None;
            self.right_pane = RightPane::Welcome;
        }

        let id_for_secret = conn_id.clone();
        let secret_task = Task::perform(
            async move {
                let _ = secrets::delete_password(&id_for_secret).await;
            },
            |_| Message::DismissToast(0),
        );
        let toast_task = self.push_toast(format!("Deleted '{}'", removed_name), false);
        Task::batch([secret_task, toast_task])
    }

    fn toggle_pin(&mut self, conn_id: String) -> Task<Message> {
        let mut new_state = false;
        if let Err(err) = storage::update_connections(&mut self.connections, |list| {
            if let Some(c) = list.iter_mut().find(|c| c.id == conn_id) {
                c.pinned = !c.pinned;
                new_state = c.pinned;
            }
        }) {
            return self.push_toast(format!("Failed to update pin: {:#}", err), true);
        }
        if let Some(ed) = self.editor.as_mut() {
            if ed.connection.id == conn_id {
                ed.connection.pinned = new_state;
            }
        }
        tray::update_launch_menu(&self.config, &self.connections);
        self.push_toast(
            if new_state {
                "Pinned connection"
            } else {
                "Unpinned connection"
            },
            false,
        )
    }

    fn begin_launch_saved(&mut self, conn: Connection) -> Task<Message> {
        if conn.protocol == Protocol::Ssh {
            return self.launch_connection(conn, String::new());
        }
        // If this connection is currently open in the editor with a loaded password, use it directly.
        if let Some(ed) = &self.editor {
            if ed.connection.id == conn.id && ed.password_loaded {
                return self.launch_connection(conn, ed.password.clone());
            }
        }
        let id = conn.id.clone();
        Task::perform(
            async move {
                let res = secrets::get_password(&id)
                    .await
                    .map_err(|e| format!("{:#}", e));
                (conn, res)
            },
            |(conn, result)| Message::LaunchPasswordLoaded { conn, result },
        )
    }

    fn record_failed_session(
        &mut self,
        conn_id: String,
        conn_name: String,
        reason: String,
        log_text: String,
    ) -> Task<Message> {
        let failed = FailedSession::new(conn_id.clone(), conn_name, reason, log_text);
        let summary = failed.summary_line();
        self.failed_sessions.insert(conn_id.clone(), failed);
        self.right_pane = RightPane::Session(conn_id);
        self.push_toast(format!("Connection failed: {}", summary), true)
    }

    fn launch_connection(&mut self, conn: Connection, pass: String) -> Task<Message> {
        if matches!(conn.protocol, Protocol::Rdp | Protocol::Xrdp) && pass.is_empty() {
            let is_saved = self.connections.iter().any(|c| c.id == conn.id);
            let prompt = CredentialsPrompt::new(conn, is_saved);
            let focus_id = prompt.initial_focus_id();
            self.modal = Some(ActiveModal::Credentials(Box::new(prompt)));
            return operation::focus(focus_id);
        }
        self.launch_connection_now(conn, pass)
    }

    fn launch_connection_now(&mut self, conn: Connection, pass: String) -> Task<Message> {
        self.failed_sessions.remove(&conn.id);
        if self.active_sessions.contains_key(&conn.id) {
            self.right_pane = RightPane::Session(conn.id.clone());
            return self.push_toast(
                format!("Session for '{}' is already active", conn.name),
                false,
            );
        }
        if self.pending_tunnels.contains_key(&conn.id) {
            self.right_pane = RightPane::Session(conn.id.clone());
            return self.push_toast(
                format!("The SSH tunnel for '{}' is still opening", conn.name),
                false,
            );
        }

        if conn.uses_ssh_tunnel() {
            let tunnel_host = conn.advanced_settings.ssh_tunnel_host.trim().to_string();
            let cancelled = Arc::new(AtomicBool::new(false));
            self.pending_tunnels.insert(
                conn.id.clone(),
                PendingTunnel {
                    conn_name: conn.name.clone(),
                    tunnel_host: tunnel_host.clone(),
                    cancelled: cancelled.clone(),
                },
            );
            self.right_pane = RightPane::Session(conn.id.clone());
            let toast = self.push_toast(
                format!("Opening SSH tunnel through {}…", tunnel_host),
                false,
            );
            let tunnel_conn = conn.clone();
            let tunnel_task = Task::perform(
                async move {
                    let res = tokio::task::spawn_blocking(move || {
                        launcher::open_ssh_tunnel_cancellable(&tunnel_conn, &cancelled)
                    })
                    .await
                    .map_err(|_| "SSH tunnel worker stopped unexpectedly".to_string())
                    .and_then(|r| r)
                    .map(|t| TunnelBox(Arc::new(Mutex::new(Some(t)))));
                    (conn, pass, res)
                },
                |(conn, pass, result)| Message::TunnelOpened { conn, pass, result },
            );
            return Task::batch([toast, tunnel_task]);
        }

        match session::launch_viewer(&conn, &pass) {
            Ok(child) => self.attach_started_session(child, None, conn),
            Err(err) => self.record_failed_session(conn.id, conn.name, err.clone(), err),
        }
    }

    fn attach_started_session(
        &mut self,
        child: std::process::Child,
        tunnel: Option<SshTunnel>,
        conn: Connection,
    ) -> Task<Message> {
        let token = self.next_session_token;
        self.next_session_token = self.next_session_token.wrapping_add(1);
        let active = session::start_tracking(child, tunnel, &conn, token, self.session_tx.clone());
        let id = conn.id.clone();
        self.active_sessions.insert(id.clone(), active);
        self.right_pane = RightPane::Session(id.clone());

        if self.connections.iter().any(|c| c.id == id) {
            if let Err(err) = storage::update_config(&mut self.config, |cfg| {
                cfg.record_recent(&id);
            }) {
                return self.push_toast(format!("Could not save recent history: {:#}", err), true);
            }
            tray::update_launch_menu(&self.config, &self.connections);
        }
        Task::none()
    }

    pub fn shutdown_all_sessions(&mut self) {
        for pending in self.pending_tunnels.values() {
            pending.cancel();
        }
        self.pending_tunnels.clear();
        for session in self.active_sessions.values() {
            session.close_tunnel();
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(id) => {
                self.window_id = Some(id);
                Task::none()
            }
            Message::WindowClosed(id) => {
                if self.window_id == Some(id) {
                    self.window_id = None;
                }
                if !tray::is_available() {
                    self.shutdown_all_sessions();
                    return iced::exit();
                }
                Task::none()
            }
            Message::WindowCloseRequested(id) => {
                if tray::is_available() {
                    if self.window_id == Some(id) {
                        self.window_id = None;
                    }
                    window::close(id)
                } else {
                    self.shutdown_all_sessions();
                    iced::exit()
                }
            }
            Message::DragWindow => {
                if let Some(id) = self.window_id {
                    window::drag(id)
                } else {
                    Task::none()
                }
            }
            Message::DragResizeWindow(dir) => {
                if let Some(id) = self.window_id {
                    window::drag_resize(id, dir)
                } else {
                    Task::none()
                }
            }
            Message::MinimizeWindow => {
                if let Some(id) = self.window_id {
                    window::minimize(id, true)
                } else {
                    Task::none()
                }
            }
            Message::ToggleMaximizeWindow => {
                if let Some(id) = self.window_id {
                    window::toggle_maximize(id)
                } else {
                    Task::none()
                }
            }
            Message::CloseWindowButton => {
                if let Some(id) = self.window_id {
                    self.update(Message::WindowCloseRequested(id))
                } else {
                    self.shutdown_all_sessions();
                    iced::exit()
                }
            }
            Message::SystemThemeChanged(mode) => {
                self.system_dark = matches!(mode, iced::theme::Mode::Dark);
                Task::none()
            }
            Message::DismissCorruptBanner => {
                self.corrupt_banner = None;
                Task::none()
            }
            Message::DismissToast(id) => {
                if id != 0 {
                    self.toasts.retain(|t| t.id != id);
                }
                Task::none()
            }
            Message::RefreshProbes => {
                self.trigger_probes();
                self.push_toast("Refreshing host reachability…", false)
            }
            Message::ProbeUpdate(id, status) => {
                self.host_statuses.insert(id, status);
                Task::none()
            }
            Message::WolPollFinished {
                conn_id,
                conn_name,
                status,
            } => {
                let online_msg = if let HostStatus::Online { latency_ms } = &status {
                    Some(format!("{} is now online ({} ms)", conn_name, latency_ms))
                } else {
                    None
                };
                self.host_statuses.insert(conn_id, status);
                if let Some(msg) = online_msg {
                    self.push_toast(msg, false)
                } else {
                    Task::none()
                }
            }
            Message::PasswordLoaded {
                conn_id,
                generation,
                result,
            } => {
                if generation != self.password_gen {
                    return Task::none();
                }
                if let Some(ed) = self.editor.as_mut() {
                    if ed.connection.id == conn_id {
                        match result {
                            Ok(opt) => {
                                ed.password = opt.unwrap_or_default();
                                ed.password_loaded = true;
                            }
                            Err(err) => {
                                ed.password_loaded = true;
                                return self
                                    .push_toast(format!("Keyring read failed: {}", err), true);
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::LaunchPasswordLoaded { conn, result } => {
                let pass = match result {
                    Ok(opt) => opt.unwrap_or_default(),
                    Err(err) => {
                        return self.push_toast(format!("Keyring read failed: {}", err), true);
                    }
                };
                self.launch_connection(conn, pass)
            }
            Message::TunnelOpened { conn, pass, result } => {
                let Some(pending) = self.pending_tunnels.remove(&conn.id) else {
                    return Task::none();
                };
                if pending.cancelled.load(Ordering::Acquire) {
                    return self.push_toast("SSH tunnel cancelled", false);
                }
                let tunnel_opt = match result {
                    Ok(boxed) => boxed.0.lock().unwrap().take(),
                    Err(err) => {
                        return self.record_failed_session(
                            conn.id,
                            conn.name,
                            format!("SSH tunnel failed: {}", err),
                            err,
                        );
                    }
                };
                let Some(tunnel) = tunnel_opt else {
                    return Task::none();
                };
                match session::launch_viewer_via_tunnel(&conn, &pass, &tunnel) {
                    Ok(child) => self.attach_started_session(child, Some(tunnel), conn),
                    Err(err) => {
                        drop(tunnel);
                        self.record_failed_session(conn.id, conn.name, err.clone(), err)
                    }
                }
            }
            Message::SessionEvent(bus) => match bus.event {
                ExternalSessionEvent::Log(line) => {
                    if let Some(sess) = self.active_sessions.get_mut(&bus.conn_id) {
                        if sess.token == bus.token {
                            sess.append_log(&line);
                        }
                    } else if let Some(failed) = self.failed_sessions.get_mut(&bus.conn_id) {
                        failed.log_text.push_str(&line);
                    }
                    Task::none()
                }
                ExternalSessionEvent::Exit {
                    success,
                    exit_code,
                    handed_off,
                } => {
                    let is_current = self
                        .active_sessions
                        .get(&bus.conn_id)
                        .is_some_and(|s| s.token == bus.token);
                    if !is_current {
                        return Task::none();
                    }
                    let Some(finished) = self.active_sessions.remove(&bus.conn_id) else {
                        return Task::none();
                    };
                    if !success {
                        let reason = match exit_code {
                            Some(code) => format!("Remote client exited with status code {}", code),
                            None => "Remote client terminated unexpectedly".to_string(),
                        };
                        return self.record_failed_session(
                            finished.conn_id,
                            finished.conn_name,
                            reason,
                            finished.log_text,
                        );
                    }
                    if self.right_pane == RightPane::Session(bus.conn_id.clone()) {
                        self.right_pane = if self.editor.is_some() {
                            RightPane::Editor
                        } else {
                            RightPane::Welcome
                        };
                    }
                    if handed_off {
                        self.push_toast(
                            "SSH opened in an existing terminal window; VER cannot track or disconnect it",
                            false,
                        )
                    } else {
                        Task::none()
                    }
                }
            },
            Message::Sidebar(msg) => match msg {
                SidebarMessage::SearchChanged(q) => {
                    self.search_query = q;
                    Task::none()
                }
                SidebarMessage::ClearSearch => {
                    self.search_query.clear();
                    Task::none()
                }
                SidebarMessage::Select(id) => self.select_connection(id),
                SidebarMessage::Connect(id) => {
                    if let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned() {
                        self.begin_launch_saved(conn)
                    } else {
                        Task::none()
                    }
                }
                SidebarMessage::TogglePin(id) => self.toggle_pin(id),
                SidebarMessage::NewConnection => self.create_new_connection(),
            },
            Message::Editor(msg) => match msg {
                EditorMessage::Save => self.save_current_editor(),
                EditorMessage::Connect => {
                    let Some(ed) = self.editor.as_mut() else {
                        return Task::none();
                    };
                    if let Err(err) = ed.validate() {
                        ed.validation_error = Some(err.clone());
                        return self.push_toast(err, true);
                    }
                    let conn = ed.connection.clone();
                    let pass = ed.password.clone();
                    self.launch_connection(conn, pass)
                }
                EditorMessage::ViewSession => {
                    if let Some(id) = self.selected_id.clone() {
                        self.right_pane = RightPane::Session(id);
                    }
                    Task::none()
                }
                EditorMessage::Duplicate => self.duplicate_selected(),
                EditorMessage::DeleteRequested => {
                    if let Some(ed) = &self.editor {
                        self.modal = Some(ActiveModal::ConfirmDelete {
                            conn_id: ed.connection.id.clone(),
                            conn_name: ed.connection.name.clone(),
                        });
                    }
                    Task::none()
                }
                EditorMessage::WakeOnLan => {
                    let Some(conn) = self.editor.as_ref().map(|e| e.connection.clone()) else {
                        return Task::none();
                    };
                    let mac = conn.mac_address.trim().to_string();
                    match network::send_wol(&mac) {
                        Ok(()) => {
                            let conn_id = conn.id.clone();
                            let conn_name = conn.name.clone();
                            let (probe_host, probe_port) = conn.probe_target();
                            self.host_statuses
                                .insert(conn_id.clone(), HostStatus::Probing);
                            let toast = self.push_toast(
                                format!(
                                    "Sent Wake-on-LAN to {} — polling {} for 30s…",
                                    mac, conn_name
                                ),
                                false,
                            );
                            let poll_task = Task::perform(
                                async move {
                                    let deadline =
                                        tokio::time::Instant::now() + Duration::from_secs(30);
                                    let mut last = HostStatus::Offline {
                                        reason: "Did not respond within 30s".to_string(),
                                    };
                                    while tokio::time::Instant::now() < deadline {
                                        tokio::time::sleep(Duration::from_secs(2)).await;
                                        let status = probe_host_async(
                                            probe_host.clone(),
                                            probe_port,
                                            Duration::from_millis(1200),
                                        )
                                        .await;
                                        if status.is_online() {
                                            last = status;
                                            break;
                                        }
                                        last = status;
                                    }
                                    (conn_id, conn_name, last)
                                },
                                |(conn_id, conn_name, status)| Message::WolPollFinished {
                                    conn_id,
                                    conn_name,
                                    status,
                                },
                            );
                            Task::batch([toast, poll_task])
                        }
                        Err(err) => self.push_toast(format!("Wake-on-LAN failed: {}", err), true),
                    }
                }
                EditorMessage::BrowseRdpSharedFolder => Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Select Shared Folder")
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::BrowseResult {
                        target: BrowseTarget::RdpSharedFolder,
                        path,
                    },
                ),
                EditorMessage::BrowseSshIdentityFile => Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Select SSH Identity Key")
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::BrowseResult {
                        target: BrowseTarget::SshIdentityFile,
                        path,
                    },
                ),
                EditorMessage::BrowseSshTunnelIdentityFile => Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Select SSH Tunnel Identity Key")
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::BrowseResult {
                        target: BrowseTarget::SshTunnelIdentityFile,
                        path,
                    },
                ),
                other => {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.apply(other);
                    }
                    Task::none()
                }
            },
            Message::BrowseResult { target, path } => {
                if let (Some(ed), Some(p)) = (self.editor.as_mut(), path) {
                    let s = p.to_string_lossy().to_string();
                    match target {
                        BrowseTarget::RdpSharedFolder => {
                            ed.apply(EditorMessage::RdpSharedFolderChanged(s));
                        }
                        BrowseTarget::SshIdentityFile => {
                            ed.apply(EditorMessage::SshIdentityFileChanged(s));
                        }
                        BrowseTarget::SshTunnelIdentityFile => {
                            ed.apply(EditorMessage::SshTunnelIdentityFileChanged(s));
                        }
                    }
                }
                Task::none()
            }
            Message::SessionView(msg) => match msg {
                SessionViewMessage::BackToEditor => {
                    if let RightPane::Session(ref id) = self.right_pane {
                        self.failed_sessions.remove(id);
                    }
                    self.right_pane = if self.editor.is_some() {
                        RightPane::Editor
                    } else {
                        RightPane::Welcome
                    };
                    Task::none()
                }
                SessionViewMessage::Disconnect(id) => {
                    if let Some(sess) = self.active_sessions.remove(&id) {
                        sess.disconnect();
                    }
                    self.right_pane = if self.editor.is_some() {
                        RightPane::Editor
                    } else {
                        RightPane::Welcome
                    };
                    self.push_toast("Session disconnected", false)
                }
                SessionViewMessage::CancelTunnel(id) => {
                    if let Some(pending) = self.pending_tunnels.remove(&id) {
                        pending.cancel();
                    }
                    self.right_pane = if self.editor.is_some() {
                        RightPane::Editor
                    } else {
                        RightPane::Welcome
                    };
                    self.push_toast("Cancelled SSH tunnel", false)
                }
                SessionViewMessage::Retry(id) => {
                    self.failed_sessions.remove(&id);
                    if let Some(ed) = &self.editor {
                        if ed.connection.id == id {
                            let conn = ed.connection.clone();
                            let pass = ed.password.clone();
                            return self.launch_connection(conn, pass);
                        }
                    }
                    if let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned() {
                        self.begin_launch_saved(conn)
                    } else {
                        Task::none()
                    }
                }
                SessionViewMessage::TrustNewCertAndRetry(id) => {
                    let cert = self
                        .failed_sessions
                        .get(&id)
                        .and_then(|f| f.changed_cert.clone());
                    let Some(cert) = cert else {
                        return self
                            .push_toast("No changed certificate information available", true);
                    };
                    if let Err(err) = cert.remove_cached_cert() {
                        return self.push_toast(err, true);
                    }
                    self.failed_sessions.remove(&id);
                    let toast = self.push_toast(
                        format!(
                            "Cleared old certificate for {}; reconnecting…",
                            cert.host_label
                        ),
                        false,
                    );
                    let launch = if let Some(ed) = &self.editor {
                        if ed.connection.id == id {
                            let conn = ed.connection.clone();
                            let pass = ed.password.clone();
                            self.launch_connection(conn, pass)
                        } else if let Some(conn) =
                            self.connections.iter().find(|c| c.id == id).cloned()
                        {
                            self.begin_launch_saved(conn)
                        } else {
                            Task::none()
                        }
                    } else if let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned()
                    {
                        self.begin_launch_saved(conn)
                    } else {
                        Task::none()
                    };
                    Task::batch([toast, launch])
                }
                SessionViewMessage::CopyLog(log) => {
                    let copy_task = clipboard::write(log);
                    let toast_task = self.push_toast("Copied session log to clipboard", false);
                    Task::batch([copy_task, toast_task])
                }
            },
            Message::OpenModal(kind) => {
                match kind {
                    ModalKind::QuickConnect => {
                        self.modal = Some(ActiveModal::QuickConnect(QuickConnectDialog::new(
                            self.config.default_protocol,
                        )));
                        return operation::focus(quick_connect::target_input_id());
                    }
                    ModalKind::Discovery => {
                        let mut state = DiscoveryModalState::open();
                        let _ = state.begin_scan(self.discovery_tx.clone());
                        self.modal = Some(ActiveModal::Discovery(state));
                    }
                    ModalKind::Import => {
                        self.modal = Some(ActiveModal::Import(ImportDialog::new()));
                    }
                    ModalKind::Export => {
                        self.modal = Some(ActiveModal::Export(ExportDialog::open(
                            &self.connections,
                            self.selected_id.as_deref(),
                        )));
                    }
                    ModalKind::Preferences => {
                        self.modal = Some(ActiveModal::Preferences);
                    }
                    ModalKind::Shortcuts => {
                        self.modal = Some(ActiveModal::Shortcuts);
                    }
                    ModalKind::About => {
                        self.modal = Some(ActiveModal::About);
                    }
                }
                Task::none()
            }
            Message::CloseModal => {
                if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                    d.cancel();
                }
                self.modal = None;
                Task::none()
            }
            Message::ConfirmDelete => {
                let id = match self.modal.take() {
                    Some(ActiveModal::ConfirmDelete { conn_id, .. }) => conn_id,
                    other => {
                        self.modal = other;
                        return Task::none();
                    }
                };
                self.delete_connection(id)
            }
            Message::QuickConnect(msg) => match msg {
                QuickConnectMessage::Close => {
                    self.modal = None;
                    Task::none()
                }
                QuickConnectMessage::ConnectRecent(id) => {
                    self.modal = None;
                    if let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned() {
                        self.begin_launch_saved(conn)
                    } else {
                        Task::none()
                    }
                }
                QuickConnectMessage::Connect | QuickConnectMessage::SaveAndConnect => {
                    let save_it = matches!(msg, QuickConnectMessage::SaveAndConnect);
                    let built = match &self.modal {
                        Some(ActiveModal::QuickConnect(qc)) => qc.build_connection(),
                        _ => return Task::none(),
                    };
                    match built {
                        Ok((conn, pass)) => {
                            self.modal = None;
                            let mut tasks = Vec::new();
                            if save_it {
                                if let Err(err) =
                                    storage::update_connections(&mut self.connections, |list| {
                                        list.push(conn.clone());
                                    })
                                {
                                    return self.push_toast(
                                        format!("Failed to save connection: {:#}", err),
                                        true,
                                    );
                                }
                                tray::update_launch_menu(&self.config, &self.connections);
                                if let Some(ref pw) = pass {
                                    let id = conn.id.clone();
                                    let pw = pw.clone();
                                    tasks.push(Task::perform(
                                        async move {
                                            let _ = secrets::set_password(&id, &pw).await;
                                        },
                                        |_| Message::DismissToast(0),
                                    ));
                                }
                                tasks.push(self.select_connection(conn.id.clone()));
                            }
                            tasks.push(self.launch_connection(conn, pass.unwrap_or_default()));
                            Task::batch(tasks)
                        }
                        Err(err) => {
                            if let Some(ActiveModal::QuickConnect(qc)) = &mut self.modal {
                                qc.error = Some(err);
                            }
                            Task::none()
                        }
                    }
                }
                other => {
                    if let Some(ActiveModal::QuickConnect(qc)) = &mut self.modal {
                        qc.apply(other);
                    }
                    Task::none()
                }
            },
            Message::Credentials(msg) => match msg {
                CredentialsMessage::Cancel => {
                    self.modal = None;
                    Task::none()
                }
                CredentialsMessage::Submit => {
                    let Some(ActiveModal::Credentials(prompt)) = self.modal.take() else {
                        return Task::none();
                    };
                    let mut conn = prompt.connection;
                    conn.username = prompt.username.trim().to_string();
                    conn.advanced_settings.rdp_domain = prompt.domain.trim().to_string();
                    let pass = prompt.password;

                    let mut tasks = Vec::new();
                    if prompt.remember && prompt.is_saved_connection {
                        let updated = conn.clone();
                        if let Err(err) =
                            storage::update_connections(&mut self.connections, |list| {
                                if let Some(existing) = list.iter_mut().find(|c| c.id == updated.id)
                                {
                                    existing.username = updated.username.clone();
                                    existing.advanced_settings.rdp_domain =
                                        updated.advanced_settings.rdp_domain.clone();
                                }
                            })
                        {
                            tasks.push(self.push_toast(
                                format!("Could not save credentials: {:#}", err),
                                true,
                            ));
                        }
                        if let Some(ed) = self.editor.as_mut() {
                            if ed.connection.id == conn.id {
                                ed.connection.username = conn.username.clone();
                                ed.connection.advanced_settings.rdp_domain =
                                    conn.advanced_settings.rdp_domain.clone();
                                ed.password = pass.clone();
                                ed.password_loaded = true;
                            }
                        }
                        if !pass.is_empty() {
                            let id = conn.id.clone();
                            let pw = pass.clone();
                            tasks.push(Task::perform(
                                async move {
                                    let _ = secrets::set_password(&id, &pw).await;
                                },
                                |_| Message::DismissToast(0),
                            ));
                        }
                    }

                    tasks.push(self.launch_connection_now(conn, pass));
                    Task::batch(tasks)
                }
                other => {
                    if let Some(ActiveModal::Credentials(prompt)) = &mut self.modal {
                        prompt.apply(other);
                    }
                    Task::none()
                }
            },
            Message::Discovery(msg) => match msg {
                DiscoveryMessage::Close => {
                    if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                        d.cancel();
                    }
                    self.modal = None;
                    Task::none()
                }
                DiscoveryMessage::InterfaceSelected(label) => {
                    if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                        d.selected_interface = Some(label.clone());
                        if let Some((_, subnet)) = d.interfaces.iter().find(|(l, _)| l == &label) {
                            d.subnet_input = subnet.clone();
                        }
                    }
                    Task::none()
                }
                DiscoveryMessage::SubnetChanged(val) => {
                    if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                        d.subnet_input = val;
                    }
                    Task::none()
                }
                DiscoveryMessage::StartScan => {
                    if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                        if let Err(err) = d.begin_scan(self.discovery_tx.clone()) {
                            d.status_text = format!("Invalid subnet: {}", err);
                        }
                    }
                    Task::none()
                }
                DiscoveryMessage::CancelScan => {
                    if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                        d.cancel();
                    }
                    Task::none()
                }
                DiscoveryMessage::ScanUpdate(scan_id, evt) => {
                    if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                        d.handle_scan_event(scan_id, evt, &self.connections);
                    }
                    Task::none()
                }
                DiscoveryMessage::AddService(idx) => {
                    let svc = match &mut self.modal {
                        Some(ActiveModal::Discovery(d))
                            if idx < d.dialog.discovered_services.len() =>
                        {
                            d.dialog.discovered_services.remove(idx)
                        }
                        _ => return Task::none(),
                    };
                    let proto = match svc.protocol.to_lowercase().as_str() {
                        "vnc" => Protocol::Vnc,
                        "ssh" => Protocol::Ssh,
                        "spice" => Protocol::Spice,
                        _ => Protocol::Rdp,
                    };
                    let mut conn = Connection::new_with_protocol(proto);
                    conn.name = svc.name.clone();
                    conn.host = svc.host.clone();
                    conn.port = svc.port;
                    conn.group = "Discovered".to_string();

                    if let Err(err) = storage::update_connections(&mut self.connections, |list| {
                        list.push(conn);
                    }) {
                        return self.push_toast(format!("Failed to add device: {:#}", err), true);
                    }
                    tray::update_launch_menu(&self.config, &self.connections);
                    self.push_toast(format!("Added '{}'", svc.name), false)
                }
            },
            Message::Import(msg) => match msg {
                ImportMessage::Close => {
                    self.modal = None;
                    Task::none()
                }
                ImportMessage::ScanRemmina => {
                    if let Some(ActiveModal::Import(ref mut dlg)) = self.modal {
                        dlg.scan_remmina();
                    }
                    Task::none()
                }
                ImportMessage::ScanSshConfig => {
                    if let Some(ActiveModal::Import(ref mut dlg)) = self.modal {
                        dlg.scan_ssh_config();
                    }
                    Task::none()
                }
                ImportMessage::BrowseFile => Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Import Connections")
                            .add_filter("Connection Files", &["json", "rdp", "remmina", "config"])
                            .pick_files()
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|h| h.path().to_path_buf())
                            .collect()
                    },
                    |paths| Message::Import(ImportMessage::FilesPicked(paths)),
                ),
                ImportMessage::FilesPicked(paths) => {
                    if let Some(ActiveModal::Import(ref mut dlg)) = self.modal {
                        if !paths.is_empty() {
                            dlg.load_files(paths);
                        }
                    }
                    Task::none()
                }
                ImportMessage::ConflictChanged(choice) => {
                    if let Some(ActiveModal::Import(ref mut dlg)) = self.modal {
                        dlg.conflict = choice;
                    }
                    Task::none()
                }
                ImportMessage::ClearStaged => {
                    if let Some(ActiveModal::Import(ref mut dlg)) = self.modal {
                        dlg.staged.clear();
                        dlg.status = None;
                        dlg.error = None;
                    }
                    Task::none()
                }
                ImportMessage::CommitImport => {
                    let (staged, strategy) = match self.modal.take() {
                        Some(ActiveModal::Import(dlg)) => (dlg.staged, dlg.conflict.to_strategy()),
                        other => {
                            self.modal = other;
                            return Task::none();
                        }
                    };
                    let mut summary = (0usize, 0usize, 0usize);
                    if let Err(err) = storage::update_connections(&mut self.connections, |list| {
                        summary = merge_imported_connections(list, staged, strategy);
                    }) {
                        return self.push_toast(format!("Import save failed: {:#}", err), true);
                    }
                    tray::update_launch_menu(&self.config, &self.connections);
                    self.trigger_probes();
                    self.push_toast(
                        format!(
                            "Imported {} added, {} updated, {} skipped",
                            summary.0, summary.1, summary.2
                        ),
                        false,
                    )
                }
            },
            Message::Export(msg) => match msg {
                ExportMessage::Close => {
                    self.modal = None;
                    Task::none()
                }
                ExportMessage::ToggleItem(id, checked) => {
                    if let Some(ActiveModal::Export(ref mut dlg)) = self.modal {
                        if checked {
                            dlg.selected_ids.insert(id);
                        } else {
                            dlg.selected_ids.remove(&id);
                        }
                    }
                    Task::none()
                }
                ExportMessage::SelectAll => {
                    if let Some(ActiveModal::Export(ref mut dlg)) = self.modal {
                        dlg.selected_ids = self.connections.iter().map(|c| c.id.clone()).collect();
                    }
                    Task::none()
                }
                ExportMessage::DeselectAll => {
                    if let Some(ActiveModal::Export(ref mut dlg)) = self.modal {
                        dlg.selected_ids.clear();
                    }
                    Task::none()
                }
                ExportMessage::ExportJsonSelected => Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Export VER Backup (JSON)")
                            .set_file_name("ver_connections_backup.json")
                            .add_filter("JSON Backup", &["json"])
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |p| Message::Export(ExportMessage::JsonPathChosen(p)),
                ),
                ExportMessage::ExportRdpSelected => {
                    let default_name = self
                        .selected_connection()
                        .map(|c| format!("{}.rdp", c.name.replace(' ', "_")))
                        .unwrap_or_else(|| "connection.rdp".to_string());
                    Task::perform(
                        async move {
                            rfd::AsyncFileDialog::new()
                                .set_title("Export RDP File")
                                .set_file_name(default_name)
                                .add_filter("RDP File", &["rdp"])
                                .save_file()
                                .await
                                .map(|h| h.path().to_path_buf())
                        },
                        |p| Message::Export(ExportMessage::RdpPathChosen(p)),
                    )
                }
                ExportMessage::JsonPathChosen(Some(path)) => {
                    let selected: Vec<Connection> = match self.modal.take() {
                        Some(ActiveModal::Export(dlg)) => self
                            .connections
                            .iter()
                            .filter(|c| dlg.selected_ids.contains(&c.id))
                            .cloned()
                            .collect(),
                        other => {
                            self.modal = other;
                            self.connections.clone()
                        }
                    };
                    if selected.is_empty() {
                        return self.push_toast("No connections selected for export", true);
                    }
                    let count = selected.len();
                    match export_connections_json(&selected)
                        .map_err(|e| e.to_string())
                        .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()))
                    {
                        Ok(()) => self.push_toast(
                            format!("Exported {} connection(s) to {}", count, path.display()),
                            false,
                        ),
                        Err(err) => self.push_toast(format!("Export failed: {}", err), true),
                    }
                }
                ExportMessage::RdpPathChosen(Some(path)) => {
                    self.modal = None;
                    let Some(conn) = self.selected_connection().cloned() else {
                        return self.push_toast("No connection selected", true);
                    };
                    let rdp_content = export_rdp_file(&conn);
                    match std::fs::write(&path, rdp_content) {
                        Ok(()) => {
                            self.push_toast(format!("Exported RDP to {}", path.display()), false)
                        }
                        Err(err) => self.push_toast(format!("RDP export failed: {}", err), true),
                    }
                }
                ExportMessage::JsonPathChosen(None) | ExportMessage::RdpPathChosen(None) => {
                    Task::none()
                }
            },
            Message::Preferences(msg) => match msg {
                PreferencesMessage::Close => {
                    self.modal = None;
                    Task::none()
                }
                PreferencesMessage::ThemeChanged(choice) => {
                    let val = choice.as_config_str().to_string();
                    let _ = storage::update_config(&mut self.config, |c| c.theme = val);
                    Task::none()
                }
                PreferencesMessage::DefaultProtocolChanged(proto) => {
                    let _ =
                        storage::update_config(&mut self.config, |c| c.default_protocol = proto);
                    Task::none()
                }
                PreferencesMessage::AutoConnectLastToggled(val) => {
                    let _ = storage::update_config(&mut self.config, |c| c.auto_connect_last = val);
                    Task::none()
                }
                PreferencesMessage::DefaultVncColorChanged(level) => {
                    let _ = storage::update_config(&mut self.config, |c| {
                        c.default_vnc_color_level = level
                    });
                    Task::none()
                }
            },
            Message::Tray(msg) => match msg {
                TrayMessage::Show => self.open_or_focus_window(),
                TrayMessage::Connect(id) => {
                    if let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned() {
                        let win_task = self.open_or_focus_window();
                        let launch = self.begin_launch_saved(conn);
                        Task::batch([win_task, launch])
                    } else {
                        Task::none()
                    }
                }
                TrayMessage::Unavailable => self.open_or_focus_window(),
                TrayMessage::Quit => {
                    self.shutdown_all_sessions();
                    iced::exit()
                }
            },
            Message::Shortcut(action) => match action {
                ShortcutAction::Escape => {
                    if self.modal.is_some() {
                        self.update(Message::CloseModal)
                    } else {
                        Task::none()
                    }
                }
                ShortcutAction::QuickConnect => {
                    self.update(Message::OpenModal(ModalKind::QuickConnect))
                }
                ShortcutAction::NewConnection => self.create_new_connection(),
                ShortcutAction::SaveEditor => {
                    if self.modal.is_none() && self.editor.is_some() {
                        self.save_current_editor()
                    } else {
                        Task::none()
                    }
                }
                ShortcutAction::FocusSearch => operation::focus(sidebar::search_input_id()),
                ShortcutAction::SelectPrev | ShortcutAction::SelectNext => {
                    if self.modal.is_some() {
                        return Task::none();
                    }
                    let mut visible: Vec<&Connection> = self.filtered_connections();
                    visible.sort_by(|a, b| sidebar::compare_connections(a, b));
                    if visible.is_empty() {
                        return Task::none();
                    }
                    let current_idx = self
                        .selected_id
                        .as_deref()
                        .and_then(|id| visible.iter().position(|c| c.id == id));
                    let next_idx = match (current_idx, action) {
                        (Some(i), ShortcutAction::SelectNext) => (i + 1).min(visible.len() - 1),
                        (Some(i), ShortcutAction::SelectPrev) => i.saturating_sub(1),
                        (None, _) => 0,
                        _ => 0,
                    };
                    let target_id = visible[next_idx].id.clone();
                    self.select_connection(target_id)
                }
                ShortcutAction::Preferences => {
                    self.update(Message::OpenModal(ModalKind::Preferences))
                }
                ShortcutAction::Discovery => self.update(Message::OpenModal(ModalKind::Discovery)),
                ShortcutAction::Import => self.update(Message::OpenModal(ModalKind::Import)),
                ShortcutAction::Export => self.update(Message::OpenModal(ModalKind::Export)),
                ShortcutAction::Refresh => self.update(Message::RefreshProbes),
                ShortcutAction::Shortcuts => self.update(Message::OpenModal(ModalKind::Shortcuts)),
                ShortcutAction::Quit => {
                    self.shutdown_all_sessions();
                    iced::exit()
                }
                ShortcutAction::ConnectSelected => {
                    if self.modal.is_some() {
                        return Task::none();
                    }
                    if let Some(conn) = self.selected_connection().cloned() {
                        self.begin_launch_saved(conn)
                    } else {
                        Task::none()
                    }
                }
                ShortcutAction::DeleteSelected => {
                    if self.modal.is_some() {
                        return Task::none();
                    }
                    self.update(Message::Editor(EditorMessage::DeleteRequested))
                }
                ShortcutAction::TogglePinSelected => {
                    if self.modal.is_some() {
                        return Task::none();
                    }
                    if let Some(id) = self.selected_id.clone() {
                        self.toggle_pin(id)
                    } else {
                        Task::none()
                    }
                }
            },
            Message::Quit => {
                self.shutdown_all_sessions();
                iced::exit()
            }
        }
    }

    fn selected_connection(&self) -> Option<&Connection> {
        let id = self.selected_id.as_deref()?;
        self.connections.iter().find(|c| c.id == id)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            window::close_requests().map(Message::WindowCloseRequested),
            window::close_events().map(Message::WindowClosed),
            system::theme_changes().map(Message::SystemThemeChanged),
            event::listen_with(|evt, status, _win| {
                let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = evt
                else {
                    return None;
                };
                map_shortcut(&key, modifiers, status == event::Status::Captured)
                    .map(Message::Shortcut)
            }),
            channel_subscription("ver_session_bus", self.session_rx.clone())
                .map(Message::SessionEvent),
            channel_subscription("ver_discovery_bus", self.discovery_rx.clone())
                .map(|(id, ev)| Message::Discovery(DiscoveryMessage::ScanUpdate(id, ev))),
            channel_subscription("ver_probe_bus", self.probe_rx.clone())
                .map(|(id, status)| Message::ProbeUpdate(id, status)),
        ];

        if let Some(tray_rx) = &self.tray_rx {
            subs.push(channel_subscription("ver_tray_bus", tray_rx.clone()).map(Message::Tray));
        }

        Subscription::batch(subs)
    }

    pub fn view(&self) -> Element<'_, Message> {
        let drag_title = mouse_area(
            container(
                row![
                    icon(IconKind::Rdp, 18.0),
                    text("VER").size(15),
                    text("Remote Connection Manager")
                        .size(12)
                        .style(|t: &Theme| text::Style {
                            color: Some(VerColors::from_theme(t).text_muted),
                        }),
                    space::horizontal(),
                ]
                .spacing(8)
                .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .padding([6, 4]),
        )
        .on_press(Message::DragWindow)
        .on_double_click(Message::ToggleMaximizeWindow);

        let close_tip = if tray::is_available() {
            "Hide to Tray"
        } else {
            "Close"
        };
        let window_controls = row![
            tooltip(
                button(icon(IconKind::Minimize, 14.0))
                    .on_press(Message::MinimizeWindow)
                    .padding([7, 9])
                    .style(theme::ghost_button),
                text("Minimize").size(12),
                tooltip::Position::Bottom,
            )
            .gap(4)
            .padding(6)
            .style(theme::surface_card_container),
            tooltip(
                button(icon(IconKind::Maximize, 13.0))
                    .on_press(Message::ToggleMaximizeWindow)
                    .padding([7, 9])
                    .style(theme::ghost_button),
                text("Maximize / Restore").size(12),
                tooltip::Position::Bottom,
            )
            .gap(4)
            .padding(6)
            .style(theme::surface_card_container),
            tooltip(
                button(icon(IconKind::Close, 14.0))
                    .on_press(Message::CloseWindowButton)
                    .padding([7, 9])
                    .style(theme::window_close_button),
                text(close_tip).size(12),
                tooltip::Position::Bottom,
            )
            .gap(4)
            .padding(6)
            .style(theme::surface_card_container),
        ]
        .spacing(2)
        .align_y(Vertical::Center);

        let toolbar = container(
            row![
                drag_title,
                toolbar_icon_button(
                    IconKind::Bolt,
                    "Quick Connect (Ctrl+K)",
                    Message::OpenModal(ModalKind::QuickConnect),
                ),
                toolbar_icon_button(
                    IconKind::Radar,
                    "Network Discovery (Ctrl+D)",
                    Message::OpenModal(ModalKind::Discovery),
                ),
                toolbar_icon_button(
                    IconKind::Import,
                    "Import Connections (Ctrl+I)",
                    Message::OpenModal(ModalKind::Import),
                ),
                toolbar_icon_button(
                    IconKind::Export,
                    "Export Connections (Ctrl+E)",
                    Message::OpenModal(ModalKind::Export),
                ),
                toolbar_icon_button(
                    IconKind::Refresh,
                    "Refresh Reachability (F5)",
                    Message::RefreshProbes,
                ),
                toolbar_icon_button(
                    IconKind::Settings,
                    "Preferences (Ctrl+,)",
                    Message::OpenModal(ModalKind::Preferences),
                ),
                toolbar_icon_button(
                    IconKind::Keyboard,
                    "Keyboard Shortcuts (F1)",
                    Message::OpenModal(ModalKind::Shortcuts),
                ),
                toolbar_icon_button(
                    IconKind::Info,
                    "About VER",
                    Message::OpenModal(ModalKind::About),
                ),
                container(rule::vertical(1)).height(Length::Fixed(20.0)),
                window_controls,
            ]
            .spacing(4)
            .align_y(Vertical::Center),
        )
        .padding([5, 10])
        .width(Length::Fill)
        .style(theme::toolbar_container);

        let sidebar_view = sidebar::view(
            &self.connections,
            self.selected_id.as_deref(),
            &self.search_query,
            &self.host_statuses,
            &self.active_sessions,
            &self.failed_sessions,
            &self.pending_tunnels,
        )
        .map(Message::Sidebar);

        let right_content: Element<'_, Message> = match &self.right_pane {
            RightPane::Session(id) => {
                if let Some(sess) = self.active_sessions.get(id) {
                    session::view_active_session(sess).map(Message::SessionView)
                } else if let Some(pending) = self.pending_tunnels.get(id) {
                    session::view_pending_tunnel(id, pending).map(Message::SessionView)
                } else if let Some(failed) = self.failed_sessions.get(id) {
                    session::view_failed_session(failed).map(Message::SessionView)
                } else if let Some(ed) = &self.editor {
                    ed.view(false, false).map(Message::Editor)
                } else {
                    self.view_welcome()
                }
            }
            RightPane::Editor => {
                if let Some(ed) = &self.editor {
                    let is_active = self.active_sessions.contains_key(&ed.connection.id);
                    let is_pending = self.pending_tunnels.contains_key(&ed.connection.id);
                    ed.view(is_active, is_pending).map(Message::Editor)
                } else {
                    self.view_welcome()
                }
            }
            RightPane::Welcome => self.view_welcome(),
        };

        let mut root_col = column![toolbar, rule::horizontal(1)];
        if let Some(banner) = &self.corrupt_banner {
            root_col = root_col.push(
                container(info_banner(
                    banner,
                    false,
                    Some(Message::DismissCorruptBanner),
                ))
                .padding([8, 12]),
            );
        }

        let workspace = row![
            sidebar_view,
            rule::vertical(1),
            container(right_content)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill),
        ]
        .height(Length::Fill);

        root_col = root_col.push(workspace);

        let framed = container(root_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window_frame_container);

        // Frameless CSD window edge resize strips (so Wayland/X11 edge dragging works smoothly).
        let resize_handle = |dir: window::Direction,
                             w: Length,
                             h: Length,
                             cursor: mouse::Interaction|
         -> Element<'_, Message> {
            mouse_area(space().width(w).height(h))
                .on_press(Message::DragResizeWindow(dir))
                .interaction(cursor)
                .into()
        };

        let resize_overlay = column![
            row![
                resize_handle(
                    window::Direction::NorthWest,
                    Length::Fixed(6.0),
                    Length::Fixed(3.0),
                    mouse::Interaction::ResizingDiagonallyDown,
                ),
                resize_handle(
                    window::Direction::North,
                    Length::Fill,
                    Length::Fixed(3.0),
                    mouse::Interaction::ResizingVertically,
                ),
                resize_handle(
                    window::Direction::NorthEast,
                    Length::Fixed(6.0),
                    Length::Fixed(3.0),
                    mouse::Interaction::ResizingDiagonallyUp,
                ),
            ],
            row![
                resize_handle(
                    window::Direction::West,
                    Length::Fixed(4.0),
                    Length::Fill,
                    mouse::Interaction::ResizingHorizontally,
                ),
                space().width(Length::Fill).height(Length::Fill),
                resize_handle(
                    window::Direction::East,
                    Length::Fixed(4.0),
                    Length::Fill,
                    mouse::Interaction::ResizingHorizontally,
                ),
            ]
            .height(Length::Fill),
            row![
                resize_handle(
                    window::Direction::SouthWest,
                    Length::Fixed(6.0),
                    Length::Fixed(5.0),
                    mouse::Interaction::ResizingDiagonallyUp,
                ),
                resize_handle(
                    window::Direction::South,
                    Length::Fill,
                    Length::Fixed(5.0),
                    mouse::Interaction::ResizingVertically,
                ),
                resize_handle(
                    window::Direction::SouthEast,
                    Length::Fixed(6.0),
                    Length::Fixed(5.0),
                    mouse::Interaction::ResizingDiagonallyDown,
                ),
            ],
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let mut layers: Vec<Element<'_, Message>> = vec![framed.into(), resize_overlay.into()];

        let recent = recent_connections(&self.config, &self.connections);
        if let Some(modal) = &self.modal {
            let modal_el: Element<'_, Message> = match modal {
                ActiveModal::QuickConnect(qc) => qc.view(recent).map(Message::QuickConnect),
                ActiveModal::Credentials(cred) => cred.view().map(Message::Credentials),
                ActiveModal::Discovery(d) => d.view().map(Message::Discovery),
                ActiveModal::Import(imp) => imp.view().map(Message::Import),
                ActiveModal::Export(exp) => exp
                    .view(&self.connections, self.selected_connection())
                    .map(Message::Export),
                ActiveModal::Preferences => {
                    PreferencesWindow::view(&self.config).map(Message::Preferences)
                }
                ActiveModal::Shortcuts => ShortcutsDialog::view(Message::CloseModal),
                ActiveModal::About => ShortcutsDialog::view_about(Message::CloseModal),
                ActiveModal::ConfirmDelete { conn_name, .. } => {
                    let body = text(format!(
                        "Are you sure you want to delete '{}' and remove any stored keyring password?",
                        conn_name
                    ))
                    .size(13);
                    let footer = row![
                        button(text("Cancel").size(13))
                            .on_press(Message::CloseModal)
                            .padding([8, 14])
                            .style(theme::secondary_button),
                        space::horizontal(),
                        button(text("Delete").size(13))
                            .on_press(Message::ConfirmDelete)
                            .padding([8, 16])
                            .style(theme::danger_button),
                    ]
                    .align_y(Vertical::Center);
                    modal_overlay(
                        "Delete Connection?",
                        body.into(),
                        Some(footer.into()),
                        420.0,
                        Message::CloseModal,
                    )
                }
            };
            layers.push(modal_el);
        }

        if !self.toasts.is_empty() {
            layers.push(toast_stack(&self.toasts, Message::DismissToast));
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_welcome(&self) -> Element<'_, Message> {
        let body = column![
            icon(IconKind::Rdp, 42.0),
            text("Welcome to VER").size(22),
            text("Select a connection from the sidebar, create a new profile, or launch Quick Connect.")
                .size(13)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
            row![
                button(
                    row![
                        colored_icon(IconKind::Plus, 14.0, iced::Color::WHITE),
                        text("New Connection").size(13)
                    ]
                    .spacing(6)
                    .align_y(Vertical::Center)
                )
                .on_press(Message::Sidebar(SidebarMessage::NewConnection))
                .padding([9, 16])
                .style(theme::primary_button),
                button(
                    row![icon(IconKind::Bolt, 14.0), text("Quick Connect (Ctrl+K)").size(13)]
                        .spacing(6)
                        .align_y(Vertical::Center)
                )
                .on_press(Message::OpenModal(ModalKind::QuickConnect))
                .padding([9, 16])
                .style(theme::secondary_button),
            ]
            .spacing(10),
        ]
        .spacing(14)
        .align_x(Alignment::Center);

        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(32)
            .into()
    }
}

fn map_shortcut(key: &Key, modifiers: Modifiers, captured: bool) -> Option<ShortcutAction> {
    if matches!(key, Key::Named(Named::Escape)) {
        return Some(ShortcutAction::Escape);
    }
    if matches!(key, Key::Named(Named::F1)) {
        return Some(ShortcutAction::Shortcuts);
    }
    if matches!(key, Key::Named(Named::F5)) {
        return Some(ShortcutAction::Refresh);
    }

    if modifiers.control() && !modifiers.alt() {
        if let Key::Character(c) = key {
            return match c.to_ascii_lowercase().as_str() {
                "k" => Some(ShortcutAction::QuickConnect),
                "n" => Some(ShortcutAction::NewConnection),
                "s" => Some(ShortcutAction::SaveEditor),
                "f" => Some(ShortcutAction::FocusSearch),
                "," => Some(ShortcutAction::Preferences),
                "d" => Some(ShortcutAction::Discovery),
                "i" => Some(ShortcutAction::Import),
                "e" => Some(ShortcutAction::Export),
                "r" => Some(ShortcutAction::Refresh),
                "q" => Some(ShortcutAction::Quit),
                "p" => Some(ShortcutAction::TogglePinSelected),
                "?" | "/" => Some(ShortcutAction::Shortcuts),
                _ => None,
            };
        }
    }

    if !captured && modifiers.is_empty() {
        match key {
            Key::Named(Named::Enter) => return Some(ShortcutAction::ConnectSelected),
            Key::Named(Named::Delete) => return Some(ShortcutAction::DeleteSelected),
            Key::Named(Named::ArrowUp) => return Some(ShortcutAction::SelectPrev),
            Key::Named(Named::ArrowDown) => return Some(ShortcutAction::SelectNext),
            _ => {}
        }
    }

    None
}

fn channel_subscription<T: Send + 'static>(
    id: &'static str,
    rx: async_channel::Receiver<T>,
) -> Subscription<T> {
    struct ChannelKey<T>(&'static str, async_channel::Receiver<T>);

    impl<T> std::hash::Hash for ChannelKey<T> {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            self.0.hash(state);
        }
    }

    Subscription::run_with(ChannelKey(id, rx), |ChannelKey(_, rx)| {
        let rx = rx.clone();
        iced::stream::channel(
            64,
            move |mut output: iced::futures::channel::mpsc::Sender<T>| async move {
                use iced::futures::SinkExt;
                while let Ok(item) = rx.recv().await {
                    if output.send(item).await.is_err() {
                        break;
                    }
                }
                iced::futures::future::pending::<()>().await;
            },
        )
    })
}
