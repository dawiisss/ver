use std::collections::HashSet;
use std::path::PathBuf;

use iced::alignment::Vertical;
use iced::widget::{button, checkbox, column, container, row, scrollable, space, text};
use iced::{Element, Length, Theme};

use crate::models::{Connection, Protocol};
use crate::ui::components::{modal_overlay, protocol_pill};
use crate::ui::icons::{colored_icon, icon, IconKind};
use crate::ui::theme::{self, VerColors};

#[derive(Debug, Clone)]
pub struct ExportDialog {
    pub selected_ids: HashSet<String>,
}

#[derive(Debug, Clone)]
pub enum ExportMessage {
    ToggleItem(String, bool),
    SelectAll,
    DeselectAll,
    ExportJsonSelected,
    ExportRdpSelected,
    JsonPathChosen(Option<PathBuf>),
    RdpPathChosen(Option<PathBuf>),
    Close,
}

impl ExportDialog {
    pub fn open(connections: &[Connection], focused_id: Option<&str>) -> Self {
        let mut selected_ids = HashSet::new();
        if let Some(id) = focused_id {
            if connections.iter().any(|c| c.id == id) {
                selected_ids.insert(id.to_string());
            }
        }
        if selected_ids.is_empty() {
            for c in connections {
                selected_ids.insert(c.id.clone());
            }
        }
        Self { selected_ids }
    }

    pub fn view<'a>(
        &'a self,
        connections: &'a [Connection],
        focused: Option<&'a Connection>,
    ) -> Element<'a, ExportMessage> {
        let selected_count = connections
            .iter()
            .filter(|c| self.selected_ids.contains(&c.id))
            .count();

        let controls = row![
            text(format!(
                "Select connections to include in JSON backup ({} / {} selected)",
                selected_count,
                connections.len()
            ))
            .size(12)
            .style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            })
            .width(Length::Fill),
            button(text("Select All").size(11))
                .on_press(ExportMessage::SelectAll)
                .padding([4, 9])
                .style(theme::secondary_button),
            button(text("Deselect All").size(11))
                .on_press(ExportMessage::DeselectAll)
                .padding([4, 9])
                .style(theme::secondary_button),
        ]
        .spacing(6)
        .align_y(Vertical::Center);

        let checklist: Element<'a, ExportMessage> = if connections.is_empty() {
            container(
                text("No saved connections to export.")
                    .size(13)
                    .style(|t: &Theme| text::Style {
                        color: Some(VerColors::from_theme(t).text_muted),
                    }),
            )
            .padding(20)
            .center_x(Length::Fill)
            .into()
        } else {
            let mut list = column![].spacing(5);
            for conn in connections {
                let checked = self.selected_ids.contains(&conn.id);
                let id = conn.id.clone();
                list = list.push(
                    container(
                        row![
                            checkbox(checked)
                                .label(if conn.name.trim().is_empty() {
                                    "Untitled"
                                } else {
                                    conn.name.as_str()
                                })
                                .on_toggle(move |v| ExportMessage::ToggleItem(id.clone(), v))
                                .size(16.0)
                                .text_size(13),
                            space::horizontal(),
                            text(format!("{}:{}", conn.host, conn.resolve_port()))
                                .size(11)
                                .style(|t: &Theme| text::Style {
                                    color: Some(VerColors::from_theme(t).text_muted),
                                }),
                            protocol_pill(conn.protocol.as_str()),
                        ]
                        .spacing(8)
                        .align_y(Vertical::Center),
                    )
                    .padding([6, 10])
                    .style(theme::surface_card_container),
                );
            }
            scrollable(list).height(Length::Fixed(190.0)).into()
        };

        let mut json_btn = button(
            row![
                colored_icon(IconKind::Export, 14.0, iced::Color::WHITE),
                text(format!("Export JSON ({})…", selected_count)).size(12)
            ]
            .spacing(6)
            .align_y(Vertical::Center),
        )
        .padding([8, 14])
        .style(theme::primary_button);
        if selected_count > 0 {
            json_btn = json_btn.on_press(ExportMessage::ExportJsonSelected);
        }

        let json_card = container(
            column![
                row![
                    column![
                        text("VER JSON Backup").size(14),
                        text("Passwords remain in the OS keyring and are excluded from backups.")
                            .size(11)
                            .style(|t: &Theme| text::Style {
                                color: Some(VerColors::from_theme(t).text_muted),
                            }),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    json_btn,
                ]
                .spacing(12)
                .align_y(Vertical::Center),
                controls,
                checklist,
            ]
            .spacing(10),
        )
        .padding([12, 14])
        .style(theme::surface_card_container);

        let can_export_rdp =
            focused.is_some_and(|c| matches!(c.protocol, Protocol::Rdp | Protocol::Xrdp));
        let rdp_subtitle = match focused {
            Some(c) if can_export_rdp => {
                format!("Export '{}' as a standard Microsoft .rdp file.", c.name)
            }
            Some(c) => format!(
                "Selected connection '{}' uses {} (only RDP/XRDP can export to .rdp).",
                c.name,
                c.protocol.as_str()
            ),
            None => "Select an RDP or XRDP connection in the sidebar first.".to_string(),
        };

        let mut rdp_btn = button(
            row![icon(IconKind::Export, 14.0), text("Export .rdp…").size(12)]
                .spacing(6)
                .align_y(Vertical::Center),
        )
        .padding([8, 14])
        .style(theme::secondary_button);
        if can_export_rdp {
            rdp_btn = rdp_btn.on_press(ExportMessage::ExportRdpSelected);
        }

        let rdp_card = container(
            row![
                column![
                    text("Standard RDP File (.rdp)").size(14),
                    text(rdp_subtitle).size(11).style(|t: &Theme| text::Style {
                        color: Some(VerColors::from_theme(t).text_muted),
                    }),
                ]
                .spacing(3)
                .width(Length::Fill),
                rdp_btn,
            ]
            .spacing(12)
            .align_y(Vertical::Center),
        )
        .padding([12, 14])
        .style(theme::surface_card_container);

        let body = column![json_card, rdp_card].spacing(12);
        let footer = row![
            space::horizontal(),
            button(text("Close").size(13))
                .on_press(ExportMessage::Close)
                .padding([8, 16])
                .style(theme::secondary_button),
        ];

        modal_overlay(
            "Export Connections",
            body.into(),
            Some(footer.into()),
            560.0,
            ExportMessage::Close,
        )
    }
}
