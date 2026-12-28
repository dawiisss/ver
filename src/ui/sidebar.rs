use std::collections::HashMap;

use iced::alignment::Vertical;
use iced::widget::{
    button, column, container, mouse_area, row, rule, scrollable, space, text, text_input, tooltip,
};
use iced::{Element, Length, Theme};

use crate::models::{format_host_port, Connection, Protocol};
use crate::prober::HostStatus;
use crate::ui::components::{active_badge, failed_badge, status_dot};
use crate::ui::icons::{colored_icon, muted_icon, protocol_tile, IconKind};
use crate::ui::session::{ActiveSession, FailedSession, PendingTunnel};
use crate::ui::theme::{self, VerColors};

pub const PINNED_SECTION: &str = "Pinned";

pub fn search_input_id() -> iced::widget::Id {
    iced::widget::Id::new("ver_sidebar_search")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProtocolFilter {
    #[default]
    All,
    Rdp,
    Ssh,
    Vnc,
    Spice,
}

impl ProtocolFilter {
    pub const ALL: &'static [Self] = &[Self::All, Self::Rdp, Self::Ssh, Self::Vnc, Self::Spice];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Rdp => "RDP",
            Self::Ssh => "SSH",
            Self::Vnc => "VNC",
            Self::Spice => "SPICE",
        }
    }

    pub fn matches(self, proto: Protocol) -> bool {
        match self {
            Self::All => true,
            Self::Rdp => matches!(proto, Protocol::Rdp | Protocol::Xrdp),
            Self::Ssh => proto == Protocol::Ssh,
            Self::Vnc => proto == Protocol::Vnc,
            Self::Spice => proto == Protocol::Spice,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SidebarFilter {
    pub protocol: ProtocolFilter,
    pub online_only: bool,
}

impl SidebarFilter {
    pub fn is_active(&self) -> bool {
        self.protocol != ProtocolFilter::All || self.online_only
    }
}

/// Sort pinned connections first, then by group, then by name, then by ID.
pub fn compare_connections(a: &Connection, b: &Connection) -> std::cmp::Ordering {
    b.pinned
        .cmp(&a.pinned)
        .then_with(|| {
            if a.pinned {
                std::cmp::Ordering::Equal
            } else {
                a.effective_group()
                    .to_lowercase()
                    .cmp(&b.effective_group().to_lowercase())
            }
        })
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

pub fn section_title(conn: &Connection) -> &str {
    if conn.pinned {
        PINNED_SECTION
    } else {
        conn.effective_group()
    }
}

pub fn protocol_icon_kind(proto: Protocol) -> IconKind {
    IconKind::for_protocol(proto)
}

pub fn matches_query(conn: &Connection, query: &str) -> bool {
    matches_normalized_query(conn, &query.trim().to_lowercase())
}

pub(super) fn filtered_connections<'a>(
    connections: &'a [Connection],
    query: &str,
) -> Vec<&'a Connection> {
    let query = query.trim().to_lowercase();
    connections
        .iter()
        .filter(|c| matches_normalized_query(c, &query))
        .collect()
}

pub(super) fn visible_connections_filtered<'a>(
    connections: &'a [Connection],
    query: &str,
    filter: SidebarFilter,
    host_statuses: &HashMap<String, HostStatus>,
) -> Vec<&'a Connection> {
    let q = query.trim().to_lowercase();
    let mut visible: Vec<&Connection> = connections
        .iter()
        .filter(|c| {
            matches_normalized_query(c, &q)
                && filter.protocol.matches(c.protocol)
                && (!filter.online_only
                    || host_statuses.get(&c.id).is_some_and(HostStatus::is_online))
        })
        .collect();
    visible.sort_by(|a, b| compare_connections(a, b));
    visible
}

fn matches_normalized_query(conn: &Connection, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let tag_q = q.strip_prefix('#').unwrap_or(q);
    conn.name.to_lowercase().contains(q)
        || conn.host.to_lowercase().contains(q)
        || conn.effective_group().to_lowercase().contains(q)
        || conn.protocol.as_str().contains(q)
        || conn.username.to_lowercase().contains(q)
        || conn.notes.to_lowercase().contains(q)
        || (!tag_q.is_empty()
            && conn
                .tags
                .iter()
                .any(|tag| tag.to_lowercase().contains(tag_q)))
}

