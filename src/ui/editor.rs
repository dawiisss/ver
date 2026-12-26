use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input, tooltip};
use iced::{Element, Length, Padding, Theme};
use iced_aw::{TabLabel, Tabs};

use crate::models::{
    Connection, Protocol, RdpCertHandling, RdpColorDepth, RdpNetworkProfile, RdpSecurityProtocol,
    SshForward, VncColorLevel, VncEncodingOption,
};
use crate::ui::components::{
    combo_row, entry_row, file_picker_row, info_banner, number_row_u16, number_row_u8,
    password_row, protocol_pill, settings_card, switch_row,
};
use crate::ui::icons::{colored_icon, icon, IconKind};
use crate::ui::theme::{self, VerColors};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorTab {
    #[default]
    General,
    Protocol,
    Tunnel,
}

/// Editable connection form state with dirty tracking and validation.
#[derive(Debug, Clone)]
pub struct ConnectionEditor {
    pub connection: Connection,
    pub password: String,
    pub password_loaded: bool,
    pub show_password: bool,
    pub is_dirty: bool,
    pub active_tab: EditorTab,
    pub new_forward_spec: String,
    pub validation_error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum EditorMessage {
    TabSelected(EditorTab),
    NameChanged(String),
    ProtocolChanged(Protocol),
    HostChanged(String),
    PortChanged(u16),
    UsernameChanged(String),
    PasswordChanged(String),
    ToggleShowPassword,
    GroupChanged(String),
    MacChanged(String),
    PinnedToggled(bool),
    // RDP / XRDP
    RdpDomainChanged(String),
    RdpGatewayChanged(String),
    RdpSharedFolderChanged(String),
    BrowseRdpSharedFolder,
    RdpDynamicResolutionToggled(bool),
    RdpCustomResolutionChanged(String),
    RdpColorDepthChanged(RdpColorDepth),
    RdpSecurityChanged(RdpSecurityProtocol),
    RdpCertHandlingChanged(RdpCertHandling),
    RdpNetworkProfileChanged(RdpNetworkProfile),
    RdpMultimonToggled(bool),
    RdpFullscreenToggled(bool),
    RdpAudioToggled(bool),
    RdpMicrophoneToggled(bool),
    RdpClipboardToggled(bool),
    RdpUsbRedirectToggled(bool),
    RdpDisableWallpaperToggled(bool),
    RdpDisableThemesToggled(bool),
    RdpDisableAnimationsToggled(bool),
    RdpGlyphCacheToggled(bool),
    RdpSmoothFontsToggled(bool),
    RdpDesktopCompositionToggled(bool),
    RdpHwAccelToggled(bool),
    // VNC
    VncViewOnlyToggled(bool),
    VncSharedToggled(bool),
    VncFullscreenToggled(bool),
    VncClipboardToggled(bool),
    VncColorLevelChanged(VncColorLevel),
    VncEncodingChanged(VncEncodingOption),
    VncCompressLevelChanged(u8),
    VncQualityLevelChanged(u8),
    // SPICE
    SpiceFullscreenToggled(bool),
    SpiceUsbRedirectToggled(bool),
    SpiceScaleToWindowToggled(bool),
    // SSH
    SshIdentityFileChanged(String),
    BrowseSshIdentityFile,
    SshJumpHostChanged(String),
    NewForwardSpecChanged(String),
    AddSshForward,
    RemoveSshForward(usize),
    // SSH Tunnel (for RDP/XRDP/VNC/SPICE)
    SshTunnelHostChanged(String),
    SshTunnelIdentityFileChanged(String),
    BrowseSshTunnelIdentityFile,
    // Actions
    Save,
    Connect,
    ViewSession,
    Duplicate,
    DeleteRequested,
    WakeOnLan,
}

impl ConnectionEditor {
    pub fn new(connection: Connection, password: String) -> Self {
        Self {
            connection,
            password,
            password_loaded: true,
            show_password: false,
            is_dirty: false,
            active_tab: EditorTab::General,
            new_forward_spec: String::new(),
            validation_error: None,
        }
    }

