use std::path::PathBuf;

use iced::alignment::Vertical;
use iced::widget::{button, column, container, pick_list, row, scrollable, space, text};
use iced::{Element, Length, Theme};

use crate::importers::{
    import_connections_json, import_rdp_file, import_remmina_file, import_ssh_config_file,
    scan_remmina_profiles, ImportConflictStrategy,
};
use crate::models::Connection;
use crate::ui::components::{info_banner, modal_overlay, protocol_pill};
use crate::ui::icons::{icon, IconKind};
use crate::ui::theme::{self, VerColors};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    Skip,
    Overwrite,
    Rename,
}

impl ConflictChoice {
    pub const ALL: &'static [Self] = &[Self::Skip, Self::Overwrite, Self::Rename];

    pub fn to_strategy(self) -> ImportConflictStrategy {
        match self {
            Self::Skip => ImportConflictStrategy::SkipDuplicates,
            Self::Overwrite => ImportConflictStrategy::Overwrite,
            Self::Rename => ImportConflictStrategy::RenameWithSuffix,
        }
    }
}

impl std::fmt::Display for ConflictChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Skip => write!(f, "Skip duplicates"),
            Self::Overwrite => write!(f, "Overwrite existing"),
            Self::Rename => write!(f, "Rename imported"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ImportDialog {
    pub staged: Vec<Connection>,
    pub conflict: ConflictChoice,
    pub status: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ImportMessage {
    ScanRemmina,
    ScanSshConfig,
    BrowseFile,
    FilesPicked(Vec<PathBuf>),
    ConflictChanged(ConflictChoice),
    ClearStaged,
    CommitImport,
    Close,
}

impl Default for ImportDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl ImportDialog {
    pub fn new() -> Self {
        Self {
            staged: Vec::new(),
            conflict: ConflictChoice::Skip,
            status: None,
            error: None,
        }
    }

    pub fn scan_remmina(&mut self) {
        self.error = None;
        let results = scan_remmina_profiles();
        let mut added = 0;
        let mut errs = 0;
        for (_, res) in results {
            match res {
                Ok(conn) => {
                    self.staged.push(conn);
                    added += 1;
                }
                Err(_) => errs += 1,
            }
        }
        self.status = Some(if added == 0 && errs == 0 {
            "No Remmina profiles found in ~/.local/share/remmina.".to_string()
        } else {
            format!("Loaded {} Remmina profile(s) ({} skipped).", added, errs)
        });
    }

    pub fn scan_ssh_config(&mut self) {
        self.error = None;
        let Some(home) = dirs::home_dir() else {
            self.error = Some("Could not determine home directory".to_string());
            return;
        };
        let path = home.join(".ssh").join("config");
        if !path.exists() {
            self.status = Some("No ~/.ssh/config file found.".to_string());
            return;
        }
        match import_ssh_config_file(&path) {
            Ok(conns) => {
                let count = conns.len();
                self.staged.extend(conns);
                self.status = Some(format!("Loaded {} host(s) from ~/.ssh/config.", count));
            }
            Err(err) => self.error = Some(format!("Failed to parse ~/.ssh/config: {}", err)),
        }
    }

    pub fn load_files(&mut self, paths: Vec<PathBuf>) {
        self.error = None;
        let mut loaded = 0;
        let mut last_err = None;
        for path in paths {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let res: Result<Vec<Connection>, String> = match ext.as_str() {
                "json" => std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|s| import_connections_json(&s).map_err(|e| e.to_string())),
                "rdp" => import_rdp_file(&path)
                    .map(|c| vec![c])
                    .map_err(|e| e.to_string()),
                "remmina" => import_remmina_file(&path)
                    .map(|c| vec![c])
                    .map_err(|e| e.to_string()),
                _ => import_ssh_config_file(&path).map_err(|e| e.to_string()),
            };
            match res {
                Ok(conns) => {
                    loaded += conns.len();
                    self.staged.extend(conns);
                }
                Err(e) => last_err = Some(format!("{}: {}", path.display(), e)),
            }
        }
        if loaded > 0 {
            self.status = Some(format!("Loaded {} connection(s) from file(s).", loaded));
        }
        if let Some(err) = last_err {
            self.error = Some(err);
        }
    }

    pub fn view(&self) -> Element<'_, ImportMessage> {
        let mut sources = row![].spacing(8);

        #[cfg(not(windows))]
        {
            sources = sources.push(
                button(text("Scan Remmina").size(12))
                    .on_press(ImportMessage::ScanRemmina)
                    .padding([7, 12])
                    .style(theme::secondary_button),
            );
        }

        let ssh_btn_label = if cfg!(windows) {
            "Scan %USERPROFILE%\\.ssh\\config"
        } else {
            "Scan ~/.ssh/config"
        };
        sources = sources
            .push(
                button(text(ssh_btn_label).size(12))
                    .on_press(ImportMessage::ScanSshConfig)
                    .padding([7, 12])
                    .style(theme::secondary_button),
            )
            .push(
                button(
                    row![icon(IconKind::Folder, 13.0), text("Browse Files…").size(12)]
                        .spacing(5)
                        .align_y(Vertical::Center),
                )
                .on_press(ImportMessage::BrowseFile)
                .padding([7, 12])
                .style(theme::secondary_button),
            );

        let conflict_row = row![
            text("On Conflict").size(12),
            pick_list(
                ConflictChoice::ALL,
                Some(self.conflict),
                ImportMessage::ConflictChanged,
            )
            .padding([6, 10])
            .text_size(12)
            .style(theme::pick_list_style),
            space::horizontal(),
            if !self.staged.is_empty() {
                Element::from(
                    button(text("Clear").size(12))
                        .on_press(ImportMessage::ClearStaged)
                        .padding([6, 10])
                        .style(theme::ghost_button),
                )
            } else {
                Element::from(space().width(Length::Fixed(0.0)))
            }
        ]
        .spacing(10)
        .align_y(Vertical::Center);

        let intro = if cfg!(windows) {
            "Import connections from OpenSSH config, .rdp files, Remmina profiles, or VER JSON backups."
        } else {
            "Import connections from Remmina, OpenSSH config, .rdp files, or VER JSON backups."
        };

        let mut body = column![
            text(intro).size(12).style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            }),
            sources,
            conflict_row,
        ]
        .spacing(10);

        if let Some(err) = &self.error {
            body = body.push(info_banner(err, true, None));
        } else if let Some(status) = &self.status {
            body = body.push(text(status).size(12).style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            }));
        }

        let preview: Element<'_, ImportMessage> = if self.staged.is_empty() {
            container(
                text("No connections staged for import yet.")
                    .size(13)
                    .style(|t: &Theme| text::Style {
                        color: Some(VerColors::from_theme(t).text_muted),
                    }),
            )
            .padding(24)
            .center_x(Length::Fill)
            .into()
        } else {
            let mut list = column![].spacing(6);
            for conn in &self.staged {
                list = list.push(
                    container(
                        row![
                            text(&conn.name).size(13).width(Length::Fill),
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
                    .padding([7, 10])
                    .style(theme::surface_card_container),
                );
            }
            scrollable(list).height(Length::Fixed(220.0)).into()
        };

        body = body.push(preview);

        let mut commit_btn = button(text(format!("Import ({})", self.staged.len())).size(13))
            .padding([8, 16])
            .style(theme::primary_button);
        if !self.staged.is_empty() {
            commit_btn = commit_btn.on_press(ImportMessage::CommitImport);
        }

        let footer = row![
            button(text("Cancel").size(13))
                .on_press(ImportMessage::Close)
                .padding([8, 14])
                .style(theme::ghost_button),
            space::horizontal(),
            commit_btn,
        ]
        .align_y(Vertical::Center);

        modal_overlay(
            "Import Connections",
            body.into(),
            Some(footer.into()),
            560.0,
            ImportMessage::Close,
        )
    }
}
