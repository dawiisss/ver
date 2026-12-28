use crate::prober::HostStatus;
use iced::alignment::Vertical;
use iced::widget::{
    button, column, container, pick_list, row, rule, scrollable, space, text, text_editor,
    text_input, toggler, tooltip,
};
use iced::{Element, Length, Padding};
use iced_aw::NumberInput;

use crate::models::{
    format_host_port, format_tags, parse_tags_input, Connection, CredentialProfile, Protocol,
    RdpCertHandling, RdpColorDepth, RdpNetworkProfile, RdpSecurityProtocol, SshForward,
    VncColorLevel, VncEncodingOption,
};
use crate::ui::components::{
    combo_row, entry, entry_row, file_picker_row, icon_button_with_tip, info_banner, number_row_u8,
    password_input, settings_card, status_dot, switch_row, toolbar_icon_button,
};
use crate::ui::icons::{colored_icon, icon, muted_icon, protocol_tile, IconKind};
use crate::ui::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorTab {
    #[default]
    General,
    Protocol,
    Tunnel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialChoice {
    Custom,
    Profile { id: String, name: String },
}

impl std::fmt::Display for CredentialChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Custom => write!(f, "Custom (per connection)"),
            Self::Profile { name, .. } => write!(f, "{name}"),
        }
    }
}

/// Editable connection form state with dirty tracking and validation.
pub struct ConnectionEditor {
    pub connection: Connection,
    pub password: String,
    pub password_loaded: bool,
    pub password_load_failed: bool,
    pub show_password: bool,
    pub tags_text: String,
    pub notes_content: text_editor::Content,
    pub is_dirty: bool,
    pub active_tab: EditorTab,
    pub new_forward_spec: String,
    pub validation_error: Option<String>,
}

impl std::fmt::Debug for ConnectionEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionEditor")
            .field("connection", &self.connection)
            .field("password_loaded", &self.password_loaded)
            .field("is_dirty", &self.is_dirty)
            .field("active_tab", &self.active_tab)
            .finish()
    }
}

impl Clone for ConnectionEditor {
    fn clone(&self) -> Self {
        Self {
            connection: self.connection.clone(),
            password: self.password.clone(),
            password_loaded: self.password_loaded,
            password_load_failed: self.password_load_failed,
            show_password: self.show_password,
            tags_text: self.tags_text.clone(),
            notes_content: text_editor::Content::with_text(&self.connection.notes),
            is_dirty: self.is_dirty,
            active_tab: self.active_tab,
            new_forward_spec: self.new_forward_spec.clone(),
            validation_error: self.validation_error.clone(),
        }
    }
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
    CredentialProfileChanged(CredentialChoice),
    ManageCredentialProfiles,
    GroupChanged(String),
    TagsChanged(String),
    NotesAction(text_editor::Action),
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
    CancelDraft,
    DeleteRequested,
    WakeOnLan,
}

pub(super) fn name_input_id() -> iced::widget::Id {
    iced::widget::Id::new("ver_editor_name")
}

fn field<'a>(
    label: &'static str,
    input: impl Into<Element<'a, EditorMessage>>,
    portion: u16,
) -> Element<'a, EditorMessage> {
    column![text(label).size(13), input.into()]
        .spacing(5)
        .width(Length::FillPortion(portion))
        .into()
}

fn section<'a>(
    title: &'static str,
    body: impl Into<Element<'a, EditorMessage>>,
) -> Element<'a, EditorMessage> {
    container(column![text(title).size(15).font(theme::SEMIBOLD), body.into()].spacing(12))
        .width(Length::Fill)
        .padding([15, 18])
        .style(theme::surface_card_container)
        .into()
}