    pub fn update_name(&mut self, name: &str) {
        self.connection.name = name.to_string();
        self.is_dirty = true;
    }

    pub fn update_host(&mut self, host: &str) {
        self.connection.host = host.to_string();
        self.is_dirty = true;
    }

    pub fn update_port(&mut self, port: u16) {
        self.connection.port = port;
        self.is_dirty = true;
    }

    pub fn update_password(&mut self, password: &str) {
        self.password = password.to_string();
        self.is_dirty = true;
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.connection.name.trim().is_empty() {
            return Err("Connection name cannot be empty".to_string());
        }
        if self.connection.host.trim().is_empty() {
            return Err("Host cannot be empty".to_string());
        }
        self.connection.validate()
    }

    pub fn apply(&mut self, msg: EditorMessage) {
        self.validation_error = None;
        match msg {
            EditorMessage::TabSelected(tab) => {
                self.active_tab = tab;
                return;
            }
            EditorMessage::ToggleShowPassword => {
                self.show_password = !self.show_password;
                return;
            }
            EditorMessage::NameChanged(v) => self.connection.name = v,
            EditorMessage::ProtocolChanged(proto) => {
                let prev_default = self.connection.protocol.default_port();
                self.connection.protocol = proto;
                if self.connection.port == 0 || self.connection.port == prev_default {
                    self.connection.port = proto.default_port();
                }
                if proto == Protocol::Ssh && self.active_tab == EditorTab::Tunnel {
                    self.active_tab = EditorTab::Protocol;
                }
            }
            EditorMessage::HostChanged(v) => self.connection.host = v,
            EditorMessage::PortChanged(v) => self.connection.port = v,
            EditorMessage::UsernameChanged(v) => self.connection.username = v,
            EditorMessage::PasswordChanged(v) => self.password = v,
            EditorMessage::GroupChanged(v) => self.connection.group = v,
            EditorMessage::MacChanged(v) => self.connection.mac_address = v,
            EditorMessage::PinnedToggled(v) => self.connection.pinned = v,
            // RDP
            EditorMessage::RdpDomainChanged(v) => self.connection.advanced_settings.rdp_domain = v,
            EditorMessage::RdpGatewayChanged(v) => {
                self.connection.advanced_settings.rdp_gateway = v
            }
            EditorMessage::RdpSharedFolderChanged(v) => {
                self.connection.advanced_settings.rdp_shared_folder = v
            }
            EditorMessage::RdpDynamicResolutionToggled(v) => {
                self.connection.advanced_settings.rdp_dynamic_resolution = v
            }
            EditorMessage::RdpCustomResolutionChanged(v) => {
                self.connection.advanced_settings.rdp_custom_resolution = v
            }
            EditorMessage::RdpColorDepthChanged(v) => {
                self.connection.advanced_settings.rdp_color_depth = v
            }
            EditorMessage::RdpSecurityChanged(v) => {
                self.connection.advanced_settings.rdp_security = v
            }
            EditorMessage::RdpCertHandlingChanged(v) => {
                self.connection.advanced_settings.rdp_cert_handling = v
            }
            EditorMessage::RdpNetworkProfileChanged(v) => {
                self.connection.advanced_settings.rdp_network_profile = v
            }
            EditorMessage::RdpMultimonToggled(v) => {
                self.connection.advanced_settings.rdp_multimon = v
            }
            EditorMessage::RdpFullscreenToggled(v) => {
                self.connection.advanced_settings.rdp_fullscreen = v
            }
            EditorMessage::RdpAudioToggled(v) => self.connection.advanced_settings.rdp_audio = v,
            EditorMessage::RdpMicrophoneToggled(v) => {
                self.connection.advanced_settings.rdp_microphone = v
            }
            EditorMessage::RdpClipboardToggled(v) => {
                self.connection.advanced_settings.clipboard_sharing = v
            }
            EditorMessage::RdpUsbRedirectToggled(v) => {
                self.connection.advanced_settings.rdp_usb_redirect = v
            }
            EditorMessage::RdpDisableWallpaperToggled(v) => {
                self.connection.advanced_settings.rdp_disable_wallpaper = v
            }
            EditorMessage::RdpDisableThemesToggled(v) => {
                self.connection.advanced_settings.rdp_disable_themes = v
            }
            EditorMessage::RdpDisableAnimationsToggled(v) => {
                self.connection.advanced_settings.rdp_disable_animations = v
            }
            EditorMessage::RdpGlyphCacheToggled(v) => {
                self.connection.advanced_settings.rdp_glyph_cache = v
            }
            EditorMessage::RdpSmoothFontsToggled(v) => {
                self.connection.advanced_settings.rdp_smooth_fonts = v
            }
            EditorMessage::RdpDesktopCompositionToggled(v) => {
                self.connection.advanced_settings.rdp_desktop_composition = v
            }
            EditorMessage::RdpHwAccelToggled(v) => {
                self.connection.advanced_settings.rdp_hw_accel = v
            }
            // VNC
            EditorMessage::VncViewOnlyToggled(v) => {
                self.connection.advanced_settings.vnc_viewonly = v
            }
            EditorMessage::VncSharedToggled(v) => self.connection.advanced_settings.vnc_shared = v,
            EditorMessage::VncFullscreenToggled(v) => {
                self.connection.advanced_settings.vnc_fullscreen = v
            }
            EditorMessage::VncClipboardToggled(v) => {
                self.connection.advanced_settings.vnc_clipboard = v
            }
            EditorMessage::VncColorLevelChanged(v) => {
                self.connection.advanced_settings.vnc_color_level = v
            }
            EditorMessage::VncEncodingChanged(v) => {
                self.connection.advanced_settings.vnc_encoding = v
            }
            EditorMessage::VncCompressLevelChanged(v) => {
                self.connection.advanced_settings.vnc_compress_level = v
            }
            EditorMessage::VncQualityLevelChanged(v) => {
                self.connection.advanced_settings.vnc_quality_level = v
            }
            // SPICE
            EditorMessage::SpiceFullscreenToggled(v) => {
                self.connection.advanced_settings.spice_fullscreen = v
            }
            EditorMessage::SpiceUsbRedirectToggled(v) => {
                self.connection.advanced_settings.spice_usb_redirect = v
            }
            EditorMessage::SpiceScaleToWindowToggled(v) => {
                self.connection.advanced_settings.spice_scale_to_window = v
            }
            // SSH
            EditorMessage::SshIdentityFileChanged(v) => {
                self.connection.advanced_settings.ssh_identity_file = v
            }
            EditorMessage::SshJumpHostChanged(v) => {
                self.connection.advanced_settings.ssh_jump_host = v
            }
            EditorMessage::NewForwardSpecChanged(v) => {
                self.new_forward_spec = v;
                return;
            }
            EditorMessage::AddSshForward => match SshForward::parse(&self.new_forward_spec) {
                Ok(fwd) => {
                    self.connection.advanced_settings.ssh_forwards.push(fwd);
                    self.new_forward_spec.clear();
                }
                Err(err) => {
                    self.validation_error = Some(err);
                    return;
                }
            },
            EditorMessage::RemoveSshForward(idx) => {
                if idx < self.connection.advanced_settings.ssh_forwards.len() {
                    self.connection.advanced_settings.ssh_forwards.remove(idx);
                }
            }
            // SSH Tunnel
            EditorMessage::SshTunnelHostChanged(v) => {
                self.connection.advanced_settings.ssh_tunnel_host = v
            }
            EditorMessage::SshTunnelIdentityFileChanged(v) => {
                self.connection.advanced_settings.ssh_tunnel_identity_file = v
            }
            // External actions handled by VerApp
            EditorMessage::BrowseRdpSharedFolder
            | EditorMessage::BrowseSshIdentityFile
            | EditorMessage::BrowseSshTunnelIdentityFile
            | EditorMessage::Save
            | EditorMessage::Connect
            | EditorMessage::ViewSession
            | EditorMessage::Duplicate
            | EditorMessage::DeleteRequested
            | EditorMessage::WakeOnLan => return,
        }
        self.is_dirty = true;
    }

