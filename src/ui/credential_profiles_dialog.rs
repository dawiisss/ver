use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, rule, scrollable, space, text};
use iced::{Element, Length};

use crate::models::{Connection, CredentialProfile};
use crate::ui::components::{entry, info_banner, modal_overlay, password_input};
use crate::ui::icons::{colored_icon, icon, muted_icon, IconKind};
use crate::ui::theme;

#[derive(Debug, Clone)]
pub struct CredentialProfilesDialog {
    pub selected_id: Option<String>,
    pub draft: CredentialProfile,
    pub password: String,
    pub password_loaded: bool,
    pub password_load_failed: bool,
    pub show_password: bool,
    pub is_new: bool,
    pub is_dirty: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum CredentialProfilesMessage {
    Select(String),
    NewProfile,
    NameChanged(String),
    UsernameChanged(String),
    PasswordChanged(String),
    ToggleShowPassword,
    RdpDomainChanged(String),
    SshIdentityFileChanged(String),
    BrowseSshIdentityFile,
    Save,
    Delete(String),
    Close,
}

impl CredentialProfilesDialog {
    pub fn open(profiles: &[CredentialProfile], initial_id: Option<&str>) -> Self {
        let initial = initial_id
            .and_then(|id| profiles.iter().find(|p| p.id == id))
            .or_else(|| profiles.first());

        if let Some(profile) = initial {
            Self {
                selected_id: Some(profile.id.clone()),
                draft: profile.clone(),
                password: String::new(),
                password_loaded: false,
                password_load_failed: false,
                show_password: false,
                is_new: false,
                is_dirty: false,
                error: None,
            }
        } else {
            Self::new_draft()
        }
    }

    pub fn new_draft() -> Self {
        Self {
            selected_id: None,
            draft: CredentialProfile::new(),
            password: String::new(),
            password_loaded: true,
            password_load_failed: false,
            show_password: false,
            is_new: true,
            is_dirty: false,
            error: None,
        }
    }

    pub fn load_profile(&mut self, profile: &CredentialProfile) {
        self.selected_id = Some(profile.id.clone());
        self.draft = profile.clone();
        self.password.clear();
        self.password_loaded = false;
        self.password_load_failed = false;
        self.show_password = false;
        self.is_new = false;
        self.is_dirty = false;
        self.error = None;
    }

    pub fn start_new(&mut self) {
        *self = Self::new_draft();
    }

    pub fn apply(&mut self, msg: CredentialProfilesMessage) {
        self.error = None;
        match msg {
            CredentialProfilesMessage::NameChanged(v) => {
                self.draft.name = v;
                self.is_dirty = true;
            }
            CredentialProfilesMessage::UsernameChanged(v) => {
                self.draft.username = v;
                self.is_dirty = true;
            }
            CredentialProfilesMessage::PasswordChanged(v) => {
                self.password = v;
                self.password_loaded = true;
                self.password_load_failed = false;
                self.is_dirty = true;
            }
            CredentialProfilesMessage::ToggleShowPassword => {
                self.show_password = !self.show_password;
            }
            CredentialProfilesMessage::RdpDomainChanged(v) => {
                self.draft.rdp_domain = v;
                self.is_dirty = true;
            }
            CredentialProfilesMessage::SshIdentityFileChanged(v) => {
                self.draft.ssh_identity_file = v;
                self.is_dirty = true;
            }
            CredentialProfilesMessage::Select(_)
            | CredentialProfilesMessage::NewProfile
            | CredentialProfilesMessage::BrowseSshIdentityFile
            | CredentialProfilesMessage::Save
            | CredentialProfilesMessage::Delete(_)
            | CredentialProfilesMessage::Close => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        profiles: &'a [CredentialProfile],
        connections: &'a [Connection],
    ) -> Element<'a, CredentialProfilesMessage> {
        let mut sorted: Vec<&CredentialProfile> = profiles.iter().collect();
        sorted.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });

        let list_header = row![
            text("Profiles").size(13).font(theme::SEMIBOLD),
            space::horizontal(),
            button(
                row![
                    colored_icon(IconKind::Plus, 13.0, iced::Color::WHITE),
                    text("New").size(12).font(theme::SEMIBOLD)
                ]
                .spacing(4)
                .align_y(Vertical::Center)
            )
            .on_press(CredentialProfilesMessage::NewProfile)
            .padding([5, 9])
            .style(theme::primary_button),
        ]
        .align_y(Vertical::Center);

