use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, rule, scrollable, space, text};
use iced::{Element, Length};

use crate::ui::components::modal_overlay;
use crate::ui::theme;

pub struct ShortcutsDialog;

const SHORTCUTS: &[(&str, &str)] = &[
    ("Quick Connect", "Ctrl + K"),
    ("New Connection", "Ctrl + N"),
    ("Save Connection", "Ctrl + S"),
    ("Search Connections", "Ctrl + F"),
    ("Select First Search Result", "Enter in search"),
    ("Move Between Fields", "Tab / Shift + Tab"),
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
    ("Close Dialog or Clear Search", "Escape"),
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
}