#[derive(Debug, Clone)]
pub enum SidebarMessage {
    SearchChanged(String),
    ClearSearch,
    ProtocolFilterChanged(ProtocolFilter),
    ToggleOnlineOnly,
    ResetFilters,
    ToggleGroup(String),
    OpenContextMenu(String),
    SelectFirst,
    Refresh,
    Select(String),
    Connect(String),
    TogglePin(String),
    NewConnection,
}

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    connections: &'a [Connection],
    selected_id: Option<&'a str>,
    search_query: &'a str,
    filter: SidebarFilter,
    collapsed_groups: &'a [String],
    host_statuses: &'a HashMap<String, HostStatus>,
    active_sessions: &'a HashMap<String, ActiveSession>,
    failed_sessions: &'a HashMap<String, FailedSession>,
    pending_tunnels: &'a HashMap<String, PendingTunnel>,
) -> Element<'a, SidebarMessage> {
    let visible = visible_connections_filtered(connections, search_query, filter, host_statuses);
    let filtering_active = !search_query.trim().is_empty() || filter.is_active();

    let total = connections.len();
    let count = if !filtering_active {
        total.to_string()
    } else {
        format!("{} of {total}", visible.len())
    };
    let heading = row![
        text("Connections").size(16).font(theme::SEMIBOLD),
        text(count).size(12).style(theme::muted_text),
        space::horizontal(),
        tooltip(
            button(
                row![
                    colored_icon(IconKind::Plus, 15.0, iced::Color::WHITE),
                    text("New").size(13).font(theme::SEMIBOLD)
                ]
                .spacing(5)
                .align_y(Vertical::Center)
            )
            .on_press(SidebarMessage::NewConnection)
            .padding([7, 11])
            .style(theme::primary_button),
            text("New connection (Ctrl+N)").size(12),
            tooltip::Position::Bottom
        )
        .padding(6)
        .style(theme::surface_card_container)
    ]
    .align_y(Vertical::Center)
    .spacing(7);

    let search_bar = row![
        text_input("Search name, host, #tag, notes   ·   Ctrl+F", search_query)
            .id(search_input_id())
            .on_input(SidebarMessage::SearchChanged)
            .on_submit(SidebarMessage::SelectFirst)
            .padding([7, 10])
            .size(13)
            .width(Length::Fill)
            .style(theme::input_style),
        if !search_query.is_empty() {
            Element::from(
                button(muted_icon(IconKind::Close, 13.0))
                    .on_press(SidebarMessage::ClearSearch)
                    .padding([6, 8])
                    .style(theme::ghost_button),
            )
        } else {
            Element::from(space().width(Length::Fixed(0.0)))
        }
    ]
    .spacing(4)
    .align_y(Vertical::Center);

    let mut chips = row![].spacing(4).align_y(Vertical::Center);
    for proto in ProtocolFilter::ALL {
        chips = chips.push(
            button(text(proto.label()).size(11).font(theme::SEMIBOLD))
                .on_press(SidebarMessage::ProtocolFilterChanged(*proto))
                .padding([3, 7])
                .style(theme::filter_chip_button(filter.protocol == *proto)),
        );
    }
    chips = chips.push(
        button(text("Online").size(11).font(theme::SEMIBOLD))
            .on_press(SidebarMessage::ToggleOnlineOnly)
            .padding([3, 7])
            .style(theme::filter_chip_button(filter.online_only)),
    );
    let filter_bar = chips.wrap();

    let list_content: Element<'a, SidebarMessage> = if visible.is_empty() {
        let empty = if connections.is_empty() {
            column![text("Saved connections will appear here.")
                .size(13)
                .style(theme::muted_text)]
        } else {
            let mut col = column![text("No connections match the active filters.")
                .size(13)
                .style(theme::muted_text)]
            .spacing(8);
            if filtering_active {
                col = col.push(
                    button(text("Reset filters").size(12))
                        .on_press(SidebarMessage::ResetFilters)
                        .padding([5, 10])
                        .style(theme::secondary_button),
                );
            }
            col
        };
        container(empty).padding(20).width(Length::Fill).into()
    } else {
        let mut section_counts: HashMap<&str, usize> = HashMap::new();
        for conn in &visible {
            *section_counts.entry(section_title(conn)).or_insert(0) += 1;
        }

        let mut items = column![].spacing(3).padding(iced::Padding {
            left: 9.0,
            right: 13.0,
            top: 0.0,
            bottom: 10.0,
        });
        let mut current_section: Option<&str> = None;

        for conn in visible {
            let section = section_title(conn);
            let is_collapsed = !filtering_active
                && collapsed_groups
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(section));

            if current_section != Some(section) {
                if current_section.is_some() {
                    items = items.push(space().height(Length::Fixed(6.0)));
                }
                let section_count = section_counts.get(section).copied().unwrap_or(0);
                let chevron = if is_collapsed {
                    IconKind::ChevronRight
                } else {
                    IconKind::ChevronDown
                };
                let header = button(
                    row![
                        muted_icon(chevron, 12.0),
                        text(section.to_uppercase())
                            .font(theme::SEMIBOLD)
                            .size(11)
                            .style(theme::muted_text),
                        space::horizontal(),
                        text(section_count.to_string())
                            .size(11)
                            .style(theme::muted_text),
                    ]
                    .spacing(5)
                    .align_y(Vertical::Center),
                )
                .on_press(SidebarMessage::ToggleGroup(section.to_string()))
                .padding([4, 8])
                .width(Length::Fill)
                .style(theme::ghost_button);
                items = items.push(header);
                current_section = Some(section);
            }

            if is_collapsed {
                continue;
            }

            let is_selected = selected_id == Some(conn.id.as_str());
            let is_active = active_sessions.contains_key(&conn.id);
            let is_failed = failed_sessions.contains_key(&conn.id);
            let is_pending = pending_tunnels.contains_key(&conn.id);
            let status = host_statuses.get(&conn.id).unwrap_or(&HostStatus::Unknown);

            let subtitle = if conn.host.is_empty() {
                conn.protocol.to_string()
            } else {
                format!(
                    "{}  ·  {}",
                    conn.protocol,
                    format_host_port(&conn.host, conn.resolve_port())
                )
            };

            let display_name = if conn.name.trim().is_empty() {
                "Untitled Connection"
            } else {
                conn.name.as_str()
            };

            let mut label_col = column![
                text(display_name)
                    .size(14)
                    .font(theme::SEMIBOLD)
                    .wrapping(text::Wrapping::WordOrGlyph),
                text(subtitle)
                    .size(12)
                    .style(theme::muted_text)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(3)
            .width(Length::Fill);

            if !conn.tags.is_empty() {
                let mut tag_row = row![].spacing(4).align_y(Vertical::Center);
                for tag in conn.tags.iter().take(2) {
                    tag_row = tag_row.push(
                        container(text(format!("#{tag}")).size(10))
                            .padding([1, 5])
                            .style(theme::tag_pill_container),
                    );
                }
                if conn.tags.len() > 2 {
                    tag_row = tag_row.push(
                        text(format!("+{}", conn.tags.len() - 2))
                            .size(10)
                            .style(theme::muted_text),
                    );
                }
                label_col = label_col.push(tag_row);
            }

            let mut row_line = row![protocol_tile(conn.protocol, 32.0), label_col]
                .spacing(10)
                .align_y(Vertical::Center);

            if is_active {
                row_line = row_line.push(active_badge());
            } else if is_pending {
                row_line = row_line.push(text("Tunnel…").size(10).style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).warning),
                }));
            } else if is_failed {
                row_line = row_line.push(failed_badge());
            }

            if conn.pinned {
                row_line = row_line.push(colored_icon(
                    IconKind::Pin,
                    12.0,
                    iced::Color::from_rgb8(0xF5, 0xC2, 0x11),
                ));
            }

            row_line = row_line.push(status_dot(status));

            // Handle left, double, and right clicks in the inner area so the button cannot swallow them.
            let select = SidebarMessage::Select(conn.id.clone());
            let row_btn = button(
                mouse_area(container(row_line).padding([9, 10]).width(Length::Fill))
                    .on_press(select.clone())
                    .on_double_click(SidebarMessage::Connect(conn.id.clone()))
                    .on_right_press(SidebarMessage::OpenContextMenu(conn.id.clone())),
            )
            .on_press(select)
            .padding(0)
            .width(Length::Fill)
            .style(theme::sidebar_row_button(is_selected));

            items = items.push(row_btn);
        }

        scrollable(items).height(Length::Fill).into()
    };

    let online = connections
        .iter()
        .filter(|c| host_statuses.get(&c.id).is_some_and(HostStatus::is_online))
        .count();
    let footer = row![
        text(format!("{online} online"))
            .size(12)
            .style(theme::muted_text),
        space::horizontal(),
        tooltip(
            button(
                row![
                    muted_icon(IconKind::Refresh, 14.0),
                    text("Refresh").size(12)
                ]
                .spacing(6)
                .align_y(Vertical::Center)
            )
            .padding([7, 9])
            .style(theme::ghost_button)
            .on_press(SidebarMessage::Refresh),
            text("Check reachability (F5)").size(12),
            tooltip::Position::Top
        )
        .padding(6)
        .style(theme::surface_card_container),
    ]
    .align_y(Vertical::Center);
    container(
        column![
            container(column![heading, search_bar, filter_bar].spacing(10)).padding([14, 14]),
            container(list_content)
                .width(Length::Fill)
                .height(Length::Fill),
            rule::horizontal(1),
            container(footer).padding([8, 15]),
        ]
        .height(Length::Fill),
    )
    .width(Length::Fixed(296.0))
    .height(Length::Fill)
    .style(theme::sidebar_container)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_connections_orders_pinned_then_group_then_name() {
        let mut pinned = Connection::new_with_protocol(Protocol::Ssh);
        pinned.name = "Zeta".into();
        pinned.group = "ZZZ".into();
        pinned.pinned = true;

        let mut alpha = Connection::new_with_protocol(Protocol::Rdp);
        alpha.name = "Alpha".into();
        alpha.group = "Prod".into();

        let mut beta = Connection::new_with_protocol(Protocol::Vnc);
        beta.name = "Beta".into();
        beta.group = "Dev".into();

        let mut list = [alpha, pinned, beta];
        list.sort_by(compare_connections);
        assert_eq!(list[0].name, "Zeta");
        assert_eq!(list[1].name, "Beta");
        assert_eq!(list[2].name, "Alpha");
    }

    #[test]
    fn matches_query_checks_name_host_group_protocol_tags_and_notes() {
        let mut conn = Connection::new_with_protocol(Protocol::Ssh);
        conn.name = "Bastion".into();
        conn.host = "10.20.30.40".into();
        conn.group = "Infrastructure".into();
        conn.tags = vec!["prod".into(), "eu-west".into()];
        conn.notes = "Reboot during Sunday maintenance window".into();

        assert!(matches_query(&conn, "bast"));
        assert!(matches_query(&conn, "10.20"));
        assert!(matches_query(&conn, "infra"));
        assert!(matches_query(&conn, "ssh"));
        assert!(matches_query(&conn, "#prod"));
        assert!(matches_query(&conn, "eu-west"));
        assert!(matches_query(&conn, "maintenance"));
        assert!(!matches_query(&conn, "rdp"));
    }

    #[test]
    fn filter_chips_filter_by_protocol_and_online_status() {
        let mut rdp = Connection::new_with_protocol(Protocol::Rdp);
        rdp.name = "WinBox".into();
        let mut xrdp = Connection::new_with_protocol(Protocol::Xrdp);
        xrdp.name = "LinuxDesk".into();
        let mut ssh = Connection::new_with_protocol(Protocol::Ssh);
        ssh.name = "Jump".into();

        let mut statuses = HashMap::new();
        statuses.insert(rdp.id.clone(), HostStatus::Online { latency_ms: 5 });
        statuses.insert(
            xrdp.id.clone(),
            HostStatus::Offline {
                reason: "refused".into(),
            },
        );
        statuses.insert(ssh.id.clone(), HostStatus::Online { latency_ms: 12 });

        let all = [rdp, xrdp, ssh];
        let rdp_only = visible_connections_filtered(
            &all,
            "",
            SidebarFilter {
                protocol: ProtocolFilter::Rdp,
                online_only: false,
            },
            &statuses,
        );
        assert_eq!(rdp_only.len(), 2);

        let rdp_online = visible_connections_filtered(
            &all,
            "",
            SidebarFilter {
                protocol: ProtocolFilter::Rdp,
                online_only: true,
            },
            &statuses,
        );
        assert_eq!(rdp_online.len(), 1);
        assert_eq!(rdp_online[0].name, "WinBox");
    }
}
