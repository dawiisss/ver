use iced::alignment::Vertical;
use iced::widget::{button, column, pick_list, row, space, text, text_input};
use iced::{Element, Length};

use crate::models::{format_host_port, Connection, Protocol};
use crate::ui::components::{info_banner, modal_overlay, password_input, protocol_pill};
use crate::ui::icons::{colored_icon, icon, IconKind};
use crate::ui::theme;

pub fn target_input_id() -> iced::widget::Id {
    iced::widget::Id::new("ver_quick_connect_target")
}

/// Parses a quick connect URI or shorthand string into a `Connection`.
pub fn parse_quick_connect(input: &str, default_proto: Protocol) -> Result<Connection, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Connection target cannot be empty".to_string());
    }

    let parse_protocol = |name: &str| {
        Protocol::ALL
            .iter()
            .copied()
            .find(|p| p.as_str().eq_ignore_ascii_case(name))
    };
    let (protocol, target_str) = if let Some((scheme, rest)) = trimmed.split_once("://") {
        let protocol = parse_protocol(scheme)
            .ok_or_else(|| format!("Unsupported protocol scheme: {}", scheme.to_lowercase()))?;
        (protocol, rest)
    } else if let Some((protocol, rest)) = trimmed
        .split_once(char::is_whitespace)
        .and_then(|(word, rest)| parse_protocol(word).map(|p| (p, rest.trim())))
    {
        (protocol, rest)
    } else {
        (default_proto, trimmed)
    };

    let (username, host_part) = target_str.split_once('@').unwrap_or(("", target_str));
    let (host, port) = parse_host_and_port(host_part, protocol.default_port())?;
    quick_connection(protocol, host, port, username)
}

fn quick_connection(
    protocol: Protocol,
    host: String,
    port: u16,
    username: &str,
) -> Result<Connection, String> {
    if host.is_empty() {
        return Err("Host cannot be empty".to_string());
    }

    let name = if !username.is_empty() {
        format!("{}@{}", username, host)
    } else {
        host.clone()
    };

    let connection = Connection {
        name,
        protocol,
        host,
        port,
        username: username.to_string(),
        group: "Quick Connect".to_string(),
        ..Connection::default()
    };
    connection.validate()?;
    Ok(connection)
}

fn parse_port(value: &str) -> Result<u16, String> {
    value
        .parse()
        .map_err(|_| format!("Invalid port number: {}", value))
}

fn parse_host_and_port(input: &str, default_port: u16) -> Result<(String, u16), String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok((String::new(), default_port));
    }

    if let Some(bracketed) = trimmed.strip_prefix('[') {
        let (host, suffix) = bracketed
            .split_once(']')
            .ok_or("Missing closing ']' in address")?;
        let port = if suffix.is_empty() {
            default_port
        } else {
            let value = suffix
                .strip_prefix(':')
                .ok_or("Expected ':port' after ']'")?;
            parse_port(value)?
        };
        return Ok((host.to_string(), port));
    }

    if let Some((h, p)) = trimmed.rsplit_once(':') {
        if !h.contains(':') {
            return Ok((h.to_string(), parse_port(p)?));
        }
    }

    Ok((trimmed.to_string(), default_port))
}

#[derive(Debug, Clone)]
pub struct QuickConnectDialog {
    pub default_protocol: Protocol,
    pub target_address: String,
    pub protocol: Protocol,
    pub host: String,
    pub port_text: String,
    pub username: String,
    pub password: String,
    pub show_password: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum QuickConnectMessage {
    TargetChanged(String),
    ProtocolChanged(Protocol),
    HostChanged(String),
    PortChanged(String),
    UsernameChanged(String),
    PasswordChanged(String),
    TogglePassword,
    ConnectRecent(String),
    Connect,
    SaveAndConnect,
    Close,
}

impl QuickConnectDialog {
    pub fn new(default_protocol: Protocol) -> Self {
        Self {
            default_protocol,
            target_address: String::new(),
            protocol: default_protocol,
            host: String::new(),
            port_text: default_protocol.default_port().to_string(),
            username: String::new(),
            password: String::new(),
            show_password: false,
            error: None,
        }
    }

