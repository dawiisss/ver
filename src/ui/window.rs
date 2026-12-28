use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::advanced::widget::{
    operate,
    operation::{focusable, scope},
};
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
use crate::models::{
    credential_keyring_key, format_host_port, recent_connections, AppConfig, Connection,
    CredentialProfile, Protocol,
};
use crate::network;
use crate::prober::{probe_host_async, spawn_batch_probe, HostStatus};
use crate::secrets;
use crate::storage;
use crate::tray::{self, TrayMessage};
use crate::ui::components::{
    icon_button_with_tip, info_banner, modal_overlay, toast_stack, toolbar_icon_button, ToastItem,
};
use crate::ui::credential_profiles_dialog::{CredentialProfilesDialog, CredentialProfilesMessage};
use crate::ui::credentials_dialog::{CredentialsMessage, CredentialsPrompt};
use crate::ui::discovery::{DiscoveryMessage, DiscoveryModalState, ScanEvent};
use crate::ui::editor::{ConnectionEditor, EditorMessage};
use crate::ui::export_dialog::{ExportDialog, ExportMessage};
use crate::ui::icons::{accent_icon, app_logo, colored_icon, icon, IconKind};
use crate::ui::import_dialog::{ImportDialog, ImportMessage};
use crate::ui::preferences::{PreferencesMessage, PreferencesWindow};
use crate::ui::quick_connect::{self, QuickConnectDialog, QuickConnectMessage};
use crate::ui::session::{
    self, ActiveSession, ExternalSessionEvent, FailedSession, PendingTunnel, SessionBusEvent,
    SessionViewMessage,
};
use crate::ui::shortcuts::ShortcutsDialog;
use crate::ui::sidebar::{self, SidebarFilter, SidebarMessage};
use crate::ui::theme;
use crate::ui::updates::{Action as UpdateAction, State as UpdateState};

#[derive(Debug, Clone)]
pub enum ActiveModal {
    QuickConnect(QuickConnectDialog),
    Credentials(Box<CredentialsPrompt>),
    CredentialProfiles(CredentialProfilesDialog),
    Discovery(DiscoveryModalState),
    Import(ImportDialog),
    Export(ExportDialog),
    Preferences,
    Shortcuts,
    About,
    ConfirmDelete { conn_id: String, conn_name: String },
    Unsaved(Departure),
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub conn_id: String,
    pub position: iced::Point,
}

#[derive(Debug, Clone)]
pub enum ContextMenuAction {
    Connect(String),
    TogglePin(String),
    WakeOnLan(String),
    CopyHost(String),
    Duplicate(String),
    Delete(String),
    Close,
}

#[derive(Debug, Clone)]
pub enum Departure {
    Select(String),
    New,
    CancelDraft,
    Duplicate,
    Quit,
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
    pub credential_profiles: Vec<CredentialProfile>,
    pub tray_rx: Option<async_channel::Receiver<TrayMessage>>,
    pub system_dark: bool,
}

/// Carry the checked endpoint with the result, since a profile can change during a probe.
#[derive(Debug, Clone)]
pub struct ProbeTarget {
    pub id: String,
    pub endpoint: (String, u16),
}

impl ProbeTarget {
    fn new(conn: &Connection) -> Self {
        Self {
            id: conn.id.clone(),
            endpoint: conn.probe_target(),
        }
    }

    fn matches(&self, conn: &Connection) -> bool {
        self.id == conn.id && self.endpoint == conn.probe_target()
    }
}