impl ConnectionEditor {
    pub fn new(connection: Connection, password: String) -> Self {
        let tags_text = format_tags(&connection.tags);
        let notes_content = text_editor::Content::with_text(&connection.notes);
        Self {
            connection,
            password,
            password_loaded: true,
            password_load_failed: false,
            show_password: false,
            tags_text,
            notes_content,
            is_dirty: false,
            active_tab: EditorTab::General,
            new_forward_spec: String::new(),
            validation_error: None,
        }
    }

    pub fn update_name(&mut self, name: &str) {
        self.apply(EditorMessage::NameChanged(name.into()));
    }

    pub fn update_host(&mut self, host: &str) {
        self.apply(EditorMessage::HostChanged(host.into()));
    }

    pub fn update_port(&mut self, port: u16) {
        self.apply(EditorMessage::PortChanged(port));
    }

    pub fn update_password(&mut self, password: &str) {
        self.apply(EditorMessage::PasswordChanged(password.into()));
    }

    pub fn validate(&self) -> Result<(), String> {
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
            EditorMessage::PasswordChanged(v) => {
                self.password = v;
                self.password_loaded = true;
                self.password_load_failed = false;
            }
            EditorMessage::CredentialProfileChanged(choice) => {
                self.connection.credential_profile_id = match choice {
                    CredentialChoice::Custom => None,
                    CredentialChoice::Profile { id, .. } => Some(id),
                };
            }
            EditorMessage::GroupChanged(v) => self.connection.group = v,
            EditorMessage::TagsChanged(v) => {
                self.connection.tags = parse_tags_input(&v);
                self.tags_text = v;
            }
            EditorMessage::NotesAction(action) => {
                let is_edit = action.is_edit();
                self.notes_content.perform(action);
                if is_edit {
                    self.connection.notes = self.notes_content.text();
                } else {
                    return;
                }
            }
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
            | EditorMessage::ManageCredentialProfiles
            | EditorMessage::Save
            | EditorMessage::Connect
            | EditorMessage::ViewSession
            | EditorMessage::Duplicate
            | EditorMessage::CancelDraft
            | EditorMessage::DeleteRequested
            | EditorMessage::WakeOnLan => return,
        }
        self.is_dirty = true;
    }

    pub fn view(&self, active: bool, pending: bool) -> Element<'_, EditorMessage> {
        self.view_profile(active, pending, &HostStatus::Unknown, false, &[])
    }

    pub(super) fn view_profile<'a>(
        &'a self,
        active: bool,
        pending: bool,
        status: &HostStatus,
        draft: bool,
        credential_profiles: &'a [CredentialProfile],
    ) -> Element<'a, EditorMessage> {
        let status = status.clone();
        iced::widget::responsive(move |size| {
            self.profile_layout(
                active,
                pending,
                &status,
                draft,
                size.width < 740.0,
                credential_profiles,
            )
        })
        .into()
    }

    fn profile_layout<'a>(
        &'a self,
        active: bool,
        pending: bool,
        status: &HostStatus,
        draft: bool,
        compact: bool,
        credential_profiles: &'a [CredentialProfile],
    ) -> Element<'a, EditorMessage> {
        let conn = &self.connection;
        let name = if conn.name.trim().is_empty() {
            "New connection"
        } else {
            conn.name.as_str()
        };
        let endpoint = if conn.host.trim().is_empty() {
            "Enter a host to get started".into()
        } else {
            format_host_port(&conn.host, conn.resolve_port())
        };
        let mut details = row![].spacing(7).align_y(Vertical::Center);
        if !draft && !conn.host.is_empty() {
            let label = match status {
                HostStatus::Online { latency_ms } => format!("Online · {latency_ms} ms"),
                HostStatus::Offline { .. } => "Offline".into(),
                HostStatus::Probing => "Checking…".into(),
                HostStatus::Unknown => "Not checked".into(),
            };
            let (host, port) = conn.probe_target();
            let label = if host != conn.host || port != conn.resolve_port() {
                format!("SSH gateway · {label}")
            } else {
                label
            };
            details = details.push(status_dot(status)).push(
                text(format!("{label}  ·"))
                    .size(12)
                    .style(theme::muted_text),
            );
        }
        details = details.push(
            text(endpoint)
                .size(12)
                .style(theme::muted_text)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
        );
        let heading = column![
            container(
                text(name)
                    .size(21)
                    .font(theme::SEMIBOLD)
                    .wrapping(text::Wrapping::None)
            )
            .clip(true)
            .width(Length::Fill),
            details.clip(true),
        ]
        .spacing(4)
        .width(Length::Fill);

        let mut actions = row![].spacing(4).align_y(Vertical::Center);
        if draft {
            actions = actions.push(
                button(text("Cancel").size(13))
                    .on_press(EditorMessage::CancelDraft)
                    .padding([9, 12])
                    .style(theme::ghost_button),
            );
        } else {
            if !conn.mac_address.trim().is_empty() {
                actions = actions.push(toolbar_icon_button(
                    IconKind::Power,
                    "Wake on LAN",
                    EditorMessage::WakeOnLan,
                ));
            }
            actions = actions
                .push(toolbar_icon_button(
                    IconKind::Copy,
                    "Duplicate connection",
                    EditorMessage::Duplicate,
                ))
                .push(icon_button_with_tip(
                    IconKind::Trash,
                    16.0,
                    "Delete connection (Del)",
                    EditorMessage::DeleteRequested,
                    theme::window_close_button,
                ))
                .push(container(rule::vertical(1)).height(19).padding([0, 6]));
        }
        let save = button(
            text(if self.is_dirty {
                "Save changes"
            } else {
                "Save"
            })
            .size(13)
            .font(theme::SEMIBOLD),
        )
        .on_press_maybe((draft || self.is_dirty).then_some(EditorMessage::Save))
        .padding([9, 14])
        .style(if self.is_dirty {
            theme::dirty_save_button
        } else {
            theme::secondary_button
        });
        let (label, action) = if active {
            ("Session", EditorMessage::ViewSession)
        } else if pending {
            ("Opening…", EditorMessage::ViewSession)
        } else {
            ("Connect", EditorMessage::Connect)
        };
        let primary = button(
            row![
                colored_icon(IconKind::Play, 15.0, iced::Color::WHITE),
                text(label).size(13).font(theme::SEMIBOLD)
            ]
            .spacing(7)
            .align_y(Vertical::Center),
        )
        .on_press(action)
        .padding([9, 16])
        .style(theme::primary_button);
        actions = actions
            .push(
                tooltip(
                    save,
                    text("Save connection (Ctrl+S)").size(12),
                    tooltip::Position::Bottom,
                )
                .padding(6)
                .gap(4)
                .style(theme::surface_card_container),
            )
            .push(space().width(3))
            .push(primary);

        let identity = row![protocol_tile(conn.protocol, 46.0), heading]
            .spacing(12)
            .align_y(Vertical::Center)
            .width(Length::Fill);
        let header: Element<'_, EditorMessage> = if compact {
            column![identity, actions].spacing(10).into()
        } else {
            row![identity, actions]
                .align_y(Vertical::Center)
                .spacing(12)
                .into()
        };
        let tab = |id, label: String| {
            button(text(label).size(14).font(theme::SEMIBOLD))
                .padding([8, 14])
                .style(theme::tab_button(self.active_tab == id))
                .on_press(EditorMessage::TabSelected(id))
        };
        let mut tabs = row![
            tab(EditorTab::General, "General".into()),
            tab(EditorTab::Protocol, format!("{} options", conn.protocol))
        ]
        .spacing(4);
        if conn.protocol != Protocol::Ssh {
            tabs = tabs.push(tab(EditorTab::Tunnel, "SSH tunnel".into()));
        }
        let body = match self.active_tab {
            EditorTab::General => self.view_general_tab(credential_profiles),
            EditorTab::Protocol => self.view_protocol_tab(),
            EditorTab::Tunnel => self.view_tunnel_tab(),
        };
        let mut content = column![header, tabs]
            .spacing(14)
            .width(Length::Fill)
            .height(Length::Fill);
        if let Some(err) = &self.validation_error {
            content = content.push(info_banner(err, true, None));
        }
        container(content.push(body))
            .max_width(920)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([20, 24])
            .into()
    }

    fn view_general_tab<'a>(
        &'a self,
        credential_profiles: &'a [CredentialProfile],
    ) -> Element<'a, EditorMessage> {
        let conn = &self.connection;
        let name = entry(
            "e.g. Production gateway",
            &conn.name,
            EditorMessage::NameChanged,
        )
        .id(name_input_id());
        let protocol = pick_list(
            Protocol::ALL,
            Some(conn.protocol),
            EditorMessage::ProtocolChanged,
        )
        .padding([8, 10])
        .text_size(14)
        .width(Length::Fill)
        .style(theme::pick_list_style);
        let host = entry(
            "Hostname or IP address",
            &conn.host,
            EditorMessage::HostChanged,
        );
        let port = NumberInput::new(&conn.resolve_port(), 1..=65535, EditorMessage::PortChanged)
            .width(Length::Fill)
            .set_size(14)
            .padding([8, 10])
            .ignore_scroll(true)
            .style(theme::number_input_style)
            .input_style(theme::input_style);
        let address = column![
            row![field("Name", name, 2), field("Protocol", protocol, 1)].spacing(16),
            row![field("Host", host, 2), field("Port", port, 1)].spacing(16),
        ]
        .spacing(12);

        let mut sorted_profiles: Vec<&CredentialProfile> = credential_profiles.iter().collect();
        sorted_profiles.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut profile_choices = vec![CredentialChoice::Custom];
        for p in &sorted_profiles {
            profile_choices.push(CredentialChoice::Profile {
                id: p.id.clone(),
                name: p.name.clone(),
            });
        }
        let linked_profile = conn
            .credential_profile_id
            .as_deref()
            .and_then(|id| credential_profiles.iter().find(|p| p.id == id));
        let selected_choice = match linked_profile {
            Some(p) => CredentialChoice::Profile {
                id: p.id.clone(),
                name: p.name.clone(),
            },
            None => CredentialChoice::Custom,
        };

        let profile_picker = row![
            pick_list(
                profile_choices,
                Some(selected_choice),
                EditorMessage::CredentialProfileChanged,
            )
            .padding([8, 10])
            .text_size(13)
            .width(Length::Fill)
            .style(theme::pick_list_style),
            button(
                row![icon(IconKind::Key, 14.0), text("Manage").size(12)]
                    .spacing(5)
                    .align_y(Vertical::Center)
            )
            .on_press(EditorMessage::ManageCredentialProfiles)
            .padding([8, 11])
            .style(theme::secondary_button),
        ]
        .spacing(8)
        .align_y(Vertical::Center);

        let authentication = if let Some(profile) = linked_profile {
            let mut summary_parts = Vec::new();
            if !profile.username.trim().is_empty() {
                summary_parts.push(format!("User: {}", profile.username.trim()));
            }
            if matches!(conn.protocol, Protocol::Rdp | Protocol::Xrdp)
                && !profile.rdp_domain.trim().is_empty()
            {
                summary_parts.push(format!("Domain: {}", profile.rdp_domain.trim()));
            }
            if conn.protocol == Protocol::Ssh && !profile.ssh_identity_file.trim().is_empty() {
                summary_parts.push(format!("Key: {}", profile.ssh_identity_file.trim()));
            }
            if conn.protocol != Protocol::Ssh {
                summary_parts.push("Password: OS keyring".to_string());
            }
            let summary = if summary_parts.is_empty() {
                "No fields configured in this profile yet.".to_string()
            } else {
                summary_parts.join("  ·  ")
            };
            column![
                field("Credential profile", profile_picker, 1),
                container(
                    column![
                        text(summary).size(13),
                        text(
                            "Updating this profile automatically updates every host linked to it."
                        )
                        .size(12)
                        .style(theme::muted_text),
                    ]
                    .spacing(3)
                )
                .padding([10, 12])
                .width(Length::Fill)
                .style(theme::tag_pill_container),
            ]
            .spacing(10)
        } else {
            let username = entry(
                if conn.protocol == Protocol::Ssh {
                    "Default SSH user"
                } else {
                    "Username"
                },
                &conn.username,
                EditorMessage::UsernameChanged,
            );
            let mut auth = row![field("Username", username, 1)].spacing(16);
            if conn.protocol != Protocol::Ssh {
                let password = password_input(
                    entry(
                        if self.password_loaded {
                            "Optional"
                        } else if self.password_load_failed {
                            "Keyring unavailable"
                        } else {
                            "Loading…"
                        },
                        &self.password,
                        EditorMessage::PasswordChanged,
                    ),
                    self.show_password,
                    EditorMessage::ToggleShowPassword,
                    34,
                );
                auth = auth.push(field("Password", password, 1));
            }
            let hint = match conn.protocol {
                Protocol::Ssh => "Leave blank to use your SSH configuration or local username.",
                _ if self.password_load_failed => {
                    "Keyring unavailable. Leave the password blank to keep it unchanged."
                }
                Protocol::Rdp | Protocol::Xrdp => {
                    r"Microsoft account? Use MicrosoftAccount\email@example.com. Passwords use the system keyring."
                }
                _ => "Passwords are saved in the system keyring.",
            };
            column![
                field("Credential profile", profile_picker, 1),
                auth,
                text(hint).size(12).style(theme::muted_text),
            ]
            .spacing(10)
        };

        let group = entry("Ungrouped", &conn.group, EditorMessage::GroupChanged);
        let mac = entry(
            "AA:BB:CC:DD:EE:FF",
            &conn.mac_address,
            EditorMessage::MacChanged,
        );
        let tags_input = entry(
            "e.g. prod, eu-west, bastion",
            &self.tags_text,
            EditorMessage::TagsChanged,
        );
        let mut org_col = column![
            row![
                field("Group", group, 1),
                field("Wake-on-LAN MAC (optional)", mac, 1)
            ]
            .spacing(16),
            field("Tags (comma-separated)", tags_input, 1),
        ]
        .spacing(12);

        if !conn.tags.is_empty() {
            let mut chips = row![].spacing(6).align_y(Vertical::Center);
            for tag in &conn.tags {
                chips = chips.push(
                    container(text(format!("#{tag}")).size(11))
                        .padding([3, 8])
                        .style(theme::tag_pill_container),
                );
            }
            org_col = org_col.push(chips.wrap());
        }

        let notes_widget = text_editor(&self.notes_content)
            .placeholder("Optional notes (maintenance windows, owner, runbook…)")
            .on_action(EditorMessage::NotesAction)
            .height(Length::Fixed(86.0))
            .padding(8)
            .size(13)
            .style(theme::text_editor_style);

        org_col = org_col.push(field("Notes", notes_widget, 1)).push(
            row![
                muted_icon(IconKind::Pin, 15.0),
                text("Pin to sidebar and tray").size(13).width(Length::Fill),
                toggler(conn.pinned)
                    .on_toggle(EditorMessage::PinnedToggled)
                    .size(19.0)
            ]
            .spacing(8)
            .align_y(Vertical::Center),
        );

        let cards = column![
            section("Connection details", address),
            section("Authentication", authentication),
            section("Organization & power", org_col),
        ]
        .spacing(12)
        .padding(Padding {
            top: 2.0,
            right: 12.0,
            bottom: 12.0,
            left: 1.0,
        });
        scrollable(cards).height(Length::Fill).into()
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