    pub fn apply(&mut self, msg: QuickConnectMessage) {
        match msg {
            QuickConnectMessage::TargetChanged(val) => {
                self.target_address = val;
                if self.target_address.trim().is_empty() {
                    self.error = None;
                    self.host.clear();
                    self.username.clear();
                    self.protocol = self.default_protocol;
                    self.port_text = self.default_protocol.default_port().to_string();
                } else {
                    match parse_quick_connect(&self.target_address, self.default_protocol) {
                        Ok(conn) => {
                            self.protocol = conn.protocol;
                            self.host = conn.host;
                            self.port_text = conn.port.to_string();
                            self.username = conn.username;
                            self.error = None;
                        }
                        Err(err) => {
                            // Clear superseded host so invalid target cannot launch stale target.
                            self.host.clear();
                            self.username.clear();
                            self.error = Some(err);
                        }
                    }
                }
            }
            QuickConnectMessage::ProtocolChanged(proto) => {
                let old_default = self.protocol.default_port().to_string();
                self.protocol = proto;
                if self.port_text.trim().is_empty() || self.port_text.trim() == old_default {
                    self.port_text = proto.default_port().to_string();
                }
                self.target_address.clear();
                self.error = None;
            }
            QuickConnectMessage::HostChanged(val) => {
                self.host = val;
                self.target_address.clear();
                self.error = None;
            }
            QuickConnectMessage::PortChanged(val) => {
                self.port_text = val;
                self.target_address.clear();
                self.error = None;
            }
            QuickConnectMessage::UsernameChanged(val) => {
                self.username = val;
                self.target_address.clear();
                self.error = None;
            }
            QuickConnectMessage::PasswordChanged(val) => {
                self.password = val;
            }
            QuickConnectMessage::TogglePassword => {
                self.show_password = !self.show_password;
            }
            QuickConnectMessage::ConnectRecent(_)
            | QuickConnectMessage::Connect
            | QuickConnectMessage::SaveAndConnect
            | QuickConnectMessage::Close => {}
        }
    }

    fn connection_from_fields(&self) -> Result<Connection, String> {
        if let Some(err) = &self.error {
            return Err(err.clone());
        }
        let host = self.host.trim();
        if host.is_empty() {
            return Err("Host cannot be empty".to_string());
        }
        let port = match self.port_text.trim() {
            "" => self.protocol.default_port(),
            value => parse_port(value)?,
        };
        quick_connection(self.protocol, host.to_string(), port, self.username.trim())
    }

    pub fn build_connection(&self) -> Result<(Connection, Option<String>), String> {
        let conn = self.connection_from_fields()?;
        let pass = if self.password.is_empty() {
            None
        } else {
            Some(self.password.clone())
        };
        Ok((conn, pass))
    }

    pub fn can_submit(&self) -> bool {
        self.connection_from_fields().is_ok()
    }