pub struct VerApp {
    pub connections: Vec<Connection>,
    pub config: AppConfig,
    pub credential_profiles: Vec<CredentialProfile>,
    pub selected_id: Option<String>,
    pub search_query: String,
    pub sidebar_filter: SidebarFilter,
    pub context_menu: Option<ContextMenuState>,
    pub editor: Option<ConnectionEditor>,
    pub right_pane: RightPane,
    pub modal: Option<ActiveModal>,
    pub updates: UpdateState,
    pub host_statuses: HashMap<String, HostStatus>,
    pub active_sessions: HashMap<String, ActiveSession>,
    pub failed_sessions: HashMap<String, FailedSession>,
    pub pending_tunnels: HashMap<String, PendingTunnel>,
    pub toasts: Vec<ToastItem>,
    pub corrupt_banner: Option<String>,
    pub system_dark: bool,
    pub window_id: Option<window::Id>,
    window_size: iced::Size,
    window_position: Option<iced::Point>,
    cursor_position: iced::Point,
    before_draft: Option<String>,
    password_gen: u64,
    credential_password_gen: u64,
    next_toast_id: u64,
    next_session_token: u64,
    tray_rx: Option<async_channel::Receiver<TrayMessage>>,
    session_tx: async_channel::Sender<SessionBusEvent>,
    session_rx: async_channel::Receiver<SessionBusEvent>,
    discovery_tx: async_channel::Sender<(u64, ScanEvent)>,
    discovery_rx: async_channel::Receiver<(u64, ScanEvent)>,
    probe_tx: async_channel::Sender<(ProbeTarget, HostStatus)>,
    probe_rx: async_channel::Receiver<(ProbeTarget, HostStatus)>,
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
    WindowResized(window::Id, iced::Size),
    WindowMoved(iced::Point),
    CursorMoved(iced::Point),
    DragWindow,
    DragResizeWindow(window::Direction),
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindowButton,
    SystemThemeChanged(iced::theme::Mode),
    Sidebar(SidebarMessage),
    ContextMenu(ContextMenuAction),
    Editor(EditorMessage),
    SessionView(SessionViewMessage),
    QuickConnect(QuickConnectMessage),
    Credentials(CredentialsMessage),
    CredentialProfiles(CredentialProfilesMessage),
    Discovery(DiscoveryMessage),
    Import(ImportMessage),
    Export(ExportMessage),
    Preferences(PreferencesMessage),
    Updates(UpdateAction),
    OpenModal(ModalKind),
    CloseModal,
    ConfirmDelete,
    DiscardChanges,
    DismissCorruptBanner,
    DismissToast(u64),
    RefreshProbes,
    ScheduledProbe,
    ProbeUpdate(ProbeTarget, HostStatus),
    WolPollFinished {
        target: ProbeTarget,
        conn_name: String,
        status: HostStatus,
    },
    PasswordSaved(Result<(), String>),
    PasswordLoaded {
        conn_id: String,
        generation: u64,
        result: Result<Option<String>, String>,
    },
    CredentialPasswordLoaded {
        profile_id: String,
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
    CredentialProfiles,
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
    CredentialSshIdentityFile,
}

impl BrowseTarget {
    fn pick(self) -> Task<Message> {
        Task::perform(
            async move {
                let dialog = rfd::AsyncFileDialog::new();
                let file = match self {
                    Self::RdpSharedFolder => {
                        dialog.set_title("Select Shared Folder").pick_folder().await
                    }
                    Self::SshIdentityFile | Self::CredentialSshIdentityFile => {
                        dialog
                            .set_title("Select SSH Identity Key")
                            .pick_file()
                            .await
                    }
                    Self::SshTunnelIdentityFile => {
                        dialog
                            .set_title("Select SSH Tunnel Identity Key")
                            .pick_file()
                            .await
                    }
                };
                file.map(|h| h.path().to_path_buf())
            },
            move |path| Message::BrowseResult { target: self, path },
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    QuickConnect,
    NewConnection,
    SaveEditor,
    FocusSearch,
    FocusNext,
    FocusPrevious,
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

        let (win_w, win_h) = config.sanitized_window_size();
        let window_position = config
            .sanitized_window_position()
            .map(|(x, y)| iced::Point::new(x, y));

        Self {
            connections,
            config,
            credential_profiles: Vec::new(),
            selected_id: None,
            search_query: String::new(),
            sidebar_filter: SidebarFilter::default(),
            context_menu: None,
            editor: None,
            right_pane: RightPane::Welcome,
            modal: None,
            updates: UpdateState::default(),
            host_statuses: HashMap::new(),
            active_sessions: HashMap::new(),
            failed_sessions: HashMap::new(),
            pending_tunnels: HashMap::new(),
            toasts: Vec::new(),
            corrupt_banner,
            system_dark: theme::detect_system_dark(),
            window_id: None,
            window_size: iced::Size::new(win_w, win_h),
            window_position,
            cursor_position: iced::Point::ORIGIN,
            before_draft: None,
            password_gen: 0,
            credential_password_gen: 0,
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
        Self::main_window_settings_for(&AppConfig::default())
    }

    pub fn main_window_settings_for(config: &AppConfig) -> window::Settings {
        let icon = tray::decode_rgba_png(include_bytes!("../../data/io.github.dawiisss.ver.png"))
            .and_then(|(w, h, rgba)| window::icon::from_rgba(rgba, w, h).ok());
        let (w, h) = config.sanitized_window_size();
        let position = match config.sanitized_window_position() {
            Some((x, y)) => window::Position::Specific(iced::Point::new(x, y)),
            None => window::Position::Default,
        };
        window::Settings {
            size: iced::Size::new(w, h),
            min_size: Some(iced::Size::new(
                AppConfig::MIN_WINDOW_WIDTH,
                AppConfig::MIN_WINDOW_HEIGHT,
            )),
            position,
            decorations: false,
            icon,
            exit_on_close_request: false,
            ..Default::default()
        }
    }

    fn persist_window_geometry(&mut self) {
        let width = self
            .window_size
            .width
            .round()
            .max(AppConfig::MIN_WINDOW_WIDTH) as u32;
        let height = self
            .window_size
            .height
            .round()
            .max(AppConfig::MIN_WINDOW_HEIGHT) as u32;
        let (x, y) = match self.window_position {
            Some(p) => (Some(p.x.round() as i32), Some(p.y.round() as i32)),
            None => (self.config.window_x, self.config.window_y),
        };
        if self.config.window_width == Some(width)
            && self.config.window_height == Some(height)
            && self.config.window_x == x
            && self.config.window_y == y
        {
            return;
        }
        let _ = storage::update_config(&mut self.config, |cfg| {
            cfg.window_width = Some(width);
            cfg.window_height = Some(height);
            cfg.window_x = x;
            cfg.window_y = y;
        });
    }

    fn open_or_focus_window(&mut self) -> Task<Message> {
        if let Some(id) = self.window_id {
            return window::gain_focus(id);
        }
        let (id, task) = window::open(Self::main_window_settings_for(&self.config));
        self.window_id = Some(id);
        task.map(Message::WindowOpened)
    }

    pub fn boot(boot: AppBoot) -> (Self, Task<Message>) {
        let mut app = Self::new(boot.connections, boot.config);
        app.credential_profiles = boot.credential_profiles;
        app.tray_rx = boot.tray_rx;
        app.system_dark = boot.system_dark;

        tray::update_launch_menu(&app.config, &app.connections);

        let open_task = app.open_or_focus_window();
        let mut tasks = vec![open_task, system::theme().map(Message::SystemThemeChanged)];

        if app.config.probe_on_startup {
            app.trigger_probes();
        }
        if app.config.check_updates_on_startup {
            tasks.push(app.updates.update(UpdateAction::Check));
        }

        // Select first connection if available
        let first_id = app
            .connections
            .iter()
            .min_by(|a, b| sidebar::compare_connections(a, b))
            .map(|c| c.id.clone());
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
        sidebar::filtered_connections(&self.connections, &self.search_query)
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
        self.check_targets(
            self.connections
                .iter()
                .filter(|c| !c.host.trim().is_empty())
                .map(ProbeTarget::new)
                .collect(),
        );
    }

    fn check_targets(&mut self, targets: Vec<ProbeTarget>) {
        let requests = targets
            .into_iter()
            .map(|target| {
                self.host_statuses
                    .insert(target.id.clone(), HostStatus::Probing);
                let (host, port) = target.endpoint.clone();
                (target, host, port)
            })
            .collect();
        spawn_batch_probe(
            requests,
            Duration::from_millis(1200),
            16,
            self.probe_tx.clone(),
        );
    }

    fn navigate(&mut self, next: Departure) -> Task<Message> {
        if matches!(next, Departure::Quit) && matches!(self.updates, UpdateState::Installing(_)) {
            return self.push_toast("Wait for the update to finish before quitting VER.", false);
        }
        if let Departure::Select(id) = &next {
            if self.selected_id.as_ref() == Some(id) && self.editor.is_some() {
                self.right_pane = self.pane_for(id);
                return Task::none();
            }
        }
        if self.editor.as_ref().is_some_and(|ed| ed.is_dirty) {
            self.modal = Some(ActiveModal::Unsaved(next));
            return operate(focusable::unfocus());
        }
        self.leave_editor(next)
    }

    fn leave_editor(&mut self, next: Departure) -> Task<Message> {
        match next {
            Departure::Select(id) => self.select_connection(id),
            Departure::Duplicate => self.duplicate_selected(),
            Departure::New => self.create_new_connection(),
            Departure::CancelDraft => {
                self.editor = None;
                self.right_pane = RightPane::Welcome;
                match self.before_draft.take() {
                    Some(id) => self.select_connection(id),
                    None => Task::none(),
                }
            }
            Departure::Quit => {
                self.persist_window_geometry();
                self.shutdown_all_sessions();
                iced::exit()
            }
        }
    }

    fn pane_for(&self, id: &str) -> RightPane {
        if self.active_sessions.contains_key(id)
            || self.pending_tunnels.contains_key(id)
            || self.failed_sessions.contains_key(id)
        {
            RightPane::Session(id.to_owned())
        } else {
            RightPane::Editor
        }
    }

    fn select_connection(&mut self, conn_id: String) -> Task<Message> {
        let Some(conn) = self.connections.iter().find(|c| c.id == conn_id) else {
            return Task::none();
        };
        self.selected_id = Some(conn_id.clone());

        let mut editor = ConnectionEditor::new(conn.clone(), String::new());
        editor.password_loaded = conn.protocol == Protocol::Ssh;
        self.editor = Some(editor);

        self.before_draft = None;
        self.right_pane = self.pane_for(&conn_id);

        if conn.protocol == Protocol::Ssh {
            return Task::none();
        }

        self.password_gen = self.password_gen.wrapping_add(1);
        let generation = self.password_gen;
        Task::perform(
            async move {
                let res = secrets::get_password(&conn_id)
                    .await
                    .map_err(|e| format!("{:#}", e));
                (conn_id, generation, res)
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
        conn.name.clear();
        conn.advanced_settings.vnc_color_level = self.config.default_vnc_color_level;
        if self.selected_id.is_some() {
            self.before_draft = self.selected_id.take();
        }
        self.editor = Some(ConnectionEditor::new(conn, String::new()));
        self.right_pane = RightPane::Editor;
        operation::focus(crate::ui::editor::name_input_id())
    }

    fn save_current_editor(&mut self) -> Task<Message> {
        let Some(editor) = self.editor.as_mut() else {
            return Task::none();
        };
        if self.selected_id.is_some() && !editor.is_dirty {
            return Task::none();
        }
        if let Err(err) = editor.validate() {
            editor.validation_error = Some(err);
            self.right_pane = RightPane::Editor;
            return Task::none();
        }

        let updated = &editor.connection;
        let target_changed = self
            .connections
            .iter()
            .find(|c| c.id == updated.id)
            .is_none_or(|saved| saved.probe_target() != updated.probe_target());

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
        if self.selected_id.is_none() {
            self.selected_id = Some(updated.id.clone());
            self.before_draft = None;
            self.search_query.clear();
        }
        tray::update_launch_menu(&self.config, &self.connections);

        let message = format!("Saved '{}'", updated.name);
        let secret_task = if updated.protocol != Protocol::Ssh
            && updated.credential_profile_id.is_none()
            && editor.password_loaded
        {
            update_keyring_password(updated.id.clone(), editor.password.clone())
        } else {
            Task::none()
        };
        if target_changed {
            let target = ProbeTarget::new(updated);
            self.check_targets(vec![target]);
        }
        Task::batch([self.push_toast(message, false), secret_task])
    }

    fn duplicate_selected(&mut self) -> Task<Message> {
        let Some(id) = self.selected_id.clone() else {
            return Task::none();
        };
        self.duplicate_connection_by_id(&id)
    }

    fn duplicate_connection_by_id(&mut self, conn_id: &str) -> Task<Message> {
        let Some(mut copy) = self.connections.iter().find(|c| c.id == conn_id).cloned() else {
            return Task::none();
        };
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name.push_str(" (Copy)");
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

        self.host_statuses.remove(&conn_id);
        let secret_task = update_keyring_password(conn_id, String::new());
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

    fn show_editor_or_welcome(&mut self) {
        self.right_pane = if self.editor.is_some() {
            RightPane::Editor
        } else {
            RightPane::Welcome
        };
    }

    fn resolve_connection_credentials(&self, conn: &Connection) -> Connection {
        let profile = conn
            .credential_profile_id
            .as_deref()
            .and_then(|id| self.credential_profiles.iter().find(|p| p.id == id));
        conn.resolved_with_profile(profile)
    }

    fn preferred_terminal(&self) -> Option<&str> {
        let trimmed = self.config.preferred_terminal.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }

    fn load_credential_profile_password(&mut self, profile_id: String) -> Task<Message> {
        self.credential_password_gen = self.credential_password_gen.wrapping_add(1);
        let generation = self.credential_password_gen;
        let key = credential_keyring_key(&profile_id);
        Task::perform(
            async move {
                let res = secrets::get_password(&key)
                    .await
                    .map_err(|e| format!("{:#}", e));
                (profile_id, generation, res)
            },
            |(profile_id, generation, result)| Message::CredentialPasswordLoaded {
                profile_id,
                generation,
                result,
            },
        )
    }

    fn send_wol_for_connection(&mut self, conn: Connection) -> Task<Message> {
        let mac = conn.mac_address.trim().to_string();
        if mac.is_empty() {
            return self.push_toast("No Wake-on-LAN MAC address configured", true);
        }
        match network::send_wol(&mac) {
            Ok(()) => {
                let target = ProbeTarget::new(&conn);
                if target.endpoint != (conn.host.clone(), conn.resolve_port()) {
                    return self.push_toast(
                        "Wake packet sent. The SSH gateway cannot confirm that the host woke up.",
                        false,
                    );
                }
                let conn_name = conn.name.clone();
                let (probe_host, probe_port) = target.endpoint.clone();
                if self.connections.iter().any(|c| target.matches(c)) {
                    self.host_statuses
                        .insert(target.id.clone(), HostStatus::Probing);
                }
                let toast = self.push_toast(
                    format!(
                        "Sent Wake-on-LAN to {} — polling {} for 30s…",
                        mac, conn_name
                    ),
                    false,
                );
                let poll_task = Task::perform(
                    async move {
                        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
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
                        (target, conn_name, last)
                    },
                    |(target, conn_name, status)| Message::WolPollFinished {
                        target,
                        conn_name,
                        status,
                    },
                );
                Task::batch([toast, poll_task])
            }
            Err(err) => self.push_toast(format!("Wake-on-LAN failed: {}", err), true),
        }
    }

    fn retry_session(&mut self, id: &str) -> Task<Message> {
        self.failed_sessions.remove(id);
        if let Some(editor) = self.editor.as_ref().filter(|ed| ed.connection.id == id) {
            let conn = editor.connection.clone();
            if conn
                .credential_profile_id
                .as_deref()
                .is_some_and(|pid| self.credential_profiles.iter().any(|p| p.id == pid))
            {
                return self.begin_launch_saved(conn);
            }
            return self.launch_connection(conn, editor.password.clone());
        }
        self.launch_saved_by_id(id)
    }

    fn launch_saved_by_id(&mut self, id: &str) -> Task<Message> {
        match self.connections.iter().find(|c| c.id == id).cloned() {
            Some(conn) => self.begin_launch_saved(conn),
            None => Task::none(),
        }
    }

    fn begin_launch_saved(&mut self, conn: Connection) -> Task<Message> {
        if conn.protocol == Protocol::Ssh {
            return self.launch_connection(conn, String::new());
        }
        let uses_profile = conn
            .credential_profile_id
            .as_deref()
            .is_some_and(|pid| self.credential_profiles.iter().any(|p| p.id == pid));
        // If using per-connection credentials and already loaded in editor, use directly.
        if !uses_profile {
            if let Some(ed) = &self.editor {
                if ed.connection.id == conn.id && ed.password_loaded {
                    return self.launch_connection(conn, ed.password.clone());
                }
            }
        }
        let keyring_key = conn.password_keyring_key(&self.credential_profiles);
        Task::perform(
            async move {
                let res = secrets::get_password(&keyring_key)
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
            let resolved = self.resolve_connection_credentials(&conn);
            let prompt = CredentialsPrompt::new(resolved, is_saved);
            let focus_id = prompt.initial_focus_id();
            self.modal = Some(ActiveModal::Credentials(Box::new(prompt)));
            return operation::focus(focus_id);
        }
        self.launch_connection_now(conn, pass)
    }

    fn launch_connection_now(&mut self, conn: Connection, pass: String) -> Task<Message> {
        let conn = self.resolve_connection_credentials(&conn);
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

        match session::launch_viewer_with_terminal(&conn, &pass, self.preferred_terminal()) {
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
        let id = conn.id;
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
                self.persist_window_geometry();
                if self.window_id == Some(id) {
                    self.window_id = None;
                }
                if !tray::is_available() || !self.config.close_to_tray {
                    self.shutdown_all_sessions();
                    return iced::exit();
                }
                Task::none()
            }
            Message::WindowCloseRequested(id) => {
                self.persist_window_geometry();
                if tray::is_available() && self.config.close_to_tray {
                    if self.window_id == Some(id) {
                        self.window_id = None;
                    }
                    window::close(id)
                } else {
                    self.navigate(Departure::Quit)
                }
            }
            Message::WindowResized(id, size) => {
                if self.window_id.is_none() || self.window_id == Some(id) {
                    self.window_size = size;
                }
                Task::none()
            }
            Message::WindowMoved(point) => {
                self.window_position = Some(point);
                Task::none()
            }
            Message::CursorMoved(point) => {
                self.cursor_position = point;
                Task::none()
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
                    self.navigate(Departure::Quit)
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
                self.toasts.retain(|t| t.id != id);
                Task::none()
            }
            Message::RefreshProbes => {
                self.trigger_probes();
                self.push_toast("Refreshing host reachability…", false)
            }
            Message::ScheduledProbe => {
                self.trigger_probes();
                Task::none()
            }
            Message::ProbeUpdate(target, status) => {
                if self.connections.iter().any(|c| target.matches(c)) {
                    self.host_statuses.insert(target.id, status);
                }
                Task::none()
            }
            Message::WolPollFinished {
                target,
                conn_name,
                status,
            } => {
                if !self.connections.iter().any(|c| target.matches(c)) {
                    return Task::none();
                }
                let task = if let HostStatus::Online { latency_ms } = &status {
                    self.push_toast(
                        format!("{conn_name} is now online ({latency_ms} ms)"),
                        false,
                    )
                } else {
                    Task::none()
                };
                self.host_statuses.insert(target.id, status);
                task
            }
            Message::PasswordSaved(Ok(())) => Task::none(),
            Message::PasswordSaved(Err(err)) => self.push_toast(
                format!("Could not update the password in the system keyring. {err}"),
                true,
            ),
            Message::PasswordLoaded {
                conn_id,
                generation,
                result,
            } => {
                if generation != self.password_gen {
                    return Task::none();
                }
                if let Some(ed) = self.editor.as_mut() {
                    if ed.connection.id == conn_id && !ed.password_loaded {
                        match result {
                            Ok(opt) => {
                                ed.password = opt.unwrap_or_default();
                                ed.password_loaded = true;
                                ed.password_load_failed = false;
                            }
                            Err(err) => {
                                ed.password_load_failed = true;
                                return self
                                    .push_toast(format!("Keyring read failed: {}", err), true);
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::CredentialPasswordLoaded {
                profile_id,
                generation,
                result,
            } => {
                if generation != self.credential_password_gen {
                    return Task::none();
                }
                if let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal {
                    if dlg.selected_id.as_deref() == Some(profile_id.as_str())
                        && !dlg.password_loaded
                    {
                        match result {
                            Ok(opt) => {
                                dlg.password = opt.unwrap_or_default();
                                dlg.password_loaded = true;
                                dlg.password_load_failed = false;
                            }
                            Err(err) => {
                                dlg.password_load_failed = true;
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
                    if self.right_pane == RightPane::Session(bus.conn_id) {
                        self.show_editor_or_welcome();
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
                    self.context_menu = None;
                    self.search_query = q;
                    Task::none()
                }
                SidebarMessage::Refresh => self.update(Message::RefreshProbes),
                SidebarMessage::ProtocolFilterChanged(proto) => {
                    self.context_menu = None;
                    self.sidebar_filter.protocol = proto;
                    Task::none()
                }
                SidebarMessage::ToggleOnlineOnly => {
                    self.context_menu = None;
                    self.sidebar_filter.online_only = !self.sidebar_filter.online_only;
                    Task::none()
                }
                SidebarMessage::ResetFilters => {
                    self.context_menu = None;
                    self.search_query.clear();
                    self.sidebar_filter = SidebarFilter::default();
                    Task::none()
                }
                SidebarMessage::ToggleGroup(group) => {
                    self.context_menu = None;
                    if let Err(err) = storage::update_config(&mut self.config, |cfg| {
                        cfg.toggle_group_collapsed(&group);
                    }) {
                        return self
                            .push_toast(format!("Could not save sidebar state: {:#}", err), true);
                    }
                    Task::none()
                }
                SidebarMessage::OpenContextMenu(conn_id) => {
                    if self.connections.iter().any(|c| c.id == conn_id) {
                        self.context_menu = Some(ContextMenuState {
                            conn_id,
                            position: self.cursor_position,
                        });
                    }
                    Task::none()
                }
                SidebarMessage::SelectFirst => {
                    self.context_menu = None;
                    let first = sidebar::visible_connections_filtered(
                        &self.connections,
                        &self.search_query,
                        self.sidebar_filter,
                        &self.host_statuses,
                    )
                    .first()
                    .map(|c| c.id.clone());
                    match first {
                        Some(id) => self.navigate(Departure::Select(id)),
                        None => Task::none(),
                    }
                }
                SidebarMessage::ClearSearch => {
                    self.search_query.clear();
                    Task::none()
                }
                SidebarMessage::Select(id) => {
                    self.context_menu = None;
                    self.navigate(Departure::Select(id))
                }
                SidebarMessage::Connect(id) => {
                    self.context_menu = None;
                    if self.modal.is_some() || self.selected_id.as_ref() != Some(&id) {
                        return Task::none();
                    }
                    self.connect_selected()
                }
                SidebarMessage::TogglePin(id) => {
                    self.context_menu = None;
                    self.toggle_pin(id)
                }
                SidebarMessage::NewConnection => {
                    self.context_menu = None;
                    self.navigate(Departure::New)
                }
            },
            Message::ContextMenu(action) => {
                self.context_menu = None;
                match action {
                    ContextMenuAction::Close => Task::none(),
                    ContextMenuAction::Connect(id) => self.launch_saved_by_id(&id),
                    ContextMenuAction::TogglePin(id) => self.toggle_pin(id),
                    ContextMenuAction::WakeOnLan(id) => {
                        match self.connections.iter().find(|c| c.id == id).cloned() {
                            Some(conn) => self.send_wol_for_connection(conn),
                            None => Task::none(),
                        }
                    }
                    ContextMenuAction::CopyHost(id) => {
                        let Some(conn) = self.connections.iter().find(|c| c.id == id) else {
                            return Task::none();
                        };
                        let host_str = if conn.host.trim().is_empty() {
                            return self.push_toast("Connection has no host configured", true);
                        } else {
                            format_host_port(&conn.host, conn.resolve_port())
                        };
                        Task::batch([
                            clipboard::write(host_str.clone()),
                            self.push_toast(format!("Copied {host_str}"), false),
                        ])
                    }
                    ContextMenuAction::Duplicate(id) => self.duplicate_connection_by_id(&id),
                    ContextMenuAction::Delete(id) => {
                        if let Some(conn) = self.connections.iter().find(|c| c.id == id) {
                            self.modal = Some(ActiveModal::ConfirmDelete {
                                conn_id: conn.id.clone(),
                                conn_name: conn.name.clone(),
                            });
                            return operate(focusable::unfocus());
                        }
                        Task::none()
                    }
                }
            }
            Message::Editor(msg) => match msg {
                EditorMessage::CancelDraft => self.navigate(Departure::CancelDraft),
                EditorMessage::Save => self.save_current_editor(),
                EditorMessage::Connect => {
                    let Some(ed) = self.editor.as_mut() else {
                        return Task::none();
                    };
                    if let Err(err) = ed.validate() {
                        ed.validation_error = Some(err);
                        return Task::none();
                    }
                    let conn = ed.connection.clone();
                    if conn
                        .credential_profile_id
                        .as_deref()
                        .is_some_and(|pid| self.credential_profiles.iter().any(|p| p.id == pid))
                    {
                        return self.begin_launch_saved(conn);
                    }
                    let pass = ed.password.clone();
                    self.launch_connection(conn, pass)
                }
                EditorMessage::ManageCredentialProfiles => {
                    self.update(Message::OpenModal(ModalKind::CredentialProfiles))
                }
                EditorMessage::ViewSession => {
                    if let Some(ed) = &self.editor {
                        self.right_pane = RightPane::Session(ed.connection.id.clone());
                    }
                    Task::none()
                }
                EditorMessage::Duplicate => self.navigate(Departure::Duplicate),
                EditorMessage::DeleteRequested => {
                    if self.selected_id.is_none() {
                        return self.navigate(Departure::CancelDraft);
                    }
                    if let Some(ed) = &self.editor {
                        self.modal = Some(ActiveModal::ConfirmDelete {
                            conn_id: ed.connection.id.clone(),
                            conn_name: ed.connection.name.clone(),
                        });
                        return operate(focusable::unfocus());
                    }
                    Task::none()
                }
                EditorMessage::WakeOnLan => {
                    let Some(conn) = self.editor.as_ref().map(|e| e.connection.clone()) else {
                        return Task::none();
                    };
                    self.send_wol_for_connection(conn)
                }
                EditorMessage::BrowseRdpSharedFolder => BrowseTarget::RdpSharedFolder.pick(),
                EditorMessage::BrowseSshIdentityFile => BrowseTarget::SshIdentityFile.pick(),
                EditorMessage::BrowseSshTunnelIdentityFile => {
                    BrowseTarget::SshTunnelIdentityFile.pick()
                }
                other => {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.apply(other);
                    }
                    Task::none()
                }
            },
            Message::BrowseResult { target, path } => {
                if let Some(p) = path {
                    let s = p.to_string_lossy().to_string();
                    match target {
                        BrowseTarget::RdpSharedFolder => {
                            if let Some(ed) = self.editor.as_mut() {
                                ed.apply(EditorMessage::RdpSharedFolderChanged(s));
                            }
                        }
                        BrowseTarget::SshIdentityFile => {
                            if let Some(ed) = self.editor.as_mut() {
                                ed.apply(EditorMessage::SshIdentityFileChanged(s));
                            }
                        }
                        BrowseTarget::SshTunnelIdentityFile => {
                            if let Some(ed) = self.editor.as_mut() {
                                ed.apply(EditorMessage::SshTunnelIdentityFileChanged(s));
                            }
                        }
                        BrowseTarget::CredentialSshIdentityFile => {
                            if let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal {
                                dlg.apply(CredentialProfilesMessage::SshIdentityFileChanged(s));
                            }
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
                    self.show_editor_or_welcome();
                    Task::none()
                }
                SessionViewMessage::Disconnect(id) => {
                    if let Some(sess) = self.active_sessions.remove(&id) {
                        sess.disconnect();
                    }
                    self.show_editor_or_welcome();
                    self.push_toast("Session disconnected", false)
                }
                SessionViewMessage::CancelTunnel(id) => {
                    if let Some(pending) = self.pending_tunnels.remove(&id) {
                        pending.cancel();
                    }
                    self.show_editor_or_welcome();
                    self.push_toast("Cancelled SSH tunnel", false)
                }
                SessionViewMessage::Retry(id) => self.retry_session(&id),
                SessionViewMessage::TrustNewCertAndRetry(id) => {
                    let cert = self
                        .failed_sessions
                        .get(&id)
                        .and_then(|f| f.changed_cert.as_ref());
                    let Some(cert) = cert else {
                        return self
                            .push_toast("No changed certificate information available", true);
                    };
                    if let Err(err) = cert.remove_cached_cert() {
                        return self.push_toast(err, true);
                    }
                    let toast = self.push_toast(
                        format!(
                            "Cleared old certificate for {}; reconnecting…",
                            cert.host_label
                        ),
                        false,
                    );
                    let launch = self.retry_session(&id);
                    Task::batch([toast, launch])
                }
                SessionViewMessage::CopyLog(log) => {
                    let copy_task = clipboard::write(log);
                    let toast_task = self.push_toast("Copied session log to clipboard", false);
                    Task::batch([copy_task, toast_task])
                }
            },
            Message::OpenModal(kind) => {
                self.context_menu = None;
                match kind {
                    ModalKind::QuickConnect => {
                        self.modal = Some(ActiveModal::QuickConnect(QuickConnectDialog::new(
                            self.config.default_protocol,
                        )));
                        return operation::focus(quick_connect::target_input_id());
                    }
                    ModalKind::CredentialProfiles => {
                        let initial_id = self
                            .editor
                            .as_ref()
                            .and_then(|e| e.connection.credential_profile_id.as_deref());
                        let dlg =
                            CredentialProfilesDialog::open(&self.credential_profiles, initial_id);
                        let load_id = dlg.selected_id.clone();
                        self.modal = Some(ActiveModal::CredentialProfiles(dlg));
                        let unfocus = operate(focusable::unfocus());
                        return match load_id {
                            Some(pid) => {
                                Task::batch([unfocus, self.load_credential_profile_password(pid)])
                            }
                            None => unfocus,
                        };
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
                operate(focusable::unfocus())
            }
            Message::CloseModal => {
                if matches!(self.modal, Some(ActiveModal::Unsaved(_))) {
                    self.show_editor_or_welcome();
                }
                if let Some(ActiveModal::Discovery(ref mut d)) = self.modal {
                    d.cancel();
                }
                self.modal = None;
                Task::none()
            }
            Message::DiscardChanges => match self.modal.take() {
                Some(ActiveModal::Unsaved(next)) => self.leave_editor(next),
                other => {
                    self.modal = other;
                    Task::none()
                }
            },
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
                QuickConnectMessage::Close => self.update(Message::CloseModal),
                QuickConnectMessage::ConnectRecent(id) => {
                    self.modal = None;
                    self.launch_saved_by_id(&id)
                }
                QuickConnectMessage::Connect | QuickConnectMessage::SaveAndConnect => {
                    let save_it = matches!(msg, QuickConnectMessage::SaveAndConnect);
                    let built = match &self.modal {
                        Some(ActiveModal::QuickConnect(qc)) => qc.build_connection(),
                        _ => return Task::none(),
                    };
                    match built {
                        Ok((conn, pass)) => {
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
                                    tasks
                                        .push(update_keyring_password(conn.id.clone(), pw.clone()));
                                }
                                if !self.editor.as_ref().is_some_and(|e| e.is_dirty) {
                                    self.before_draft = None;
                                    self.selected_id = Some(conn.id.clone());
                                    self.editor = Some(ConnectionEditor::new(
                                        conn.clone(),
                                        pass.clone().unwrap_or_default(),
                                    ));
                                    self.right_pane = RightPane::Editor;
                                }
                            }
                            self.modal = None;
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
                CredentialsMessage::Cancel => self.update(Message::CloseModal),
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
                        let linked_profile_id = conn
                            .credential_profile_id
                            .clone()
                            .filter(|pid| self.credential_profiles.iter().any(|p| &p.id == pid));
                        if let Some(pid) = linked_profile_id {
                            if let Err(err) =
                                storage::update_credentials(&mut self.credential_profiles, |list| {
                                    if let Some(profile) = list.iter_mut().find(|p| p.id == pid) {
                                        profile.username.clone_from(&conn.username);
                                        profile
                                            .rdp_domain
                                            .clone_from(&conn.advanced_settings.rdp_domain);
                                    }
                                })
                            {
                                tasks.push(self.push_toast(
                                    format!("Could not save credential profile: {:#}", err),
                                    true,
                                ));
                            }
                            if !pass.is_empty() {
                                tasks.push(update_keyring_password(
                                    credential_keyring_key(&pid),
                                    pass.clone(),
                                ));
                            }
                        } else {
                            let apply_login = |target: &mut Connection| {
                                target.username.clone_from(&conn.username);
                                target
                                    .advanced_settings
                                    .rdp_domain
                                    .clone_from(&conn.advanced_settings.rdp_domain);
                            };
                            if let Err(err) =
                                storage::update_connections(&mut self.connections, |list| {
                                    if let Some(existing) =
                                        list.iter_mut().find(|c| c.id == conn.id)
                                    {
                                        apply_login(existing);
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
                                    apply_login(&mut ed.connection);
                                    ed.password = pass.clone();
                                    ed.password_loaded = true;
                                    ed.password_load_failed = false;
                                }
                            }
                            if !pass.is_empty() {
                                tasks.push(update_keyring_password(conn.id.clone(), pass.clone()));
                            }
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
            Message::CredentialProfiles(msg) => match msg {
                CredentialProfilesMessage::Close => self.update(Message::CloseModal),
                CredentialProfilesMessage::BrowseSshIdentityFile => {
                    BrowseTarget::CredentialSshIdentityFile.pick()
                }
                CredentialProfilesMessage::NewProfile => {
                    if let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal {
                        dlg.start_new();
                    }
                    Task::none()
                }
                CredentialProfilesMessage::Select(id) => {
                    let Some(profile) = self
                        .credential_profiles
                        .iter()
                        .find(|p| p.id == id)
                        .cloned()
                    else {
                        return Task::none();
                    };
                    if let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal {
                        dlg.load_profile(&profile);
                    }
                    self.load_credential_profile_password(id)
                }
                CredentialProfilesMessage::Save => {
                    let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal else {
                        return Task::none();
                    };
                    if let Err(err) = dlg.draft.validate() {
                        dlg.error = Some(err);
                        return Task::none();
                    }
                    let mut saved = dlg.draft.clone();
                    saved.sanitize();
                    if let Err(err) =
                        storage::update_credentials(&mut self.credential_profiles, |list| {
                            if let Some(existing) = list.iter_mut().find(|p| p.id == saved.id) {
                                *existing = saved.clone();
                            } else {
                                list.push(saved.clone());
                            }
                        })
                    {
                        dlg.error = Some(format!("Failed to save profile: {:#}", err));
                        return Task::none();
                    }
                    let secret_task = if dlg.password_loaded {
                        update_keyring_password(saved.keyring_key(), dlg.password.clone())
                    } else {
                        Task::none()
                    };
                    dlg.selected_id = Some(saved.id.clone());
                    dlg.draft = saved.clone();
                    dlg.is_new = false;
                    dlg.is_dirty = false;
                    dlg.error = None;
                    Task::batch([
                        self.push_toast(
                            format!("Saved credential profile '{}'", saved.name),
                            false,
                        ),
                        secret_task,
                    ])
                }
                CredentialProfilesMessage::Delete(id) => {
                    let removed_name = self
                        .credential_profiles
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    if let Err(err) =
                        storage::update_credentials(&mut self.credential_profiles, |list| {
                            list.retain(|p| p.id != id);
                        })
                    {
                        return self.push_toast(
                            format!("Failed to delete credential profile: {:#}", err),
                            true,
                        );
                    }
                    let has_refs = self
                        .connections
                        .iter()
                        .any(|c| c.credential_profile_id.as_deref() == Some(id.as_str()));
                    if has_refs {
                        let _ = storage::update_connections(&mut self.connections, |list| {
                            for conn in list.iter_mut() {
                                if conn.credential_profile_id.as_deref() == Some(id.as_str()) {
                                    conn.credential_profile_id = None;
                                }
                            }
                        });
                    }
                    if let Some(ed) = self.editor.as_mut() {
                        if ed.connection.credential_profile_id.as_deref() == Some(id.as_str()) {
                            ed.connection.credential_profile_id = None;
                        }
                    }
                    let next_id = self.credential_profiles.first().map(|p| p.id.clone());
                    if let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal {
                        *dlg = CredentialProfilesDialog::open(
                            &self.credential_profiles,
                            next_id.as_deref(),
                        );
                    }
                    let mut tasks = vec![
                        update_keyring_password(credential_keyring_key(&id), String::new()),
                        self.push_toast(
                            format!("Deleted credential profile '{}'", removed_name),
                            false,
                        ),
                    ];
                    if let Some(pid) = next_id {
                        tasks.push(self.load_credential_profile_password(pid));
                    }
                    Task::batch(tasks)
                }
                other => {
                    if let Some(ActiveModal::CredentialProfiles(ref mut dlg)) = self.modal {
                        dlg.apply(other);
                    }
                    Task::none()
                }
            },
            Message::Discovery(msg) => match msg {
                DiscoveryMessage::Close => self.update(Message::CloseModal),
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
                ImportMessage::Close => self.update(Message::CloseModal),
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
                ExportMessage::Close => self.update(Message::CloseModal),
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
            Message::Updates(UpdateAction::CheckOnStartup(enabled)) => {
                match storage::update_config(&mut self.config, |c| {
                    c.check_updates_on_startup = enabled
                }) {
                    Ok(()) => Task::none(),
                    Err(err) => {
                        self.push_toast(format!("Could not save preferences. {err:#}"), true)
                    }
                }
            }
            Message::Updates(UpdateAction::BrowserResult(Err(_))) => self.push_toast(
                "Could not open the browser. Visit github.com/dawiisss/ver/releases",
                true,
            ),
            Message::Updates(action) => {
                let finished = matches!(action, UpdateAction::Installed(_))
                    && matches!(self.updates, UpdateState::Installing(_));
                let task = self.updates.update(action);
                if finished && !matches!(self.modal, Some(ActiveModal::About)) {
                    return match &self.updates {
                        UpdateState::Installed(tag) => self.push_toast(
                            format!("VER {tag} installed. Quit and reopen VER when ready."),
                            false,
                        ),
                        UpdateState::Failed(err) => self.push_toast(err.clone(), true),
                        _ => task,
                    };
                }
                task
            }
            Message::Preferences(msg) => {
                let result = match msg {
                    PreferencesMessage::Close => return self.update(Message::CloseModal),
                    PreferencesMessage::ManageCredentials => {
                        return self.update(Message::OpenModal(ModalKind::CredentialProfiles))
                    }
                    PreferencesMessage::Updates => {
                        return self.update(Message::OpenModal(ModalKind::About))
                    }
                    PreferencesMessage::ThemeChanged(choice) => {
                        storage::update_config(&mut self.config, |c| {
                            c.theme = choice.as_config_str().into()
                        })
                    }
                    PreferencesMessage::DefaultProtocolChanged(protocol) => {
                        storage::update_config(&mut self.config, |c| c.default_protocol = protocol)
                    }
                    PreferencesMessage::AutoConnectLastToggled(enabled) => {
                        storage::update_config(&mut self.config, |c| c.auto_connect_last = enabled)
                    }
                    PreferencesMessage::DefaultVncColorChanged(level) => {
                        storage::update_config(&mut self.config, |c| {
                            c.default_vnc_color_level = level
                        })
                    }
                    PreferencesMessage::PreferredTerminalChanged(choice) => {
                        storage::update_config(&mut self.config, |c| {
                            c.preferred_terminal = choice.as_config_str().into()
                        })
                    }
                    PreferencesMessage::CloseToTrayToggled(enabled) => {
                        storage::update_config(&mut self.config, |c| c.close_to_tray = enabled)
                    }
                    PreferencesMessage::ProbeOnStartupToggled(enabled) => {
                        storage::update_config(&mut self.config, |c| c.probe_on_startup = enabled)
                    }
                    PreferencesMessage::ProbeIntervalChanged(interval) => {
                        storage::update_config(&mut self.config, |c| {
                            c.probe_interval_secs = interval.as_secs()
                        })
                    }
                };
                match result {
                    Ok(()) => Task::none(),
                    Err(err) => {
                        self.push_toast(format!("Could not save preferences. {err:#}"), true)
                    }
                }
            }
            Message::Tray(msg) => match msg {
                TrayMessage::Show | TrayMessage::Unavailable => self.open_or_focus_window(),
                TrayMessage::Connect(id) => {
                    if let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned() {
                        let win_task = self.open_or_focus_window();
                        let launch = self.begin_launch_saved(conn);
                        Task::batch([win_task, launch])
                    } else {
                        Task::none()
                    }
                }
                TrayMessage::Quit => {
                    let task = self.navigate(Departure::Quit);
                    if matches!(self.modal, Some(ActiveModal::Unsaved(_)))
                        && self.window_id.is_none()
                    {
                        return self.open_or_focus_window();
                    }
                    task
                }
            },
            Message::Shortcut(action) if self.modal.is_some() => {
                let modal = crate::ui::components::MODAL_ID.into();
                match action {
                    ShortcutAction::Escape => self.update(Message::CloseModal),
                    ShortcutAction::FocusNext => operate(scope(modal, focusable::focus_next())),
                    ShortcutAction::FocusPrevious => {
                        operate(scope(modal, focusable::focus_previous()))
                    }
                    _ => Task::none(),
                }
            }
            Message::Shortcut(action) => match action {
                ShortcutAction::Escape => {
                    if self.context_menu.take().is_some() {
                        return Task::none();
                    }
                    self.update(Message::Sidebar(SidebarMessage::ResetFilters))
                }
                ShortcutAction::QuickConnect => {
                    self.update(Message::OpenModal(ModalKind::QuickConnect))
                }
                ShortcutAction::NewConnection => self.navigate(Departure::New),
                ShortcutAction::SaveEditor => self.save_current_editor(),
                ShortcutAction::FocusSearch => operation::focus(sidebar::search_input_id())
                    .chain(operation::select_all(sidebar::search_input_id())),
                ShortcutAction::FocusNext => operation::focus_next(),
                ShortcutAction::FocusPrevious => operation::focus_previous(),
                ShortcutAction::SelectPrev | ShortcutAction::SelectNext => {
                    let visible = sidebar::visible_connections_filtered(
                        &self.connections,
                        &self.search_query,
                        self.sidebar_filter,
                        &self.host_statuses,
                    );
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
                        _ => 0,
                    };
                    let target_id = visible[next_idx].id.clone();
                    self.navigate(Departure::Select(target_id))
                }
                ShortcutAction::Preferences => {
                    self.update(Message::OpenModal(ModalKind::Preferences))
                }
                ShortcutAction::Discovery => self.update(Message::OpenModal(ModalKind::Discovery)),
                ShortcutAction::Import => self.update(Message::OpenModal(ModalKind::Import)),
                ShortcutAction::Export => self.update(Message::OpenModal(ModalKind::Export)),
                ShortcutAction::Refresh => self.update(Message::RefreshProbes),
                ShortcutAction::Shortcuts => self.update(Message::OpenModal(ModalKind::Shortcuts)),
                ShortcutAction::Quit => self.navigate(Departure::Quit),
                ShortcutAction::ConnectSelected => self.connect_selected(),
                ShortcutAction::DeleteSelected => {
                    self.update(Message::Editor(EditorMessage::DeleteRequested))
                }
                ShortcutAction::TogglePinSelected => {
                    if let Some(id) = self.selected_id.clone() {
                        self.toggle_pin(id)
                    } else {
                        Task::none()
                    }
                }
            },
            Message::Quit => self.navigate(Departure::Quit),
        }
    }

    fn connect_selected(&mut self) -> Task<Message> {
        if self.right_pane == RightPane::Editor
            && self
                .editor
                .as_ref()
                .is_some_and(|e| e.is_dirty || self.selected_id.is_none())
        {
            return self.update(Message::Editor(EditorMessage::Connect));
        }
        match self.selected_connection().cloned() {
            Some(conn) => self.begin_launch_saved(conn),
            None => Task::none(),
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
            window::resize_events().map(|(id, size)| Message::WindowResized(id, size)),
            system::theme_changes().map(Message::SystemThemeChanged),
            event::listen_with(|evt, status, _win| match evt {
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    map_shortcut(&key, modifiers, status == event::Status::Captured)
                        .map(Message::Shortcut)
                }
                Event::Window(window::Event::Moved(pos)) => Some(Message::WindowMoved(pos)),
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Message::CursorMoved(position))
                }
                _ => None,
            }),
            channel_subscription("ver_session_bus", self.session_rx.clone())
                .map(Message::SessionEvent),
            channel_subscription("ver_discovery_bus", self.discovery_rx.clone())
                .map(|(id, ev)| Message::Discovery(DiscoveryMessage::ScanUpdate(id, ev))),
            channel_subscription("ver_probe_bus", self.probe_rx.clone())
                .map(|(target, status)| Message::ProbeUpdate(target, status)),
        ];

        if self.config.probe_interval_secs > 0 {
            subs.push(
                iced::time::every(Duration::from_secs(self.config.probe_interval_secs))
                    .map(|_| Message::ScheduledProbe),
            );
        }

        if let Some(tray_rx) = &self.tray_rx {
            subs.push(channel_subscription("ver_tray_bus", tray_rx.clone()).map(Message::Tray));
        }

        Subscription::batch(subs)
    }

    pub fn view(&self) -> Element<'_, Message> {
        let drag_title = mouse_area(
            container(
                row![
                    app_logo(30.0),
                    text("VER").size(18).font(theme::SEMIBOLD),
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

        let close_tip = if tray::is_available() && self.config.close_to_tray {
            "Hide to Tray"
        } else {
            "Quit"
        };
        let window_controls = row![
            icon_button_with_tip(
                IconKind::Minimize,
                14.0,
                "Minimize",
                Message::MinimizeWindow,
                theme::ghost_button
            ),
            icon_button_with_tip(
                IconKind::Maximize,
                13.0,
                "Maximize / Restore",
                Message::ToggleMaximizeWindow,
                theme::ghost_button
            ),
            icon_button_with_tip(
                IconKind::Close,
                14.0,
                close_tip,
                Message::CloseWindowButton,
                theme::window_close_button
            ),
        ]
        .spacing(2)
        .align_y(Vertical::Center);

        let toolbar = container(
            row![
                drag_title,
                labeled_tool(
                    IconKind::Bolt,
                    "Quick Connect",
                    "Ctrl+K",
                    ModalKind::QuickConnect
                ),
                labeled_tool(IconKind::Radar, "Discover", "Ctrl+D", ModalKind::Discovery),
                container(rule::vertical(1)).height(20).padding([0, 5]),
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
                container(rule::vertical(1)).height(20).padding([0, 5]),
                toolbar_icon_button(
                    IconKind::Key,
                    "Shared Credential Profiles",
                    Message::OpenModal(ModalKind::CredentialProfiles),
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
                match self.updates {
                    UpdateState::Available(_) => labeled_tool(
                        IconKind::Import,
                        "Update",
                        "Update available",
                        ModalKind::About
                    ),
                    UpdateState::Installing(_) => labeled_tool(
                        IconKind::Refresh,
                        "Updating…",
                        "Installing update",
                        ModalKind::About
                    ),
                    UpdateState::Installed(_) => labeled_tool(
                        IconKind::Check,
                        "Updated",
                        "Quit and reopen VER when ready",
                        ModalKind::About
                    ),
                    _ => toolbar_icon_button(
                        IconKind::Info,
                        "About VER & updates",
                        Message::OpenModal(ModalKind::About)
                    ),
                },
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
            self.sidebar_filter,
            &self.config.collapsed_groups,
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
                    ed.view_profile(
                        false,
                        false,
                        &HostStatus::Unknown,
                        self.selected_id.is_none(),
                        &self.credential_profiles,
                    )
                    .map(Message::Editor)
                } else {
                    self.view_welcome()
                }
            }
            RightPane::Editor => {
                if let Some(ed) = &self.editor {
                    let is_active = self.active_sessions.contains_key(&ed.connection.id);
                    let is_pending = self.pending_tunnels.contains_key(&ed.connection.id);
                    let status = self
                        .selected_connection()
                        .filter(|saved| saved.probe_target() == ed.connection.probe_target())
                        .and_then(|saved| self.host_statuses.get(&saved.id))
                        .unwrap_or(&HostStatus::Unknown);
                    ed.view_profile(
                        is_active,
                        is_pending,
                        status,
                        self.selected_id.is_none(),
                        &self.credential_profiles,
                    )
                    .map(Message::Editor)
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

        if let Some(menu) = &self.context_menu {
            if let Some(conn) = self.connections.iter().find(|c| c.id == menu.conn_id) {
                layers.push(self.view_context_menu(conn, menu.position));
            }
        }

        let recent = recent_connections(&self.config, &self.connections);
        if let Some(modal) = &self.modal {
            let modal_el: Element<'_, Message> = match modal {
                ActiveModal::QuickConnect(qc) => qc.view(recent).map(Message::QuickConnect),
                ActiveModal::Credentials(cred) => cred.view().map(Message::Credentials),
                ActiveModal::CredentialProfiles(cp) => cp
                    .view(&self.credential_profiles, &self.connections)
                    .map(Message::CredentialProfiles),
                ActiveModal::Discovery(d) => d.view().map(Message::Discovery),
                ActiveModal::Import(imp) => imp.view().map(Message::Import),
                ActiveModal::Export(exp) => exp
                    .view(&self.connections, self.selected_connection())
                    .map(Message::Export),
                ActiveModal::Preferences => {
                    PreferencesWindow::view(&self.config).map(Message::Preferences)
                }
                ActiveModal::Shortcuts => ShortcutsDialog::view(Message::CloseModal),
                ActiveModal::About => self.updates.view(self.config.check_updates_on_startup),
                ActiveModal::Unsaved(_) => {
                    let body = text("Your connection has unsaved changes. Keep editing to save them, or discard them to continue.").size(14);
                    let footer = row![
                        space::horizontal(),
                        button(text("Keep editing").size(13))
                            .on_press(Message::CloseModal)
                            .padding([9, 14])
                            .style(theme::secondary_button),
                        button(text("Discard changes").size(13))
                            .on_press(Message::DiscardChanges)
                            .padding([9, 14])
                            .style(theme::danger_button),
                    ]
                    .spacing(10);
                    modal_overlay(
                        "Unsaved changes",
                        body.into(),
                        Some(footer.into()),
                        440.0,
                        Message::CloseModal,
                    )
                }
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

    fn view_context_menu<'a>(
        &self,
        conn: &'a Connection,
        pos: iced::Point,
    ) -> Element<'a, Message> {
        let menu_item = |kind: IconKind, label: &'static str, action: ContextMenuAction| {
            button(
                row![icon(kind, 14.0), text(label).size(13)]
                    .spacing(8)
                    .align_y(Vertical::Center),
            )
            .on_press(Message::ContextMenu(action))
            .padding([7, 10])
            .width(Length::Fill)
            .style(theme::ghost_button)
        };

        let mut items = column![
            menu_item(
                IconKind::Play,
                "Connect",
                ContextMenuAction::Connect(conn.id.clone()),
            ),
            menu_item(
                IconKind::Pin,
                if conn.pinned { "Unpin" } else { "Pin" },
                ContextMenuAction::TogglePin(conn.id.clone()),
            ),
        ]
        .spacing(2);

        if !conn.mac_address.trim().is_empty() {
            items = items.push(menu_item(
                IconKind::Power,
                "Wake-on-LAN",
                ContextMenuAction::WakeOnLan(conn.id.clone()),
            ));
        }

        if !conn.host.trim().is_empty() {
            items = items.push(menu_item(
                IconKind::Copy,
                "Copy Host",
                ContextMenuAction::CopyHost(conn.id.clone()),
            ));
        }

        items = items
            .push(menu_item(
                IconKind::Plus,
                "Duplicate",
                ContextMenuAction::Duplicate(conn.id.clone()),
            ))
            .push(rule::horizontal(1))
            .push(
                button(
                    row![icon(IconKind::Trash, 14.0), text("Delete").size(13)]
                        .spacing(8)
                        .align_y(Vertical::Center),
                )
                .on_press(Message::ContextMenu(ContextMenuAction::Delete(
                    conn.id.clone(),
                )))
                .padding([7, 10])
                .width(Length::Fill)
                .style(theme::window_close_button),
            );

        let card = iced::widget::opaque(
            container(items)
                .width(Length::Fixed(184.0))
                .padding(6)
                .style(theme::context_menu_container),
        );

        let left = pos.x.clamp(8.0, (self.window_size.width - 196.0).max(8.0));
        let top = pos
            .y
            .clamp(44.0, (self.window_size.height - 240.0).max(44.0));

        let dismiss = mouse_area(
            container(space().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::ContextMenu(ContextMenuAction::Close))
        .on_right_press(Message::ContextMenu(ContextMenuAction::Close));

        let positioned = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top,
                left,
                right: 0.0,
                bottom: 0.0,
            });

        stack![dismiss, positioned]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_welcome(&self) -> Element<'_, Message> {
        let body = column![
            app_logo(76.0),
            text(if self.connections.is_empty() {
                "Your first connection"
            } else {
                "Choose a connection"
            })
            .size(24)
            .font(theme::SEMIBOLD),
            text(if self.connections.is_empty() {
                "Save a profile for later or connect once with an address."
            } else {
                "Select a saved profile or double-click it to connect."
            })
            .size(14)
            .style(theme::muted_text),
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
                    row![icon(IconKind::Bolt, 14.0), text("Quick Connect").size(13)]
                        .spacing(6)
                        .align_y(Vertical::Center)
                )
                .on_press(Message::OpenModal(ModalKind::QuickConnect))
                .padding([9, 16])
                .style(theme::secondary_button),
            ]
            .spacing(10),
            row![
                labeled_tool(
                    IconKind::Import,
                    "Import profiles",
                    "Ctrl+I",
                    ModalKind::Import
                ),
                labeled_tool(
                    IconKind::Radar,
                    "Discover devices",
                    "Ctrl+D",
                    ModalKind::Discovery
                ),
            ]
            .spacing(6),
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

fn labeled_tool(
    kind: IconKind,
    label: &'static str,
    shortcut: &'static str,
    modal: ModalKind,
) -> Element<'static, Message> {
    tooltip(
        button(
            row![
                accent_icon(kind, 16.0),
                text(label).font(theme::SEMIBOLD).size(13)
            ]
            .align_y(Vertical::Center)
            .spacing(7),
        )
        .on_press(Message::OpenModal(modal))
        .style(theme::ghost_button)
        .padding([8, 10]),
        text(shortcut).size(12),
        tooltip::Position::Bottom,
    )
    .padding(6)
    .gap(4)
    .style(theme::surface_card_container)
    .into()
}

fn update_keyring_password(id: String, password: String) -> Task<Message> {
    Task::perform(
        async move {
            if password.is_empty() {
                secrets::delete_password(&id).await
            } else {
                secrets::set_password(&id, &password).await
            }
            .map_err(|err| format!("{err:#}"))
        },
        Message::PasswordSaved,
    )
}

fn map_shortcut(key: &Key, modifiers: Modifiers, captured: bool) -> Option<ShortcutAction> {
    if matches!(key, Key::Named(Named::Tab)) && !modifiers.control() && !modifiers.alt() {
        return Some(if modifiers.shift() {
            ShortcutAction::FocusPrevious
        } else {
            ShortcutAction::FocusNext
        });
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_shortcuts_respect_text_input_and_modifiers() {
        let k = Key::Character("k".into());
        assert_eq!(
            map_shortcut(&k, Modifiers::CTRL, true),
            Some(ShortcutAction::QuickConnect)
        );
        assert_eq!(
            map_shortcut(&k, Modifiers::CTRL | Modifiers::ALT, false),
            None
        );
        assert_eq!(
            map_shortcut(&Key::Named(Named::Tab), Modifiers::SHIFT, true),
            Some(ShortcutAction::FocusPrevious)
        );
        for key in [Named::Enter, Named::Delete, Named::ArrowDown] {
            assert_eq!(
                map_shortcut(&Key::Named(key), Modifiers::empty(), true),
                None
            );
        }
    }

    #[test]
    fn old_probe_result_cannot_replace_status_after_host_change() {
        let mut conn = Connection::new_with_protocol(Protocol::Ssh);
        conn.host = "old.example.test".into();
        let old = ProbeTarget::new(&conn);
        conn.host = "new.example.test".into();
        let current = ProbeTarget::new(&conn);
        let mut app = VerApp::new(vec![conn.clone()], AppConfig::default());
        let _ = app.update(Message::ProbeUpdate(
            current,
            HostStatus::Online { latency_ms: 10 },
        ));
        let _ = app.update(Message::ProbeUpdate(
            old,
            HostStatus::Offline {
                reason: "Timeout".into(),
            },
        ));
        assert!(app.host_statuses[&conn.id].is_online());
    }
}
