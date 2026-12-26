use std::collections::HashMap;

use iced::alignment::Vertical;
use iced::widget::{
    button, column, container, mouse_area, row, rule, scrollable, space, text, text_input,
};
use iced::{Element, Length, Theme};

use crate::models::{Connection, Protocol};
use crate::prober::HostStatus;
use crate::ui::components::{active_badge, failed_badge, status_dot};
use crate::ui::icons::{colored_icon, icon, muted_icon, IconKind};
use crate::ui::session::{ActiveSession, FailedSession, PendingTunnel};
use crate::ui::theme::{self, VerColors};

pub const PINNED_SECTION: &str = "Pinned";

pub fn search_input_id() -> iced::widget::Id {
    iced::widget::Id::new("ver_sidebar_search")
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
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    conn.name.to_lowercase().contains(&q)
        || conn.host.to_lowercase().contains(&q)
        || conn.effective_group().to_lowercase().contains(&q)
        || conn.protocol.as_str().to_lowercase().contains(&q)
        || conn.username.to_lowercase().contains(&q)
}

#[derive(Debug, Clone)]
pub enum SidebarMessage {
    SearchChanged(String),
    ClearSearch,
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
    host_statuses: &'a HashMap<String, HostStatus>,
    active_sessions: &'a HashMap<String, ActiveSession>,
    failed_sessions: &'a HashMap<String, FailedSession>,
    pending_tunnels: &'a HashMap<String, PendingTunnel>,
) -> Element<'a, SidebarMessage> {
    let mut visible: Vec<&Connection> = connections
        .iter()
        .filter(|c| matches_query(c, search_query))
        .collect();
    visible.sort_by(|a, b| compare_connections(a, b));

    let search_bar = row![
        text_input("Search connections (Ctrl+F)...", search_query)
            .id(search_input_id())
            .on_input(SidebarMessage::SearchChanged)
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

    let list_content: Element<'a, SidebarMessage> = if visible.is_empty() {
        let msg = if connections.is_empty() {
            "No connections yet.\nClick + or press Ctrl+N to add one."
        } else {
            "No connections match your search."
        };
        container(text(msg).size(13).style(|t: &Theme| text::Style {
            color: Some(VerColors::from_theme(t).text_muted),
        }))
        .padding(20)
        .width(Length::Fill)
        .into()
    } else {
        let mut items = column![].spacing(4).padding([4, 8]);
        let mut current_section: Option<&str> = None;

        for conn in visible {
            let section = section_title(conn);
            if current_section != Some(section) {
                if current_section.is_some() {
                    items = items.push(space().height(Length::Fixed(6.0)));
                }
                let header = container(text(section.to_uppercase()).size(11).style(|t: &Theme| {
                    text::Style {
                        color: Some(VerColors::from_theme(t).text_muted),
                    }
                }))
                .padding([4, 8]);
                items = items.push(header);
                current_section = Some(section);
            }

            let is_selected = selected_id == Some(conn.id.as_str());
            let is_active = active_sessions.contains_key(&conn.id);
            let is_failed = failed_sessions.contains_key(&conn.id);
            let is_pending = pending_tunnels.contains_key(&conn.id);
            let status = host_statuses.get(&conn.id).unwrap_or(&HostStatus::Unknown);

            let subtitle = if conn.host.is_empty() {
                conn.protocol.as_str().to_string()
            } else {
                format!(
                    "{} · {}:{}",
                    conn.protocol.as_str(),
                    conn.host,
                    conn.resolve_port()
                )
            };

            let display_name = if conn.name.trim().is_empty() {
                "Untitled Connection".to_string()
            } else {
                conn.name.clone()
            };

            let mut row_line = row![
                icon(protocol_icon_kind(conn.protocol), 17.0),
                column![
                    text(display_name).size(13),
                    text(subtitle).size(11).style(|t: &Theme| text::Style {
                        color: Some(VerColors::from_theme(t).text_muted),
                    }),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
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

            let row_btn = mouse_area(
                button(row_line)
                    .on_press(SidebarMessage::Select(conn.id.clone()))
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(theme::sidebar_row_button(is_selected)),
            )
            .on_double_click(SidebarMessage::Connect(conn.id.clone()));

            items = items.push(row_btn);
        }

        scrollable(items).height(Length::Fill).into()
    };

    let footer = container(
        row![
            text(format!(
                "{} connection{}",
                connections.len(),
                if connections.len() == 1 { "" } else { "s" }
            ))
            .size(11)
            .style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            }),
            space::horizontal(),
            button(
                row![icon(IconKind::Plus, 13.0), text("New").size(12)]
                    .spacing(4)
                    .align_y(Vertical::Center)
            )
            .on_press(SidebarMessage::NewConnection)
            .padding([5, 10])
            .style(theme::secondary_button),
        ]
        .align_y(Vertical::Center),
    )
    .padding([8, 12]);

    container(
        column![
            container(search_bar).padding([10, 10]),
            rule::horizontal(1),
            list_content,
            rule::horizontal(1),
            footer,
        ]
        .height(Length::Fill),
    )
    .width(Length::Fixed(290.0))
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
    fn matches_query_checks_name_host_group_and_protocol() {
        let mut conn = Connection::new_with_protocol(Protocol::Ssh);
        conn.name = "Bastion".into();
        conn.host = "10.20.30.40".into();
        conn.group = "Infrastructure".into();

        assert!(matches_query(&conn, "bast"));
        assert!(matches_query(&conn, "10.20"));
        assert!(matches_query(&conn, "infra"));
        assert!(matches_query(&conn, "ssh"));
        assert!(!matches_query(&conn, "rdp"));
    }
}
