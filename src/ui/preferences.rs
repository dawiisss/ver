use iced::widget::{button, column, pick_list, row, scrollable, space, text};
use iced::{Element, Length};

use crate::launcher::TERMINAL_CANDIDATES;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalChoice {
    Auto,
    Named(String),
}

impl TerminalChoice {
    pub fn from_config(value: &str) -> Self {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            Self::Auto
        } else {
            Self::Named(trimmed.to_string())
        }
    }

    pub fn as_config_str(&self) -> &str {
        match self {
            Self::Auto => "",
            Self::Named(name) => name.as_str(),
        }
    }

    pub fn options_for(current: &str) -> Vec<Self> {
        let mut opts = vec![Self::Auto];
        for &term in TERMINAL_CANDIDATES {
            opts.push(Self::Named(term.to_string()));
        }
        #[cfg(unix)]
        for extra in ["kitty", "ghostty"] {
            if !opts.iter().any(|o| o.as_config_str() == extra) {
                opts.push(Self::Named(extra.to_string()));
            }
        }
        let cur = current.trim();
        if !cur.is_empty() && !opts.iter().any(|o| o.as_config_str() == cur) {
            opts.push(Self::Named(cur.to_string()));
        }
        opts
    }
}

impl std::fmt::Display for TerminalChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto => write!(f, "Auto-detect"),
            Self::Named(name) => write!(f, "{name}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeIntervalChoice {
    Manual,
    Seconds30,
    Minutes1,
    Minutes5,
}

impl ProbeIntervalChoice {
    pub const ALL: &'static [Self] = &[
        Self::Manual,
        Self::Seconds30,
        Self::Minutes1,
        Self::Minutes5,
    ];

    pub fn from_secs(secs: u64) -> Self {
        match secs {
            0 => Self::Manual,
            1..=45 => Self::Seconds30,
            46..=180 => Self::Minutes1,
            _ => Self::Minutes5,
        }
    }

    pub fn as_secs(self) -> u64 {
        match self {
            Self::Manual => 0,
            Self::Seconds30 => 30,
            Self::Minutes1 => 60,
            Self::Minutes5 => 300,
        }
    }
}

impl std::fmt::Display for ProbeIntervalChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Manual => write!(f, "Manual only"),
            Self::Seconds30 => write!(f, "Every 30 seconds"),
            Self::Minutes1 => write!(f, "Every 1 minute"),
            Self::Minutes5 => write!(f, "Every 5 minutes"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PreferencesMessage {
    ThemeChanged(ThemeChoice),
    DefaultProtocolChanged(Protocol),
    AutoConnectLastToggled(bool),
    DefaultVncColorChanged(VncColorLevel),
    PreferredTerminalChanged(TerminalChoice),
    CloseToTrayToggled(bool),
    ProbeOnStartupToggled(bool),
    ProbeIntervalChanged(ProbeIntervalChoice),
    ManageCredentials,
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

        let terminal_options = TerminalChoice::options_for(&config.preferred_terminal);
        let terminal_row = row![
            crate::ui::components::label_with_subtitle(
                "Preferred SSH Terminal",
                Some("Terminal emulator used when launching SSH connections"),
            ),
            pick_list(
                terminal_options,
                Some(TerminalChoice::from_config(&config.preferred_terminal)),
                PreferencesMessage::PreferredTerminalChanged,
            )
            .padding([6, 10])
            .text_size(13)
            .width(Length::FillPortion(3))
            .style(theme::pick_list_style),
        ]
        .spacing(12)
        .align_y(iced::alignment::Vertical::Center)
        .into();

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
                terminal_row,
                switch_row(
                    "Auto-Connect Last Session",
                    Some("Automatically reconnect to the last launched host on startup"),
                    config.auto_connect_last,
                    PreferencesMessage::AutoConnectLastToggled,
                ),
            ],
        );

        let behavior = settings_card(
            "Window & Reachability",
            None,
            vec![
                switch_row(
                    "Close Window to System Tray",
                    Some("Hide VER to the tray on close; disable to quit when closing the window"),
                    config.close_to_tray,
                    PreferencesMessage::CloseToTrayToggled,
                ),
                switch_row(
                    "Probe Reachability on Startup",
                    Some("Automatically check whether saved hosts are reachable when VER opens"),
                    config.probe_on_startup,
                    PreferencesMessage::ProbeOnStartupToggled,
                ),
                combo_row(
                    "Periodic Reachability Probe",
                    Some("Automatically refresh host online status in the background"),
                    ProbeIntervalChoice::ALL,
                    Some(ProbeIntervalChoice::from_secs(config.probe_interval_secs)),
                    PreferencesMessage::ProbeIntervalChanged,
                ),
            ],
        );

        let body = scrollable(column![appearance, defaults, behavior].spacing(14).padding(
            iced::Padding {
                right: 10.0,
                ..iced::Padding::ZERO
            },
        ))
        .height(Length::Fixed(430.0));

        let footer = row![
            button(text("Credential profiles").size(13))
                .on_press(PreferencesMessage::ManageCredentials)
                .padding([8, 12])
                .style(theme::secondary_button),
            button(text("Software updates").size(13))
                .on_press(PreferencesMessage::Updates)
                .padding([8, 12])
                .style(theme::secondary_button),
            space::horizontal(),
            button(text("Done").size(13))
                .on_press(PreferencesMessage::Close)
                .padding([8, 16])
                .style(theme::primary_button),
        ]
        .spacing(8);

        modal_overlay(
            "Preferences",
            body.into(),
            Some(footer.into()),
            560.0,
            PreferencesMessage::Close,
        )
    }
}