    pub fn view(
        &self,
        is_active_session: bool,
        is_pending_tunnel: bool,
    ) -> Element<'_, EditorMessage> {
        let title_text = if self.connection.name.trim().is_empty() {
            "New Connection"
        } else {
            self.connection.name.as_str()
        };

        let primary_action = if is_active_session {
            button(
                row![
                    colored_icon(IconKind::Play, 14.0, iced::Color::WHITE),
                    text("View Active Session").size(13)
                ]
                .spacing(6)
                .align_y(Vertical::Center),
            )
            .on_press(EditorMessage::ViewSession)
            .padding([8, 14])
            .style(theme::primary_button)
        } else if is_pending_tunnel {
            button(text("Opening Tunnel…").size(13))
                .padding([8, 14])
                .style(theme::secondary_button)
        } else {
            button(
                row![
                    colored_icon(IconKind::Play, 14.0, iced::Color::WHITE),
                    text("Connect").size(13)
                ]
                .spacing(6)
                .align_y(Vertical::Center),
            )
            .on_press(EditorMessage::Connect)
            .padding([8, 14])
            .style(theme::primary_button)
        };

        let save_label = if self.is_dirty { "Save *" } else { "Save" };
        let save_btn = tooltip(
            button(
                row![icon(IconKind::Check, 14.0), text(save_label).size(13)]
                    .spacing(5)
                    .align_y(Vertical::Center),
            )
            .on_press(EditorMessage::Save)
            .padding([8, 14])
            .style(if self.is_dirty {
                theme::dirty_save_button
            } else {
                theme::secondary_button
            }),
            text("Save changes (Ctrl+S)").size(12),
            tooltip::Position::Bottom,
        )
        .gap(4)
        .padding(6)
        .style(theme::surface_card_container);

