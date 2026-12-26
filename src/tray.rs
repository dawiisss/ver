use std::io::Cursor;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::models::{pinned_connections, recent_connections, AppConfig, Connection};

const UNREGISTERED: u8 = 0;
const AVAILABLE: u8 = 1;
#[cfg(unix)]
const OFFLINE: u8 = 2;
static TRAY_STATUS: AtomicU8 = AtomicU8::new(UNREGISTERED);

/// Decode an embedded PNG into `(width, height, rgba8_bytes)`.
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn decode_rgba_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in raw.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in raw.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return None,
    };
    Some((info.width, info.height, rgba))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayMessage {
    Show,
    Connect(String),
    Unavailable,
    Quit,
}

/// A connection that can be launched from the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayConnection {
    pub id: String,
    pub name: String,
}

impl From<&Connection> for TrayConnection {
    fn from(conn: &Connection) -> Self {
        Self {
            id: conn.id.clone(),
            name: conn.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchEntries {
    pub pinned: Vec<TrayConnection>,
    pub recent: Vec<TrayConnection>,
}

impl LaunchEntries {
    pub fn new(config: &AppConfig, connections: &[Connection]) -> Self {
        Self {
            pinned: pinned_connections(connections)
                .into_iter()
                .map(TrayConnection::from)
                .collect(),
            recent: recent_connections(config, connections)
                .into_iter()
                .map(TrayConnection::from)
                .collect(),
        }
    }
}

/// Escape a name for menus that treat `_` as a mnemonic marker.
pub fn menu_label(name: &str) -> String {
    name.replace('_', "__")
}

/// Whether a tray icon was registered, so a hidden window can be reopened from it.
pub fn is_available() -> bool {
    TRAY_STATUS.load(Ordering::Acquire) == AVAILABLE
}

#[cfg(unix)]
mod unix_tray {
    use super::*;
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::{StandardItem, SubMenu};
    use ksni::{Icon, MenuItem, Tray};
    use std::sync::{mpsc, OnceLock};
    use std::time::Duration;

    static TRAY_ICON: OnceLock<Option<Icon>> = OnceLock::new();
    static MENU_UPDATES: OnceLock<mpsc::Sender<LaunchEntries>> = OnceLock::new();

    #[allow(clippy::chunks_exact_to_as_chunks)]
    fn get_tray_icon() -> Option<Icon> {
        TRAY_ICON
            .get_or_init(|| {
                let bytes = include_bytes!("../data/tray_icon.png");
                let (width, height, mut data) = decode_rgba_png(bytes)?;

                if data.len() % 4 != 0 {
                    return None;
                }

                // ksni expects ARGB32 (network byte order), whereas PNG decoded to RGBA.
                for pixel in data.chunks_exact_mut(4) {
                    pixel.rotate_right(1);
                }

                Some(Icon {
                    width: width as i32,
                    height: height as i32,
                    data,
                })
            })
            .clone()
    }

    pub fn spawn_tray(
        config: &AppConfig,
        connections: &[Connection],
    ) -> Option<async_channel::Receiver<TrayMessage>> {
        let (tx, rx) = async_channel::unbounded::<TrayMessage>();
        let tray = VerTray {
            tx: tx.clone(),
            entries: LaunchEntries::new(config, connections),
        };
        match tray.spawn() {
            Ok(handle) => {
                attach_handle(handle, tx);
                Some(rx)
            }
            Err(err) => {
                eprintln!(
                    "Warning: StatusNotifierItem system tray unavailable: {}",
                    err
                );
                None
            }
        }
    }

    /// Apply menu updates on a worker thread, because `Handle::update` waits for the tray service.
    pub fn attach_handle(handle: Handle<VerTray>, messages: async_channel::Sender<TrayMessage>) {
        let (tx, rx) = mpsc::channel::<LaunchEntries>();
        let _ = TRAY_STATUS.compare_exchange(
            UNREGISTERED,
            AVAILABLE,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        std::thread::spawn(move || {
            loop {
                match rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(mut entries) => {
                        while let Ok(newer) = rx.try_recv() {
                            entries = newer;
                        }
                        if handle.update(|tray| tray.entries = entries).is_none() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) if !handle.is_closed() => continue,
                    Err(_) => break,
                }
            }
            mark_unavailable(&messages);
        });
        let _ = MENU_UPDATES.set(tx);
    }

    fn mark_unavailable(messages: &async_channel::Sender<TrayMessage>) {
        if TRAY_STATUS.swap(OFFLINE, Ordering::AcqRel) == AVAILABLE {
            let _ = messages.try_send(TrayMessage::Unavailable);
        }
    }

    pub fn update_launch_menu(config: &AppConfig, connections: &[Connection]) {
        if let Some(tx) = MENU_UPDATES.get() {
            let _ = tx.send(LaunchEntries::new(config, connections));
        }
    }

    fn connect_item(entry: &TrayConnection) -> MenuItem<VerTray> {
        let id = entry.id.clone();
        StandardItem {
            label: menu_label(&entry.name),
            activate: Box::new(move |this: &mut VerTray| {
                let _ = this.tx.try_send(TrayMessage::Connect(id.clone()));
            }),
            ..Default::default()
        }
        .into()
    }

    pub struct VerTray {
        pub tx: async_channel::Sender<TrayMessage>,
        pub entries: LaunchEntries,
    }

    impl Tray for VerTray {
        fn watcher_online(&self) {
            TRAY_STATUS.store(AVAILABLE, Ordering::Release);
        }

        fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
            mark_unavailable(&self.tx);
            true
        }

        fn id(&self) -> String {
            "io.github.dawiisss.ver".into()
        }

        fn icon_name(&self) -> String {
            "io.github.dawiisss.ver".into()
        }

        fn icon_theme_path(&self) -> String {
            dirs::data_dir()
                .map(|d| d.join("icons").to_string_lossy().to_string())
                .unwrap_or_default()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            get_tray_icon().into_iter().collect()
        }

        fn title(&self) -> String {
            "VER Connection Manager".into()
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.try_send(TrayMessage::Show);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let mut items: Vec<MenuItem<Self>> = vec![StandardItem {
                label: "Show".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.try_send(TrayMessage::Show);
                }),
                ..Default::default()
            }
            .into()];

            if !self.entries.pinned.is_empty() {
                items.push(MenuItem::Separator);
                items.extend(self.entries.pinned.iter().map(connect_item));
            }
            if !self.entries.recent.is_empty() {
                items.push(MenuItem::Separator);
                items.push(
                    SubMenu {
                        label: "Recent".into(),
                        submenu: self.entries.recent.iter().map(connect_item).collect(),
                        ..Default::default()
                    }
                    .into(),
                );
            }

            items.push(MenuItem::Separator);
            items.push(
                StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.try_send(TrayMessage::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items
        }
    }
}

#[cfg(windows)]
mod windows_tray {
    use super::*;
    use std::cell::RefCell;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    const ID_SHOW: &str = "ver:show";
    const ID_QUIT: &str = "ver:quit";
    const ID_CONN_PREFIX: &str = "ver:conn:";

    thread_local! {
        static TRAY_HANDLE: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    }

    fn build_menu(entries: &LaunchEntries) -> Menu {
        let menu = Menu::new();
        let _ = menu.append(&MenuItem::with_id(ID_SHOW, "Show VER", true, None));

        if !entries.pinned.is_empty() {
            let _ = menu.append(&PredefinedMenuItem::separator());
            for item in &entries.pinned {
                let id = format!("{}{}", ID_CONN_PREFIX, item.id);
                let _ = menu.append(&MenuItem::with_id(id, &item.name, true, None));
            }
        }

        if !entries.recent.is_empty() {
            let _ = menu.append(&PredefinedMenuItem::separator());
            let recent = Submenu::new("Recent", true);
            for item in &entries.recent {
                let id = format!("{}{}", ID_CONN_PREFIX, item.id);
                let _ = recent.append(&MenuItem::with_id(id, &item.name, true, None));
            }
            let _ = menu.append(&recent);
        }

        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&MenuItem::with_id(ID_QUIT, "Quit", true, None));
        menu
    }

    pub fn spawn_tray(
        config: &AppConfig,
        connections: &[Connection],
    ) -> Option<async_channel::Receiver<TrayMessage>> {
        let (tx, rx) = async_channel::unbounded::<TrayMessage>();

        let tx_click = tx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                let _ = tx_click.try_send(TrayMessage::Show);
            }
        }));

        let tx_menu = tx.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let id = event.id.0.as_str();
            if id == ID_SHOW {
                let _ = tx_menu.try_send(TrayMessage::Show);
            } else if id == ID_QUIT {
                let _ = tx_menu.try_send(TrayMessage::Quit);
            } else if let Some(conn_id) = id.strip_prefix(ID_CONN_PREFIX) {
                let _ = tx_menu.try_send(TrayMessage::Connect(conn_id.to_string()));
            }
        }));

        let entries = LaunchEntries::new(config, connections);
        let menu = build_menu(&entries);
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("VER Connection Manager");

        if let Some((w, h, rgba)) = decode_rgba_png(include_bytes!("../data/tray_icon.png")) {
            if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
                builder = builder.with_icon(icon);
            }
        }

        match builder.build() {
            Ok(tray) => {
                TRAY_HANDLE.with(|slot| *slot.borrow_mut() = Some(tray));
                TRAY_STATUS.store(AVAILABLE, Ordering::Release);
                Some(rx)
            }
            Err(err) => {
                eprintln!("Warning: Windows system tray unavailable: {}", err);
                None
            }
        }
    }

    pub fn update_launch_menu(config: &AppConfig, connections: &[Connection]) {
        let entries = LaunchEntries::new(config, connections);
        let menu = build_menu(&entries);
        TRAY_HANDLE.with(|slot| {
            if let Some(tray) = slot.borrow().as_ref() {
                tray.set_menu(Some(Box::new(menu)));
            }
        });
    }
}

