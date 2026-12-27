use iced::widget::{button, column, container, row, scrollable, space, text};
use iced::{Alignment, Element, Length, Task};
use iced_aw::Spinner;

use super::components::{modal_overlay, switch_row};
use super::icons::app_logo;
use super::theme;
use super::window::Message;
use crate::updater::{self, Release};

#[derive(Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Installing(String),
    Installed(String),
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum Action {
    Check,
    Checked(Result<Option<Release>, String>),
    Install,
    Installed(Result<(), String>),
    OpenReleases,
    BrowserResult(Result<(), String>),
    CheckOnStartup(bool),
}

fn describe_error(err: anyhow::Error) -> String {
    let Some(http) = err.downcast_ref::<reqwest::Error>() else {
        return err.to_string();
    };
    if http.is_timeout() {
        return "The request timed out. Please try again.".into();
    }
    if let Some(status) = http.status() {
        return format!("GitHub returned {status}. Please try again later.");
    }
    "Could not reach GitHub. Check your internet connection and try again.".into()
}

fn worker<T: Send + 'static>(
    op: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
    done: fn(Result<T, String>) -> Action,
) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(op)
                .await
                .map_err(|_| "The update task stopped unexpectedly.".to_owned())?
                .map_err(describe_error)
        },
        move |result| Message::Updates(done(result)),
    )
}

impl State {
    pub fn update(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Check
                if !matches!(
                    self,
                    Self::Checking | Self::Installing(_) | Self::Installed(_)
                ) =>
            {
                *self = Self::Checking;
                return worker(updater::check, Action::Checked);
            }
            Action::Checked(result) if matches!(self, Self::Checking) => {
                *self = match result {
                    Ok(Some(release)) => Self::Available(release),
                    Ok(None) => Self::Current,
                    Err(err) => Self::Failed(err),
                };
            }
            Action::Install => {
                if let Self::Available(Release {
                    tag,
                    package: Ok(package),
                }) = self
                {
                    let package = package.clone();
                    *self = Self::Installing(tag.clone());
                    return worker(move || package.install(), Action::Installed);
                }
            }
            Action::Installed(result) => {
                if let Self::Installing(tag) = self {
                    *self = match result {
                        Ok(()) => Self::Installed(tag.clone()),
                        Err(err) => Self::Failed(err),
                    };
                }
            }
            Action::OpenReleases => {
                let url = match self {
                    Self::Available(release) => {
                        format!("{}/tag/{}", updater::RELEASES, release.tag)
                    }
                    _ => updater::RELEASES.into(),
                };
                return worker(move || Ok(open::that(url)?), Action::BrowserResult);
            }
            _ => {}
        }
        Task::none()
    }

    pub fn view(&self, startup: bool) -> Element<'_, Message> {
        let mut secondary = ("Release notes", Action::OpenReleases);
        let (title, detail, primary) = match self {
            Self::Idle => (
                "Software updates".into(),
                "Check GitHub for a newer stable version of VER.".into(),
                Some(("Check for updates", Action::Check)),
            ),
            Self::Checking => (
                "Checking for updates…".into(),
                "Looking up the latest stable release on GitHub.".into(),
                None,
            ),
            Self::Current => (
                "You're up to date".into(),
                "No newer stable release is available.".into(),
                Some(("Check again", Action::Check)),
            ),
            Self::Available(release) => {
                let title = format!("VER {} is available", release.tag);
                match &release.package {
                    Ok(p) => (
                        title,
                        format!(
                            "Download {:.1} MB and verify its SHA-256 checksum before replacing {}. Running sessions will stay open.",
                            p.size_mb(), p.path().display()
                        ),
                        Some(("Install update", Action::Install)),
                    ),
                    Err(reason) => {
                        secondary = ("Check again", Action::Check);
                        (title, (*reason).into(), Some(("View release", Action::OpenReleases)))
                    }
                }
            }
            Self::Installing(tag) => (
                format!("Installing VER {tag}…"),
                "Downloading and verifying the package. You can close this dialog and keep working.".into(),
                None,
            ),
            Self::Installed(tag) => (
                format!("VER {tag} is installed"),
                "Close this dialog. When you finish your sessions, press Ctrl+Q to quit VER and reopen it to use the update.".into(),
                None,
            ),
            Self::Failed(err) => (
                "Update unsuccessful".into(), err.clone(), Some(("Try again", Action::Check)),
            ),
        };

        let mut status = row![].spacing(8).align_y(Alignment::Center);
        if matches!(self, Self::Checking | Self::Installing(_)) {
            status = status.push(Spinner::new().width(16).height(16));
        }
        status = status.push(text(title).size(16).font(theme::SEMIBOLD));
        let mut buttons = row![
            button(text(secondary.0).size(13))
                .on_press(Message::Updates(secondary.1))
                .padding([8, 12])
                .style(theme::secondary_button),
            space::horizontal()
        ]
        .align_y(Alignment::Center);
        if let Some((label, action)) = primary {
            buttons = buttons.push(
                button(text(label).size(13).font(theme::SEMIBOLD))
                    .on_press(Message::Updates(action))
                    .padding([8, 14])
                    .style(theme::primary_button),
            );
        }

        let body = column![
            row![
                app_logo(44.0),
                column![
                    text("VER · Very Easy Remote Manager")
                        .size(16)
                        .font(theme::SEMIBOLD),
                    text(concat!(
                        "Version ",
                        env!("CARGO_PKG_VERSION"),
                        "  ·  MIT license"
                    ))
                    .size(12)
                    .style(theme::muted_text),
                ]
                .spacing(3),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
            container(
                column![
                    status,
                    container(scrollable(
                        text(detail)
                            .size(13)
                            .style(theme::muted_text)
                            .wrapping(text::Wrapping::WordOrGlyph)
                    ))
                    .max_height(96),
                    buttons
                ]
                .spacing(12)
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::surface_card_container),
            switch_row(
                "Check for updates on startup",
                Some("You choose when to install."),
                startup,
                |v| Message::Updates(Action::CheckOnStartup(v))
            ),
        ]
        .spacing(18);

        let footer = row![
            space::horizontal(),
            button(text("Close").size(13))
                .on_press(Message::CloseModal)
                .padding([8, 16])
                .style(theme::secondary_button)
        ];
        modal_overlay(
            "About VER & updates",
            body.into(),
            Some(footer.into()),
            500.0,
            Message::CloseModal,
        )
    }
}