        let mut list_col = column![].spacing(4);
        if sorted.is_empty() {
            list_col = list_col.push(
                container(
                    text("No shared profiles yet.\nCreate one to reuse credentials across hosts.")
                        .size(12)
                        .style(theme::muted_text),
                )
                .padding([12, 8]),
            );
        } else {
            for profile in sorted {
                let usage = connections
                    .iter()
                    .filter(|c| c.credential_profile_id.as_deref() == Some(profile.id.as_str()))
                    .count();
                let sub = match (profile.username.trim().is_empty(), usage) {
                    (false, 0) => format!("{}  ·  unused", profile.username.trim()),
                    (false, 1) => format!("{}  ·  1 host", profile.username.trim()),
                    (false, n) => format!("{}  ·  {n} hosts", profile.username.trim()),
                    (true, 0) => "Unused".to_string(),
                    (true, 1) => "1 host".to_string(),
                    (true, n) => format!("{n} hosts"),
                };
                let is_selected =
                    !self.is_new && self.selected_id.as_deref() == Some(profile.id.as_str());
                let item = button(
                    row![
                        muted_icon(IconKind::Key, 15.0),
                        column![
                            text(&profile.name).size(13).font(theme::SEMIBOLD),
                            text(sub).size(11).style(theme::muted_text),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center),
                )
                .on_press(CredentialProfilesMessage::Select(profile.id.clone()))
                .padding([8, 10])
                .width(Length::Fill)
                .style(theme::sidebar_row_button(is_selected));
                list_col = list_col.push(item);
            }
        }

        let left_pane = container(
            column![
                list_header,
                rule::horizontal(1),
                scrollable(list_col).height(Length::Fixed(320.0)),
            ]
            .spacing(10),
        )
        .width(Length::Fixed(220.0));

        let password_placeholder = if self.password_loaded {
            "Stored in OS keyring (optional)"
        } else if self.password_load_failed {
            "Keyring unavailable"
        } else {
            "Loading password…"
        };

        let mut form = column![
            text(if self.is_new {
                "New credential profile"
            } else {
                "Edit credential profile"
            })
            .size(14)
            .font(theme::SEMIBOLD),
            column![
                text("Profile name").size(12).style(theme::muted_text),
                entry(
                    "e.g. Corp AD Admin, Homelab Root",
                    &self.draft.name,
                    CredentialProfilesMessage::NameChanged,
                )
                .width(Length::Fill),
            ]
            .spacing(4),
            column![
                text("Username").size(12).style(theme::muted_text),
                entry(
                    "e.g. administrator or root",
                    &self.draft.username,
                    CredentialProfilesMessage::UsernameChanged,
                )
                .width(Length::Fill),
            ]
            .spacing(4),
            column![
                text("Password (RDP / XRDP / VNC / SPICE)")
                    .size(12)
                    .style(theme::muted_text),
                password_input(
                    entry(
                        password_placeholder,
                        &self.password,
                        CredentialProfilesMessage::PasswordChanged,
                    ),
                    self.show_password,
                    CredentialProfilesMessage::ToggleShowPassword,
                    34,
                )
                .width(Length::Fill),
            ]
            .spacing(4),
            column![
                text("RDP Domain (optional)")
                    .size(12)
                    .style(theme::muted_text),
                entry(
                    "e.g. CORP or MicrosoftAccount",
                    &self.draft.rdp_domain,
                    CredentialProfilesMessage::RdpDomainChanged,
                )
                .width(Length::Fill),
            ]
            .spacing(4),
            column![
                text("SSH Identity Key (optional)")
                    .size(12)
                    .style(theme::muted_text),
                row![
                    entry(
                        "~/.ssh/id_ed25519",
                        &self.draft.ssh_identity_file,
                        CredentialProfilesMessage::SshIdentityFileChanged,
                    )
                    .width(Length::Fill),
                    button(
                        row![icon(IconKind::Folder, 14.0), text("Browse").size(12)]
                            .spacing(5)
                            .align_y(Vertical::Center),
                    )
                    .on_press(CredentialProfilesMessage::BrowseSshIdentityFile)
                    .padding([7, 10])
                    .style(theme::secondary_button),
                ]
                .spacing(6)
                .align_y(Vertical::Center),
            ]
            .spacing(4),
            text("Passwords are stored securely in your system keyring and never written to JSON.")
                .size(11)
                .style(theme::muted_text),
        ]
        .spacing(10)
        .width(Length::Fill);

        if let Some(err) = &self.error {
            form = form.push(info_banner(err, true, None));
        }

        let mut form_actions = row![].spacing(8).align_y(Vertical::Center);
        if !self.is_new {
            if let Some(id) = self.selected_id.clone() {
                form_actions = form_actions.push(
                    button(
                        row![icon(IconKind::Trash, 13.0), text("Delete").size(12)]
                            .spacing(5)
                            .align_y(Vertical::Center),
                    )
                    .on_press(CredentialProfilesMessage::Delete(id))
                    .padding([7, 11])
                    .style(theme::danger_button),
                );
            }
        }
        form_actions = form_actions.push(space::horizontal());
        form_actions = form_actions.push(
            button(text("Save Profile").size(13).font(theme::SEMIBOLD))
                .on_press(CredentialProfilesMessage::Save)
                .padding([7, 14])
                .style(if self.is_dirty || self.is_new {
                    theme::primary_button
                } else {
                    theme::secondary_button
                }),
        );
        form = form.push(form_actions);

        let body = row![
            left_pane,
            rule::vertical(1),
            container(form).width(Length::Fill),
        ]
        .spacing(16);

        let footer = row![
            space::horizontal(),
            button(text("Done").size(13))
                .on_press(CredentialProfilesMessage::Close)
                .padding([8, 16])
                .style(theme::secondary_button),
        ];

        modal_overlay(
            "Shared Credential Profiles",
            body.into(),
            Some(footer.into()),
            680.0,
            CredentialProfilesMessage::Close,
        )
    }
}