    pub fn view<'a>(&'a self, recent: Vec<&'a Connection>) -> Element<'a, QuickConnectMessage> {
        let validation = self.connection_from_fields();
        let can_submit = validation.is_ok();

        let mut body = column![
            text("Paste an address or enter the connection details below.")
                .size(12)
                .style(theme::muted_text),
            text_input("ssh://user@host:22  or  rdp://host", &self.target_address)
                .id(target_input_id())
                .on_input(QuickConnectMessage::TargetChanged)
                .on_submit_maybe(can_submit.then_some(QuickConnectMessage::Connect))
                .padding([9, 12])
                .size(14)
                .style(theme::input_style),
        ]
        .spacing(10);

        if let Err(err) = validation {
            if self.error.is_some() || !self.host.trim().is_empty() {
                body = body.push(info_banner(&err, true, None));
            }
        }

        body = body.push(
            row![
                column![
                    text("Protocol").size(12),
                    pick_list(
                        Protocol::ALL,
                        Some(self.protocol),
                        QuickConnectMessage::ProtocolChanged
                    )
                    .padding([7, 10])
                    .text_size(13)
                    .width(Length::Fill)
                    .style(theme::pick_list_style),
                ]
                .spacing(4)
                .width(Length::FillPortion(2)),
                column![
                    text("Host").size(12),
                    text_input("192.168.1.10", &self.host)
                        .on_input(QuickConnectMessage::HostChanged)
                        .on_submit_maybe(can_submit.then_some(QuickConnectMessage::Connect))
                        .padding([7, 10])
                        .size(13)
                        .style(theme::input_style),
                ]
                .spacing(4)
                .width(Length::FillPortion(4)),
                column![
                    text("Port").size(12),
                    text_input(&self.protocol.default_port().to_string(), &self.port_text)
                        .on_input(QuickConnectMessage::PortChanged)
                        .on_submit_maybe(can_submit.then_some(QuickConnectMessage::Connect))
                        .padding([7, 10])
                        .size(13)
                        .style(theme::input_style),
                ]
                .spacing(4)
                .width(Length::FillPortion(2)),
            ]
            .spacing(10),
        );

        body = body.push(
            row![
                column![
                    text("Username").size(12),
                    text_input("Optional", &self.username)
                        .on_input(QuickConnectMessage::UsernameChanged)
                        .on_submit_maybe(can_submit.then_some(QuickConnectMessage::Connect))
                        .padding([7, 10])
                        .size(13)
                        .style(theme::input_style),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text("Password").size(12),
                    password_input(
                        text_input("Optional", &self.password)
                            .on_input(QuickConnectMessage::PasswordChanged)
                            .on_submit_maybe(can_submit.then_some(QuickConnectMessage::Connect))
                            .padding([7, 10])
                            .size(13)
                            .width(Length::Fill)
                            .style(theme::input_style),
                        self.show_password,
                        QuickConnectMessage::TogglePassword,
                        30
                    ),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(10),
        );

        if self.target_address.is_empty() && self.host.is_empty() && !recent.is_empty() {
            let mut rec_list =
                column![text("Recent connections").size(13).font(theme::SEMIBOLD)].spacing(5);
            for conn in recent.iter().take(5) {
                let label = if conn.name.trim().is_empty() {
                    conn.host.as_str()
                } else {
                    conn.name.as_str()
                };
                rec_list = rec_list.push(
                    button(
                        row![
                            icon(IconKind::for_protocol(conn.protocol), 14.0),
                            text(label).size(12).width(Length::Fill),
                            text(format_host_port(&conn.host, conn.resolve_port()))
                                .size(11)
                                .style(theme::muted_text),
                            protocol_pill(conn.protocol.as_str()),
                        ]
                        .spacing(8)
                        .align_y(Vertical::Center),
                    )
                    .on_press(QuickConnectMessage::ConnectRecent(conn.id.clone()))
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(theme::secondary_button),
                );
            }
            body = body.push(
                iced::widget::container(iced::widget::scrollable(rec_list.padding([0, 10])))
                    .max_height(144),
            );
        }

        let mut save_btn = button(text("Save & Connect").size(13))
            .padding([8, 14])
            .style(theme::secondary_button);
        let mut connect_btn = button(
            row![
                colored_icon(IconKind::Bolt, 14.0, iced::Color::WHITE),
                text("Connect").size(13)
            ]
            .spacing(6)
            .align_y(Vertical::Center),
        )
        .padding([8, 16])
        .style(theme::primary_button);

        if can_submit {
            save_btn = save_btn.on_press(QuickConnectMessage::SaveAndConnect);
            connect_btn = connect_btn.on_press(QuickConnectMessage::Connect);
        }

        let footer = row![
            button(text("Cancel").size(13))
                .on_press(QuickConnectMessage::Close)
                .padding([8, 14])
                .style(theme::ghost_button),
            space::horizontal(),
            save_btn,
            connect_btn,
        ]
        .spacing(8)
        .align_y(Vertical::Center);

        modal_overlay(
            "Quick Connect",
            body.into(),
            Some(footer.into()),
            520.0,
            QuickConnectMessage::Close,
        )
    }
}
