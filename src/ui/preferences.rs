use iced::widget::{button, column, row, space, text};
use iced::Element;

use crate::models::{AppConfig, Protocol, VncColorLevel};
use crate::ui::components::{combo_row, modal_overlay, settings_card, switch_row};
use crate::ui::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: &'static [Self] = &[Self::System, Self::Light, Self::Dark];

    pub fn from_config(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::System => "default",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

impl std::fmt::Display for ThemeChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::System => write!(f, "System Default"),
            Self::Light => write!(f, "Light"),
            Self::Dark => write!(f, "Dark"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PreferencesMessage {
    ThemeChanged(ThemeChoice),
    DefaultProtocolChanged(Protocol),
    AutoConnectLastToggled(bool),
    DefaultVncColorChanged(VncColorLevel),
    Updates,
    Close,
}

pub struct PreferencesWindow;

impl PreferencesWindow {
    pub fn view(config: &AppConfig) -> Element<'_, PreferencesMessage> {
        let appearance = settings_card(
            "Appearance",
            None,
            vec![combo_row(
                "Color Theme",
                Some("Follow system preference or force light/dark mode"),
                ThemeChoice::ALL,
                Some(ThemeChoice::from_config(&config.theme)),
                PreferencesMessage::ThemeChanged,
            )],
        );

        let defaults = settings_card(
            "Connection Defaults",
            None,
            vec![
                combo_row(
                    "Default Protocol",
                    Some("Pre-selected protocol for new and quick connections"),
                    Protocol::ALL,
                    Some(config.default_protocol),
                    PreferencesMessage::DefaultProtocolChanged,
                ),
                combo_row(
                    "Default VNC Color Level",
                    None,
                    VncColorLevel::ALL,
                    Some(config.default_vnc_color_level),
                    PreferencesMessage::DefaultVncColorChanged,
                ),
                switch_row(
                    "Auto-Connect Last Session",
                    Some("Automatically reconnect to the last launched host on startup"),
                    config.auto_connect_last,
                    PreferencesMessage::AutoConnectLastToggled,
                ),
            ],
        );

        let body = column![appearance, defaults].spacing(14);
        let footer = row![
            button(text("Software updates").size(13))
                .on_press(PreferencesMessage::Updates)
                .padding([8, 12])
                .style(theme::secondary_button),
            space::horizontal(),
            button(text("Done").size(13))
                .on_press(PreferencesMessage::Close)
                .padding([8, 16])
                .style(theme::primary_button),
        ];

        modal_overlay(
            "Preferences",
            body.into(),
            Some(footer.into()),
            520.0,
            PreferencesMessage::Close,
        )
    }
}
