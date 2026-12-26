use iced::alignment::Vertical;
use iced::widget::{button, column, row, space, text, text_input, toggler};
use iced::{Element, Length, Theme};

use crate::models::Connection;
use crate::ui::components::modal_overlay;
use crate::ui::icons::{colored_icon, muted_icon, IconKind};
use crate::ui::theme::{self, VerColors};

pub fn username_input_id() -> iced::widget::Id {
    iced::widget::Id::new("ver_cred_prompt_username")
}

pub fn password_input_id() -> iced::widget::Id {
    iced::widget::Id::new("ver_cred_prompt_password")
}

#[derive(Debug, Clone)]
pub struct CredentialsPrompt {
    pub connection: Connection,
    pub is_saved_connection: bool,
    pub username: String,
    pub domain: String,
    pub password: String,
    pub show_password: bool,
    pub remember: bool,
}

#[derive(Debug, Clone)]
pub enum CredentialsMessage {
    UsernameChanged(String),
    DomainChanged(String),
    PasswordChanged(String),
    ToggleShowPassword,
    RememberToggled(bool),
    Submit,
    Cancel,
}

impl CredentialsPrompt {
    pub fn new(connection: Connection, is_saved_connection: bool) -> Self {
        let username = connection.username.clone();
        let domain = connection.advanced_settings.rdp_domain.clone();
        Self {
            connection,
            is_saved_connection,
            username,
            domain,
            password: String::new(),
            show_password: false,
            remember: false,
        }
    }

    pub fn initial_focus_id(&self) -> iced::widget::Id {
        if self.username.trim().is_empty() {
            username_input_id()
        } else {
            password_input_id()
        }
    }

    pub fn apply(&mut self, msg: CredentialsMessage) {
        match msg {
            CredentialsMessage::UsernameChanged(v) => self.username = v,
            CredentialsMessage::DomainChanged(v) => self.domain = v,
            CredentialsMessage::PasswordChanged(v) => self.password = v,
            CredentialsMessage::ToggleShowPassword => self.show_password = !self.show_password,
            CredentialsMessage::RememberToggled(v) => self.remember = v,
            CredentialsMessage::Submit | CredentialsMessage::Cancel => {}
        }
    }

    pub fn view(&self) -> Element<'_, CredentialsMessage> {
        let mut body = column![
            text(format!(
                "Enter credentials for '{}' ({}:{}).",
                self.connection.name,
                self.connection.host,
                self.connection.resolve_port()
            ))
            .size(12)
            .style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            }),
            column![
                text("Username").size(12),
                text_input("e.g. Administrator", &self.username)
                    .id(username_input_id())
                    .on_input(CredentialsMessage::UsernameChanged)
                    .on_submit(CredentialsMessage::Submit)
                    .padding([8, 10])
                    .size(13)
                    .style(theme::input_style),
            ]
            .spacing(4),
            column![
                text("Domain (optional)").size(12),
                text_input("e.g. WORKGROUP or CORP", &self.domain)
                    .on_input(CredentialsMessage::DomainChanged)
                    .on_submit(CredentialsMessage::Submit)
                    .padding([8, 10])
                    .size(13)
                    .style(theme::input_style),
            ]
            .spacing(4),
            column![
                text("Password").size(12),
                row![
                    text_input("••••••••", &self.password)
                        .id(password_input_id())
                        .secure(!self.show_password)
                        .on_input(CredentialsMessage::PasswordChanged)
                        .on_submit(CredentialsMessage::Submit)
                        .padding([8, 10])
                        .size(13)
                        .width(Length::Fill)
                        .style(theme::input_style),
                    button(muted_icon(
                        if self.show_password {
                            IconKind::EyeOff
                        } else {
                            IconKind::Eye
                        },
                        15.0,
                    ))
                    .on_press(CredentialsMessage::ToggleShowPassword)
                    .padding([7, 9])
                    .style(theme::secondary_button),
                ]
                .spacing(6)
                .align_y(Vertical::Center),
            ]
            .spacing(4),
        ]
        .spacing(10);

        if self.is_saved_connection {
            body = body.push(
                row![
                    text("Save credentials to this connection & keyring")
                        .size(12)
                        .width(Length::Fill),
                    toggler(self.remember)
                        .on_toggle(CredentialsMessage::RememberToggled)
                        .size(18.0),
                ]
                .spacing(8)
                .align_y(Vertical::Center),
            );
        }

        let footer = row![
            button(text("Cancel").size(13))
                .on_press(CredentialsMessage::Cancel)
                .padding([8, 14])
                .style(theme::ghost_button),
            space::horizontal(),
            button(
                row![
                    colored_icon(IconKind::Play, 13.0, iced::Color::WHITE),
                    text("Connect").size(13)
                ]
                .spacing(6)
                .align_y(Vertical::Center),
            )
            .on_press(CredentialsMessage::Submit)
            .padding([8, 16])
            .style(theme::primary_button),
        ]
        .align_y(Vertical::Center);

        modal_overlay(
            "Authentication Required",
            body.into(),
            Some(footer.into()),
            440.0,
            CredentialsMessage::Cancel,
        )
    }
}