        let dup_btn = tooltip(
            button(icon(IconKind::Copy, 15.0))
                .on_press(EditorMessage::Duplicate)
                .padding([8, 10])
                .style(theme::secondary_button),
            text("Duplicate Connection").size(12),
            tooltip::Position::Bottom,
        )
        .gap(4)
        .padding(6)
        .style(theme::surface_card_container);

        let mut header_actions = row![primary_action, save_btn, dup_btn]
            .spacing(8)
            .align_y(Vertical::Center);

        if !self.connection.mac_address.trim().is_empty() {
            header_actions = header_actions.push(
                tooltip(
                    button(
                        row![icon(IconKind::Power, 14.0), text("Wake").size(12)]
                            .spacing(5)
                            .align_y(Vertical::Center),
                    )
                    .on_press(EditorMessage::WakeOnLan)
                    .padding([8, 10])
                    .style(theme::secondary_button),
                    text("Send Wake-on-LAN Magic Packet").size(12),
                    tooltip::Position::Bottom,
                )
                .gap(4)
                .padding(6)
                .style(theme::surface_card_container),
            );
        }

        header_actions = header_actions.push(
            tooltip(
                button(colored_icon(IconKind::Trash, 15.0, iced::Color::WHITE))
                    .on_press(EditorMessage::DeleteRequested)
                    .padding([8, 10])
                    .style(theme::danger_button),
                text("Delete Connection (Del)").size(12),
                tooltip::Position::Bottom,
            )
            .gap(4)
            .padding(6)
            .style(theme::surface_card_container),
        );

        let header = row![
            column![
                row![
                    icon(IconKind::for_protocol(self.connection.protocol), 20.0),
                    text(title_text).size(20),
                    protocol_pill(self.connection.protocol.as_str()),
                ]
                .spacing(10)
                .align_y(Vertical::Center),
                text(if self.connection.host.is_empty() {
                    "Configure host, credentials, and protocol options".to_string()
                } else {
                    format!(
                        "{}:{}",
                        self.connection.host,
                        self.connection.resolve_port()
                    )
                })
                .size(12)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
            ]
            .spacing(3),
            space::horizontal(),
            header_actions,
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill);

        let general_body = self.view_general_tab();
        let protocol_body = self.view_protocol_tab();

        let mut tabs = Tabs::new(EditorMessage::TabSelected)
            .push(
                EditorTab::General,
                TabLabel::Text("General".into()),
                general_body,
            )
            .push(
                EditorTab::Protocol,
                TabLabel::Text(format!("{} Options", self.connection.protocol.as_str())),
                protocol_body,
            );

