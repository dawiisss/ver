use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, rule, scrollable, space, text};
use iced::{Alignment, Element, Length, Theme};

use crate::ui::components::modal_overlay;
use crate::ui::theme::{self, VerColors};

pub struct ShortcutsDialog;

const SHORTCUTS: &[(&str, &str)] = &[
    ("Quick Connect", "Ctrl + K"),
    ("New Connection", "Ctrl + N"),
    ("Save Connection", "Ctrl + S"),
    ("Search Connections", "Ctrl + F"),
    ("Navigate Connections", "Up / Down"),
    ("Preferences", "Ctrl + ,"),
    ("Network Discovery", "Ctrl + D"),
    ("Import Connections", "Ctrl + I"),
    ("Export Connections", "Ctrl + E"),
    ("Refresh Reachability", "F5 / Ctrl + R"),
    ("Connect Selected", "Enter / Double-Click"),
    ("Pin / Unpin Selected", "Ctrl + P"),
    ("Delete Selected", "Delete"),
    ("Keyboard Shortcuts", "F1 / Ctrl + ?"),
    ("Close Dialog", "Escape"),
    ("Quit VER", "Ctrl + Q"),
];

impl ShortcutsDialog {
    pub fn view<Message: Clone + 'static>(on_close: Message) -> Element<'static, Message> {
        let mut rows = column![].spacing(6);
        for (idx, (label, keys)) in SHORTCUTS.iter().enumerate() {
            rows = rows.push(
                row![
                    text(*label).size(13).width(Length::Fill),
                    container(text(*keys).size(11))
                        .padding([4, 8])
                        .style(theme::surface_card_container),
                ]
                .align_y(Vertical::Center),
            );
            if idx + 1 < SHORTCUTS.len() {
                rows = rows.push(rule::horizontal(1));
            }
        }

        let body = scrollable(rows).height(Length::Fixed(340.0));
        let footer = row![
            space::horizontal(),
            button(text("Close").size(13))
                .on_press(on_close.clone())
                .padding([8, 16])
                .style(theme::secondary_button),
        ];

        modal_overlay(
            "Keyboard Shortcuts",
            body.into(),
            Some(footer.into()),
            460.0,
            on_close,
        )
    }

    pub fn view_about<Message: Clone + 'static>(on_close: Message) -> Element<'static, Message> {
        let body = column![
            text("VER — Very Easy Remote Manager").size(18),
            text(format!("Version {}", env!("CARGO_PKG_VERSION")))
                .size(13)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
            text("Fast, lightweight remote connection manager in Rust & Iced supporting RDP, XRDP, VNC, SSH, and SPICE.")
                .size(13),
            text("License: MIT").size(12).style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            }),
        ]
        .spacing(10)
        .align_x(Alignment::Start);

        let footer = row![
            space::horizontal(),
            button(text("Close").size(13))
                .on_press(on_close.clone())
                .padding([8, 16])
                .style(theme::primary_button),
        ];

        modal_overlay(
            "About VER",
            body.into(),
            Some(footer.into()),
            420.0,
            on_close,
        )
    }
}