#[cfg(unix)]
pub use unix_tray::{attach_handle, spawn_tray, update_launch_menu, VerTray};

#[cfg(windows)]
pub use windows_tray::{spawn_tray, update_launch_menu};

#[cfg(not(any(unix, windows)))]
pub fn spawn_tray(
    _config: &AppConfig,
    _connections: &[Connection],
) -> Option<async_channel::Receiver<TrayMessage>> {
    None
}

#[cfg(not(any(unix, windows)))]
pub fn update_launch_menu(_config: &AppConfig, _connections: &[Connection]) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str) -> TrayConnection {
        TrayConnection {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn menu_labels_keep_underscores_visible() {
        assert_eq!(menu_label("db_prod_1"), "db__prod__1");
    }

    #[test]
    fn launch_entries_follow_pins_and_history() {
        let connections = vec![
            Connection {
                id: "a".into(),
                name: "A".into(),
                pinned: true,
                ..Default::default()
            },
            Connection {
                id: "b".into(),
                name: "B".into(),
                ..Default::default()
            },
        ];
        let mut config = AppConfig::default();
        config.record_recent("b");
        let entries = LaunchEntries::new(&config, &connections);
        assert_eq!(entries.pinned, [entry("a", "A")]);
        assert_eq!(entries.recent, [entry("b", "B")]);
    }

    #[cfg(unix)]
    mod unix_tests {
        use super::*;
        use ksni::{MenuItem, Tray};

        fn labels(items: &[MenuItem<VerTray>]) -> Vec<String> {
            items
                .iter()
                .map(|item| match item {
                    MenuItem::Standard(item) => item.label.clone(),
                    MenuItem::SubMenu(menu) => format!("{} >", menu.label),
                    MenuItem::Separator => "--".into(),
                    _ => "?".into(),
                })
                .collect()
        }

        #[test]
        fn menu_without_entries_has_only_show_and_quit() {
            let (tx, _rx) = async_channel::unbounded();
            let tray = VerTray {
                tx,
                entries: LaunchEntries::default(),
            };
            assert_eq!(labels(&tray.menu()), ["Show", "--", "Quit"]);
        }

        #[test]
        fn watcher_loss_disables_close_to_tray_and_requests_window_restore() {
            let (tx, rx) = async_channel::unbounded();
            let tray = VerTray {
                tx,
                entries: LaunchEntries::default(),
            };

            tray.watcher_online();
            assert!(is_available());
            assert!(tray.watcher_offline(ksni::OfflineReason::No));
            assert!(!is_available());
            assert_eq!(rx.try_recv().unwrap(), TrayMessage::Unavailable);
            TRAY_STATUS.store(UNREGISTERED, Ordering::Release);
        }

        #[test]
        fn menu_lists_pinned_inline_and_recent_in_submenu() {
            let (tx, rx) = async_channel::unbounded();
            let mut tray = VerTray {
                tx,
                entries: LaunchEntries {
                    pinned: vec![entry("p1", "web_01")],
                    recent: vec![entry("r1", "Router")],
                },
            };
            let mut menu = tray.menu();
            assert_eq!(
                labels(&menu),
                ["Show", "--", "web__01", "--", "Recent >", "--", "Quit"]
            );

            let MenuItem::Standard(pinned) = menu.remove(2) else {
                panic!("pinned entry should be a standard item")
            };
            (pinned.activate)(&mut tray);
            assert_eq!(rx.try_recv(), Ok(TrayMessage::Connect("p1".into())));

            let MenuItem::SubMenu(recent) = menu.remove(3) else {
                panic!("recent entries should be a submenu")
            };
            assert_eq!(labels(&recent.submenu), ["Router"]);
        }
    }
}