        if self.connection.protocol != Protocol::Ssh {
            tabs = tabs.push(
                EditorTab::Tunnel,
                TabLabel::Text("SSH Tunnel".into()),
                self.view_tunnel_tab(),
            );
        }

        let tabs = tabs
            .set_active_tab(&self.active_tab)
            .tab_bar_style(theme::tab_bar_style)
            .text_size(13.0)
            .tab_label_padding(Padding::from([8, 14]))
            .width(Length::Fill)
            .height(Length::Fill);

        let mut content = column![header]
            .spacing(14)
            .width(Length::Fill)
            .height(Length::Fill);
        if let Some(err) = &self.validation_error {
            content = content.push(info_banner(err, true, None));
        }
        content = content.push(tabs);

        container(content)
            .max_width(820)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([18, 24])
            .into()
    }

    fn view_general_tab(&self) -> Element<'_, EditorMessage> {
        let conn = &self.connection;
        let basic_card = settings_card(
            "Connection Details",
            None,
            vec![
                entry_row(
                    "Name",
                    None,
                    "e.g. Production Bastion",
                    &conn.name,
                    EditorMessage::NameChanged,
                ),
                combo_row(
                    "Protocol",
                    None,
                    Protocol::ALL,
                    Some(conn.protocol),
                    EditorMessage::ProtocolChanged,
                ),
                entry_row(
                    "Host",
                    Some("Hostname, IPv4, or IPv6 address"),
                    "192.168.1.10",
                    &conn.host,
                    EditorMessage::HostChanged,
                ),
                number_row_u16(
                    "Port",
                    Some("TCP port (1–65535)"),
                    conn.resolve_port(),
                    1..=65535,
                    EditorMessage::PortChanged,
                ),
            ],
        );

        let auth_rows = if conn.protocol == Protocol::Ssh {
            vec![entry_row(
                "Username",
                Some("Leave empty to use your local user or ~/.ssh/config"),
                "root",
                &conn.username,
                EditorMessage::UsernameChanged,
            )]
        } else {
            let user_hint = if matches!(conn.protocol, Protocol::Rdp | Protocol::Xrdp) {
                Some("For Windows Microsoft accounts, use MicrosoftAccount\\email@outlook.com")
            } else {
                None
            };
            vec![
                entry_row(
                    "Username",
                    user_hint,
                    "administrator",
                    &conn.username,
                    EditorMessage::UsernameChanged,
                ),
                password_row(
                    "Password",
                    Some(if self.password_loaded {
                        "Stored securely in system keyring"
                    } else {
                        "Loading password from keyring…"
                    }),
                    "••••••••",
                    &self.password,
                    self.show_password,
                    EditorMessage::PasswordChanged,
                    EditorMessage::ToggleShowPassword,
                ),
            ]
        };
        let auth_card = settings_card("Authentication", None, auth_rows);

        let org_card = settings_card(
            "Organization & Power",
            None,
            vec![
                entry_row(
                    "Group",
                    Some("Empty places connection in Ungrouped"),
                    "Production",
                    &conn.group,
                    EditorMessage::GroupChanged,
                ),
                switch_row(
                    "Pin to Top & Tray",
                    Some("Keep this connection pinned in the sidebar and system tray"),
                    conn.pinned,
                    EditorMessage::PinnedToggled,
                ),
                entry_row(
                    "MAC Address (Wake-on-LAN)",
                    Some("Optional — enables the Wake button (e.g. AA:BB:CC:DD:EE:FF)"),
                    "AA:BB:CC:DD:EE:FF",
                    &conn.mac_address,
                    EditorMessage::MacChanged,
                ),
            ],
        );

        scrollable(
            column![basic_card, auth_card, org_card]
                .spacing(14)
                .padding(Padding {
                    top: 12.0,
                    right: 4.0,
                    bottom: 24.0,
                    left: 4.0,
                }),
        )
        .height(Length::Fill)
        .into()
    }

    fn view_protocol_tab(&self) -> Element<'_, EditorMessage> {
        let adv = &self.connection.advanced_settings;
        let body: Element<'_, EditorMessage> = match self.connection.protocol {
            Protocol::Rdp | Protocol::Xrdp => {
                let auth_net = settings_card(
                    "RDP Session & Security",
                    None,
                    vec![
                        entry_row(
                            "Domain",
                            None,
                            "CORP",
                            &adv.rdp_domain,
                            EditorMessage::RdpDomainChanged,
                        ),
                        entry_row(
                            "RD Gateway",
                            Some("Optional hostname[:port]"),
                            "gateway.example.com:443",
                            &adv.rdp_gateway,
                            EditorMessage::RdpGatewayChanged,
                        ),
                        combo_row(
                            "Security Protocol",
                            None,
                            RdpSecurityProtocol::ALL,
                            Some(adv.rdp_security),
                            EditorMessage::RdpSecurityChanged,
                        ),
                        combo_row(
                            "Certificate Handling",
                            None,
                            RdpCertHandling::ALL,
                            Some(adv.rdp_cert_handling),
                            EditorMessage::RdpCertHandlingChanged,
                        ),
                        combo_row(
                            "Network Profile",
                            None,
                            RdpNetworkProfile::ALL,
                            Some(adv.rdp_network_profile),
                            EditorMessage::RdpNetworkProfileChanged,
                        ),
                    ],
                );

                let display = settings_card(
                    "Display & Redirection",
                    None,
                    vec![
                        combo_row(
                            "Color Depth / Codec",
                            None,
                            RdpColorDepth::ALL,
                            Some(adv.rdp_color_depth),
                            EditorMessage::RdpColorDepthChanged,
                        ),
                        switch_row(
                            "Dynamic Resolution",
                            Some("Resize remote desktop automatically with window"),
                            adv.rdp_dynamic_resolution,
                            EditorMessage::RdpDynamicResolutionToggled,
                        ),
                        entry_row(
                            "Custom Resolution",
                            Some("Optional WxH (e.g. 1920x1080)"),
                            "1920x1080",
                            &adv.rdp_custom_resolution,
                            EditorMessage::RdpCustomResolutionChanged,
                        ),
                        switch_row(
                            "Fullscreen",
                            None,
                            adv.rdp_fullscreen,
                            EditorMessage::RdpFullscreenToggled,
                        ),
                        switch_row(
                            "Multi-Monitor",
                            None,
                            adv.rdp_multimon,
                            EditorMessage::RdpMultimonToggled,
                        ),
                        switch_row(
                            "Clipboard Sharing",
                            None,
                            adv.clipboard_sharing,
                            EditorMessage::RdpClipboardToggled,
                        ),
                        switch_row(
                            "Audio Output",
                            None,
                            adv.rdp_audio,
                            EditorMessage::RdpAudioToggled,
                        ),
                        switch_row(
                            "Microphone Redirection",
                            None,
                            adv.rdp_microphone,
                            EditorMessage::RdpMicrophoneToggled,
                        ),
                        switch_row(
                            "USB Redirection",
                            None,
                            adv.rdp_usb_redirect,
                            EditorMessage::RdpUsbRedirectToggled,
                        ),
                        file_picker_row(
                            "Shared Folder",
                            Some("Local directory mounted into the RDP session"),
                            if cfg!(windows) {
                                r"C:\Users\you\share"
                            } else {
                                "/home/user/share"
                            },
                            &adv.rdp_shared_folder,
                            EditorMessage::RdpSharedFolderChanged,
                            EditorMessage::BrowseRdpSharedFolder,
                        ),
                    ],
                );

                let perf = settings_card(
                    "Performance & Visual Effects",
                    None,
                    vec![
                        switch_row(
                            "Disable Wallpaper",
                            None,
                            adv.rdp_disable_wallpaper,
                            EditorMessage::RdpDisableWallpaperToggled,
                        ),
                        switch_row(
                            "Disable Themes",
                            None,
                            adv.rdp_disable_themes,
                            EditorMessage::RdpDisableThemesToggled,
                        ),
                        switch_row(
                            "Disable Animations",
                            None,
                            adv.rdp_disable_animations,
                            EditorMessage::RdpDisableAnimationsToggled,
                        ),
                        switch_row(
                            "Glyph Cache",
                            None,
                            adv.rdp_glyph_cache,
                            EditorMessage::RdpGlyphCacheToggled,
                        ),
                        switch_row(
                            "Smooth Fonts (ClearType)",
                            None,
                            adv.rdp_smooth_fonts,
                            EditorMessage::RdpSmoothFontsToggled,
                        ),
                        switch_row(
                            "Desktop Composition",
                            None,
                            adv.rdp_desktop_composition,
                            EditorMessage::RdpDesktopCompositionToggled,
                        ),
                        switch_row(
                            "Hardware Acceleration (GFX)",
                            None,
                            adv.rdp_hw_accel,
                            EditorMessage::RdpHwAccelToggled,
                        ),
                    ],
                );

                column![auth_net, display, perf]
                    .spacing(14)
                    .padding(Padding {
                        top: 12.0,
                        right: 4.0,
                        bottom: 24.0,
                        left: 4.0,
                    })
                    .into()
            }
            Protocol::Vnc => {
                let vnc_card = settings_card(
                    "VNC Session Options",
                    None,
                    vec![
                        switch_row(
                            "Fullscreen",
                            None,
                            adv.vnc_fullscreen,
                            EditorMessage::VncFullscreenToggled,
                        ),
                        switch_row(
                            "View Only",
                            Some("Disable keyboard and mouse input to remote host"),
                            adv.vnc_viewonly,
                            EditorMessage::VncViewOnlyToggled,
                        ),
                        switch_row(
                            "Shared Session",
                            Some("Do not disconnect other connected VNC viewers"),
                            adv.vnc_shared,
                            EditorMessage::VncSharedToggled,
                        ),
                        switch_row(
                            "Clipboard Sharing",
                            None,
                            adv.vnc_clipboard,
                            EditorMessage::VncClipboardToggled,
                        ),
                        combo_row(
                            "Color Level",
                            None,
                            VncColorLevel::ALL,
                            Some(adv.vnc_color_level),
                            EditorMessage::VncColorLevelChanged,
                        ),
                        combo_row(
                            "Encoding",
                            None,
                            VncEncodingOption::ALL,
                            Some(adv.vnc_encoding),
                            EditorMessage::VncEncodingChanged,
                        ),
                        number_row_u8(
                            "Compression Level",
                            Some("0 = Auto, 1–9 = Force compression level"),
                            adv.vnc_compress_level,
                            0..=9,
                            EditorMessage::VncCompressLevelChanged,
                        ),
                        number_row_u8(
                            "JPEG Quality Level",
                            Some("0 = Auto, 1–9 = Force quality level"),
                            adv.vnc_quality_level,
                            0..=9,
                            EditorMessage::VncQualityLevelChanged,
                        ),
                    ],
                );
                column![vnc_card]
                    .spacing(14)
                    .padding(Padding {
                        top: 12.0,
                        right: 4.0,
                        bottom: 24.0,
                        left: 4.0,
                    })
                    .into()
            }
            Protocol::Spice => {
                let spice_card = settings_card(
                    "SPICE Session Options",
                    None,
                    vec![
                        switch_row(
                            "Fullscreen",
                            None,
                            adv.spice_fullscreen,
                            EditorMessage::SpiceFullscreenToggled,
                        ),
                        switch_row(
                            "USB Redirection",
                            None,
                            adv.spice_usb_redirect,
                            EditorMessage::SpiceUsbRedirectToggled,
                        ),
                        switch_row(
                            "Scale Display to Window",
                            None,
                            adv.spice_scale_to_window,
                            EditorMessage::SpiceScaleToWindowToggled,
                        ),
                    ],
                );
                column![spice_card]
                    .spacing(14)
                    .padding(Padding {
                        top: 12.0,
                        right: 4.0,
                        bottom: 24.0,
                        left: 4.0,
                    })
                    .into()
            }
            Protocol::Ssh => {
                let ssh_card = settings_card(
                    "SSH Authentication & Jump Hosts",
                    None,
                    vec![
                        file_picker_row(
                            "Identity Key File",
                            Some(if cfg!(windows) {
                                r"Path to private key (e.g. C:\Users\you\.ssh\id_ed25519)"
                            } else {
                                "Path to private key (e.g. ~/.ssh/id_ed25519)"
                            }),
                            if cfg!(windows) {
                                r"C:\Users\you\.ssh\id_ed25519"
                            } else {
                                "~/.ssh/id_ed25519"
                            },
                            &adv.ssh_identity_file,
                            EditorMessage::SshIdentityFileChanged,
                            EditorMessage::BrowseSshIdentityFile,
                        ),
                        entry_row(
                            "Jump Hosts (-J)",
                            Some("Comma-separated [user@]host[:port] bastions"),
                            "bastion.example.com",
                            &adv.ssh_jump_host,
                            EditorMessage::SshJumpHostChanged,
                        ),
                    ],
                );

                let mut forward_rows: Vec<Element<'_, EditorMessage>> = Vec::new();
                for (idx, fwd) in adv.ssh_forwards.iter().enumerate() {
                    let spec = format!("{} {}", fwd.kind.flag(), fwd.spec());
                    forward_rows.push(
                        row![
                            text(spec).size(13).width(Length::Fill),
                            button(icon(IconKind::Trash, 14.0))
                                .on_press(EditorMessage::RemoveSshForward(idx))
                                .padding([5, 8])
                                .style(theme::secondary_button),
                        ]
                        .spacing(8)
                        .align_y(Vertical::Center)
                        .into(),
                    );
                }

                let add_row = row![
                    text_input(
                        "L 8080:127.0.0.1:80  |  R 9000:localhost:3000  |  D 1080",
                        &self.new_forward_spec,
                    )
                    .on_input(EditorMessage::NewForwardSpecChanged)
                    .on_submit(EditorMessage::AddSshForward)
                    .padding([7, 10])
                    .size(13)
                    .width(Length::Fill)
                    .style(theme::input_style),
                    button(
                        row![icon(IconKind::Plus, 13.0), text("Add Forward").size(12)]
                            .spacing(5)
                            .align_y(Vertical::Center)
                    )
                    .on_press(EditorMessage::AddSshForward)
                    .padding([7, 12])
                    .style(theme::secondary_button),
                ]
                .spacing(8)
                .align_y(Vertical::Center);
                forward_rows.push(add_row.into());

                let forwards_card = settings_card(
                    "Port Forwards (-L / -R / -D)",
                    Some("Format: L [bind:]port:host:hostport, R [bind:]port:host:hostport, or D [bind:]port"),
                    forward_rows,
                );

                column![ssh_card, forwards_card]
                    .spacing(14)
                    .padding(Padding {
                        top: 12.0,
                        right: 4.0,
                        bottom: 24.0,
                        left: 4.0,
                    })
                    .into()
            }
        };

        scrollable(body).height(Length::Fill).into()
    }

    fn view_tunnel_tab(&self) -> Element<'_, EditorMessage> {
        let adv = &self.connection.advanced_settings;
        let card = settings_card(
            "SSH Tunnel Gateway",
            Some("Optionally tunnel this RDP, VNC, or SPICE session through an SSH bastion host"),
            vec![
                entry_row(
                    "SSH Tunnel Host",
                    Some("[user@]host[:port] — leave empty to connect directly"),
                    "ops@bastion.example.com:22",
                    &adv.ssh_tunnel_host,
                    EditorMessage::SshTunnelHostChanged,
                ),
                file_picker_row(
                    "Tunnel Identity Key",
                    Some("Optional SSH private key for the bastion host"),
                    "~/.ssh/id_ed25519",
                    &adv.ssh_tunnel_identity_file,
                    EditorMessage::SshTunnelIdentityFileChanged,
                    EditorMessage::BrowseSshTunnelIdentityFile,
                ),
            ],
        );

        scrollable(column![card].spacing(14).padding(Padding {
            top: 12.0,
            right: 4.0,
            bottom: 24.0,
            left: 4.0,
        }))
        .height(Length::Fill)
        .into()
    }
}
