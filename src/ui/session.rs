use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, rule, scrollable, space, text};
use iced::{Alignment, Color, Element, Font, Length, Padding, Theme};
use iced_aw::{Card, Spinner};

use crate::launcher::{self, SshTunnel};
use crate::models::{Connection, Protocol};
use crate::ui::components::{active_badge, failed_badge, info_banner};
use crate::ui::icons::{colored_icon, icon, IconKind};
use crate::ui::theme::{self, VerColors};

const TERMINAL_HANDOFF_WINDOW: std::time::Duration = std::time::Duration::from_secs(3);
const MAX_LOG_CHUNK_BYTES: u64 = 8192;
const MAX_LOG_BYTES: usize = 256 * 1024;
const MAX_LOG_LINES: usize = 2000;

#[derive(Debug, Clone)]
pub enum ExternalSessionEvent {
    Log(String),
    /// `handed_off`: an SSH terminal launcher exited at once after passing the session to an
    /// already running terminal server, so the session can no longer be tracked.
    Exit {
        success: bool,
        exit_code: Option<i32>,
        handed_off: bool,
    },
}

#[derive(Debug, Clone)]
pub struct SessionBusEvent {
    pub conn_id: String,
    pub token: u64,
    pub event: ExternalSessionEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedCertificateInfo {
    pub host_label: String,
    pub cached_cert_path: PathBuf,
    pub new_subject: Option<String>,
    pub new_thumbprint: Option<String>,
    pub old_subject: Option<String>,
    pub old_thumbprint: Option<String>,
}

impl ChangedCertificateInfo {
    /// Detect FreeRDP's changed-certificate error in captured process output.
    pub fn parse_from_log(log: &str) -> Option<Self> {
        let mut cert_path: Option<PathBuf> = None;
        let mut host_label: Option<String> = None;
        let mut new_subject: Option<String> = None;
        let mut new_thumbprint: Option<String> = None;
        let mut old_subject: Option<String> = None;
        let mut old_thumbprint: Option<String> = None;
        let mut section: u8 = 0; // 1 = new, 2 = old

        for line in log.lines() {
            let trimmed = line.trim();
            if let Some(after) = trimmed
                .split_once("Add correct host key in ")
                .map(|(_, r)| r)
            {
                if let Some((path_str, _)) = after.split_once(" to get rid of this message") {
                    let candidate = path_str.trim();
                    if !candidate.is_empty() {
                        cert_path = Some(PathBuf::from(candidate));
                    }
                }
            }
            if let Some(after) = trimmed.strip_prefix("!!!Certificate for ") {
                if let Some((host, _)) = after.split_once(" has changed") {
                    host_label = Some(host.trim().to_string());
                }
            }
            if trimmed.starts_with("New Certificate details:") {
                section = 1;
                continue;
            }
            if trimmed.starts_with("Old Certificate details:") {
                section = 2;
                continue;
            }
            if section != 0 {
                if let Some(val) = trimmed.strip_prefix("Subject:") {
                    let v = val.trim().to_string();
                    if section == 1 {
                        new_subject = Some(v);
                    } else {
                        old_subject = Some(v);
                    }
                } else if let Some(val) = trimmed.strip_prefix("Thumbprint:") {
                    let v = val.trim().to_string();
                    if section == 1 {
                        new_thumbprint = Some(v);
                    } else {
                        old_thumbprint = Some(v);
                    }
                } else if trimmed.is_empty() {
                    section = 0;
                }
            }
        }

        let is_changed = host_label.is_some()
            || log.contains(
                "certificate does not match the certificate used for previous connections",
            );
        if !is_changed {
            return None;
        }

        let cached_cert_path = cert_path?;
        let host_label = host_label.unwrap_or_else(|| {
            cached_cert_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("remote host")
                .to_string()
        });

        Some(Self {
            host_label,
            cached_cert_path,
            new_subject,
            new_thumbprint,
            old_subject,
            old_thumbprint,
        })
    }

    /// Safely remove the cached FreeRDP `.pem` only if it is a regular (non-symlink) file
    /// directly inside `server_dir` (e.g. `~/.config/freerdp/server/`).
    pub fn remove_cached_cert_in(cert_path: &Path, server_dir: &Path) -> Result<(), String> {
        let canonical_dir = std::fs::canonicalize(server_dir)
            .map_err(|e| format!("FreeRDP certificate directory unavailable: {}", e))?;

        let file_name = cert_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Invalid certificate filename".to_string())?;

        if !file_name.ends_with(".pem") || file_name.contains('/') || file_name.contains('\\') {
            return Err("Refusing to remove a non-.pem or unsafe certificate path".to_string());
        }

        let expected = canonical_dir.join(file_name);
        let meta = std::fs::symlink_metadata(&expected)
            .map_err(|e| format!("Cached certificate not found: {}", e))?;
        if !meta.file_type().is_file() {
            return Err("Refusing to remove symlink or non-regular file".to_string());
        }

        let canonical_candidate = std::fs::canonicalize(cert_path)
            .map_err(|e| format!("Could not resolve certificate path: {}", e))?;
        if canonical_candidate != expected {
            return Err("Certificate path is outside FreeRDP's server directory".to_string());
        }

        std::fs::remove_file(&expected)
            .map_err(|e| format!("Failed to remove cached certificate: {}", e))
    }

    pub fn remove_cached_cert(&self) -> Result<(), String> {
        let config_dir = dirs::config_dir()
            .ok_or_else(|| "Could not locate user config directory".to_string())?;
        let server_dir = config_dir.join("freerdp").join("server");
        Self::remove_cached_cert_in(&self.cached_cert_path, &server_dir)
    }
}

#[derive(Debug, Clone)]
pub struct FailedSession {
    pub conn_id: String,
    pub conn_name: String,
    pub reason: String,
    pub log_text: String,
    pub changed_cert: Option<ChangedCertificateInfo>,
}

impl FailedSession {
    pub fn new(conn_id: String, conn_name: String, reason: String, log_text: String) -> Self {
        let changed_cert = ChangedCertificateInfo::parse_from_log(&log_text);
        Self {
            conn_id,
            conn_name,
            reason,
            log_text,
            changed_cert,
        }
    }

    /// Extract the most useful short error line from captured stderr/stdout for toast summaries.
    pub fn summary_line(&self) -> String {
        if let Some(cert) = &self.changed_cert {
            return format!(
                "Host certificate changed for {} — review and trust to reconnect",
                cert.host_label
            );
        }
        self.log_text
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|line| {
                if line.len() > 120 {
                    format!("{}…", &line[..120])
                } else {
                    line.to_string()
                }
            })
            .unwrap_or_else(|| self.reason.clone())
    }
}

#[derive(Clone)]
pub struct ActiveSession {
    pub conn_id: String,
    pub conn_name: String,
    pub token: u64,
    pub child: Arc<Mutex<Option<std::process::Child>>>,
    pub log_text: String,
    pub is_running: Arc<AtomicBool>,
    tunnel: Arc<Mutex<Option<SshTunnel>>>,
}

impl ActiveSession {
    pub fn append_log(&mut self, message: &str) {
        self.log_text.push_str(message);
        if self.log_text.len() > MAX_LOG_BYTES {
            let mut cut = self.log_text.len() - MAX_LOG_BYTES;
            while cut < self.log_text.len() && !self.log_text.is_char_boundary(cut) {
                cut += 1;
            }
            self.log_text.drain(..cut);
        }
        let line_count = self.log_text.lines().count();
        if line_count > MAX_LOG_LINES {
            let to_drop = line_count - MAX_LOG_LINES;
            if let Some((idx, _)) = self
                .log_text
                .match_indices('\n')
                .nth(to_drop.saturating_sub(1))
            {
                self.log_text.drain(..=idx);
            }
        }
    }

    pub fn close_tunnel(&self) {
        let mut active = self.tunnel.lock().unwrap();
        drop(active.take());
    }

    /// Gracefully terminate the child process group (`SIGTERM` then `SIGKILL`) and close any tunnel.
    pub fn disconnect(&self) {
        self.is_running.store(false, Ordering::SeqCst);
        let child_arc = self.child.clone();
        let tunnel_arc = self.tunnel.clone();

        std::thread::spawn(move || {
            let pid = {
                let mut guard = child_arc.lock().unwrap();
                match guard.as_mut() {
                    Some(c) => {
                        let pid = c.id();
                        #[cfg(unix)]
                        {
                            if pid > 1 && c.try_wait().ok().flatten().is_none() {
                                unsafe {
                                    libc::kill(-(pid as i32), libc::SIGTERM);
                                }
                            }
                        }
                        #[cfg(not(unix))]
                        {
                            let _ = c.kill();
                        }
                        Some(pid)
                    }
                    None => None,
                }
            };

            if let Some(pid) = pid {
                #[cfg(not(unix))]
                let _ = pid;
                for _ in 0..15 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    let mut guard = child_arc.lock().unwrap();
                    if let Some(c) = guard.as_mut() {
                        if c.try_wait().ok().flatten().is_some() {
                            break;
                        }
                    } else {
                        break;
                    }
                }

                let mut guard = child_arc.lock().unwrap();
                if let Some(mut c) = guard.take() {
                    if c.try_wait().ok().flatten().is_none() {
                        #[cfg(unix)]
                        {
                            if pid > 1 {
                                unsafe {
                                    libc::kill(-(pid as i32), libc::SIGKILL);
                                }
                            }
                        }
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
            }

            let mut t = tunnel_arc.lock().unwrap();
            drop(t.take());
        });
    }
}

pub struct PendingTunnel {
    pub conn_name: String,
    pub tunnel_host: String,
    pub cancelled: Arc<AtomicBool>,
}

impl PendingTunnel {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

fn stream_output(
    reader: impl std::io::Read,
    conn_id: String,
    token: u64,
    tx: async_channel::Sender<SessionBusEvent>,
) {
    use std::io::{BufRead, BufReader, Read};
    let mut reader = BufReader::new(reader);
    loop {
        let mut chunk = Vec::new();
        match reader
            .by_ref()
            .take(MAX_LOG_CHUNK_BYTES)
            .read_until(b'\n', &mut chunk)
        {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&chunk).into_owned();
                if tx
                    .send_blocking(SessionBusEvent {
                        conn_id: conn_id.clone(),
                        token,
                        event: ExternalSessionEvent::Log(text),
                    })
                    .is_err()
                {
                    break;
                }
            }
        }
    }
}

pub fn launch_viewer(conn: &Connection, pass: &str) -> Result<std::process::Child, String> {
    let pass_opt = Some(pass).filter(|p| !p.is_empty());
    match conn.protocol {
        Protocol::Rdp | Protocol::Xrdp => launcher::launch_rdp(conn, pass_opt),
        Protocol::Ssh => launcher::launch_ssh(conn),
        Protocol::Spice => launcher::launch_spice(conn, pass_opt),
        Protocol::Vnc => launcher::launch_vnc(conn, pass_opt),
    }
}

pub fn launch_viewer_via_tunnel(
    conn: &Connection,
    pass: &str,
    tunnel: &SshTunnel,
) -> Result<std::process::Child, String> {
    if matches!(conn.protocol, Protocol::Rdp | Protocol::Xrdp) {
        launcher::launch_rdp_with_proxy(
            conn,
            Some(pass).filter(|p| !p.is_empty()),
            Some(tunnel.local_port),
        )
    } else {
        let mut local = conn.clone();
        local.host = "127.0.0.1".into();
        local.port = tunnel.local_port;
        launch_viewer(&local, pass)
    }
}

/// Start background output readers and process-exit monitor for an already-spawned viewer child.
pub fn start_tracking(
    mut child: std::process::Child,
    mut tunnel: Option<SshTunnel>,
    conn: &Connection,
    token: u64,
    tx: async_channel::Sender<SessionBusEvent>,
) -> ActiveSession {
    let conn_id = conn.id.clone();
    let is_ssh = conn.protocol == Protocol::Ssh;
    let is_running = Arc::new(AtomicBool::new(true));

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let tunnel_stderr = tunnel.as_mut().and_then(SshTunnel::take_stderr);

    let child_arc = Arc::new(Mutex::new(Some(child)));
    let tunnel_arc = Arc::new(Mutex::new(tunnel));

    let mut reader_handles = Vec::new();
    if let Some(stdout) = stdout_pipe {
        let id = conn_id.clone();
        let tx_out = tx.clone();
        reader_handles.push(std::thread::spawn(move || {
            stream_output(stdout, id, token, tx_out)
        }));
    }
    if let Some(stderr) = stderr_pipe {
        let id = conn_id.clone();
        let tx_err = tx.clone();
        reader_handles.push(std::thread::spawn(move || {
            stream_output(stderr, id, token, tx_err)
        }));
    }
    if let Some(stderr) = tunnel_stderr {
        let id = conn_id.clone();
        let tx_tun = tx.clone();
        reader_handles.push(std::thread::spawn(move || {
            stream_output(stderr, id, token, tx_tun)
        }));
    }

    let child_wait = child_arc.clone();
    let running_wait = is_running.clone();
    let tunnel_wait = tunnel_arc.clone();
    let id_wait = conn_id.clone();
    let started = std::time::Instant::now();

    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if !running_wait.load(Ordering::SeqCst) {
            break;
        }
        let exit = {
            let mut opt = child_wait.lock().unwrap();
            match opt.as_mut() {
                Some(c) => match c.try_wait() {
                    Ok(Some(status)) => Some((status.success(), status.code())),
                    _ => None,
                },
                None => break,
            }
        };
        if let Some((success, exit_code)) = exit {
            running_wait.store(false, Ordering::SeqCst);
            {
                let mut t = tunnel_wait.lock().unwrap();
                drop(t.take());
            }
            // Wait for stdout/stderr readers to flush any final error lines before emitting Exit.
            for handle in reader_handles {
                let _ = handle.join();
            }
            let handed_off = is_ssh && success && started.elapsed() < TERMINAL_HANDOFF_WINDOW;
            let _ = tx.send_blocking(SessionBusEvent {
                conn_id: id_wait,
                token,
                event: ExternalSessionEvent::Exit {
                    success,
                    exit_code,
                    handed_off,
                },
            });
            break;
        }
    });

    ActiveSession {
        conn_id,
        conn_name: conn.name.clone(),
        token,
        child: child_arc,
        log_text: String::new(),
        is_running,
        tunnel: tunnel_arc,
    }
}

#[derive(Debug, Clone)]
pub enum SessionViewMessage {
    BackToEditor,
    Disconnect(String),
    CancelTunnel(String),
    Retry(String),
    TrustNewCertAndRetry(String),
    CopyLog(String),
}

pub fn view_active_session<'a>(session: &'a ActiveSession) -> Element<'a, SessionViewMessage> {
    let header = row![
        column![
            row![
                text(format!("Active Session: {}", session.conn_name)).size(20),
                active_badge(),
            ]
            .spacing(10)
            .align_y(Vertical::Center),
            text("External viewer is running. Process output is captured below.")
                .size(12)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
        ]
        .spacing(4),
        space::horizontal(),
        row![
            button(
                row![icon(IconKind::Copy, 14.0), text("Copy Log").size(12)]
                    .spacing(5)
                    .align_y(Vertical::Center)
            )
            .on_press(SessionViewMessage::CopyLog(session.log_text.clone()))
            .padding([8, 12])
            .style(theme::secondary_button),
            button(
                row![icon(IconKind::Close, 14.0), text("Edit Settings").size(13)]
                    .spacing(6)
                    .align_y(Vertical::Center)
            )
            .on_press(SessionViewMessage::BackToEditor)
            .padding([8, 14])
            .style(theme::secondary_button),
            button(
                row![
                    colored_icon(IconKind::Stop, 14.0, Color::WHITE),
                    text("Disconnect").size(13)
                ]
                .spacing(6)
                .align_y(Vertical::Center)
            )
            .on_press(SessionViewMessage::Disconnect(session.conn_id.clone()))
            .padding([8, 14])
            .style(theme::danger_button),
        ]
        .spacing(8),
    ]
    .align_y(Vertical::Center);

    let log_content = if session.log_text.is_empty() {
        "Waiting for session output…"
    } else {
        session.log_text.as_str()
    };

    let log_box = container(
        scrollable(
            container(text(log_content).font(Font::MONOSPACE).size(12))
                .width(Length::Fill)
                .padding(14),
        )
        .anchor_bottom()
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::terminal_box_container);

    container(
        column![header, log_box]
            .spacing(16)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .max_width(900)
    .width(Length::Fill)
    .height(Length::Fill)
    .padding([20, 24])
    .into()
}

pub fn view_failed_session<'a>(failed: &'a FailedSession) -> Element<'a, SessionViewMessage> {
    let header = row![
        column![
            row![
                text(format!("Connection Failed: {}", failed.conn_name)).size(20),
                failed_badge(),
            ]
            .spacing(10)
            .align_y(Vertical::Center),
            text("Review the error details and process output below.")
                .size(12)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
        ]
        .spacing(4),
        space::horizontal(),
        row![
            button(
                row![icon(IconKind::Copy, 14.0), text("Copy Log").size(12)]
                    .spacing(5)
                    .align_y(Vertical::Center)
            )
            .on_press(SessionViewMessage::CopyLog(if failed.log_text.is_empty() {
                failed.reason.clone()
            } else {
                format!("{}\n\n{}", failed.reason, failed.log_text)
            }))
            .padding([8, 12])
            .style(theme::secondary_button),
            button(
                row![icon(IconKind::Close, 14.0), text("Edit Settings").size(13)]
                    .spacing(6)
                    .align_y(Vertical::Center)
            )
            .on_press(SessionViewMessage::BackToEditor)
            .padding([8, 14])
            .style(theme::secondary_button),
            button(
                row![
                    colored_icon(IconKind::Play, 14.0, Color::WHITE),
                    text("Retry").size(13)
                ]
                .spacing(6)
                .align_y(Vertical::Center)
            )
            .on_press(SessionViewMessage::Retry(failed.conn_id.clone()))
            .padding([8, 14])
            .style(theme::primary_button),
        ]
        .spacing(8),
    ]
    .align_y(Vertical::Center);

    let banner = info_banner(&failed.reason, true, None);

    let log_content = if failed.log_text.trim().is_empty() {
        "No additional output was written by the remote client process."
    } else {
        failed.log_text.as_str()
    };

    let log_box = container(
        scrollable(
            container(text(log_content).font(Font::MONOSPACE).size(12))
                .width(Length::Fill)
                .padding(14),
        )
        .anchor_bottom()
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::terminal_box_container);

    let mut content = column![header, banner]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);

    if let Some(cert) = &failed.changed_cert {
        let mut cert_details = column![
            text(format!(
                "The TLS certificate presented by {} does not match the previously trusted certificate.",
                cert.host_label
            ))
            .size(13),
            text("Only trust the new certificate if this change is expected (for example, an OS reinstall or a different machine at this IP).")
                .size(12)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
        ]
        .spacing(6);

        if cert.old_subject.is_some() || cert.old_thumbprint.is_some() {
            cert_details = cert_details.push(rule::horizontal(1));
            cert_details = cert_details.push(
                text(format!(
                    "Previous: {}",
                    cert.old_subject.as_deref().unwrap_or("Unknown")
                ))
                .size(12),
            );
            if let Some(fp) = &cert.old_thumbprint {
                cert_details = cert_details.push(
                    text(format!("Fingerprint: {}", fp))
                        .font(Font::MONOSPACE)
                        .size(11)
                        .style(|t: &Theme| text::Style {
                            color: Some(VerColors::from_theme(t).text_muted),
                        }),
                );
            }
        }

        if cert.new_subject.is_some() || cert.new_thumbprint.is_some() {
            cert_details = cert_details.push(rule::horizontal(1));
            cert_details = cert_details.push(
                text(format!(
                    "New: {}",
                    cert.new_subject.as_deref().unwrap_or("Unknown")
                ))
                .size(12),
            );
            if let Some(fp) = &cert.new_thumbprint {
                cert_details = cert_details.push(
                    text(format!("Fingerprint: {}", fp))
                        .font(Font::MONOSPACE)
                        .size(11)
                        .style(|t: &Theme| text::Style {
                            color: Some(VerColors::from_theme(t).text_muted),
                        }),
                );
            }
        }

        let cert_footer = row![
            text(format!("Cached key: {}", cert.cached_cert_path.display()))
                .size(11)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                })
                .width(Length::Fill),
            button(
                row![
                    colored_icon(IconKind::Check, 14.0, Color::WHITE),
                    text("Trust New Certificate & Retry").size(12),
                ]
                .spacing(6)
                .align_y(Vertical::Center),
            )
            .on_press(SessionViewMessage::TrustNewCertAndRetry(
                failed.conn_id.clone(),
            ))
            .padding([7, 14])
            .style(theme::danger_button),
        ]
        .spacing(10)
        .align_y(Vertical::Center);

        let cert_card = Card::new(text("Host Certificate Changed").size(14), cert_details)
            .foot(cert_footer)
            .width(Length::Fill)
            .padding_head(Padding::from([10, 14]))
            .padding_body(Padding::from([12, 14]))
            .padding_foot(Padding::from([10, 14]))
            .style(theme::settings_card_style);

        content = content.push(cert_card);
    }

    content = content.push(log_box);

    container(content)
        .max_width(900)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([20, 24])
        .into()
}

pub fn view_pending_tunnel<'a>(
    conn_id: &'a str,
    pending: &'a PendingTunnel,
) -> Element<'a, SessionViewMessage> {
    let body = column![
        Spinner::new()
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0)),
        text(format!("Opening SSH tunnel for {}", pending.conn_name)).size(18),
        text(format!("Connecting via {}…", pending.tunnel_host))
            .size(13)
            .style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            }),
        row![
            button(text("Back to Editor").size(13))
                .on_press(SessionViewMessage::BackToEditor)
                .padding([8, 14])
                .style(theme::secondary_button),
            button(text("Cancel Tunnel").size(13))
                .on_press(SessionViewMessage::CancelTunnel(conn_id.to_string()))
                .padding([8, 14])
                .style(theme::danger_button),
        ]
        .spacing(10),
    ]
    .spacing(14)
    .align_x(Alignment::Center);

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_freerdp_changed_certificate_log() {
        let log = "\
[18:52:03:503] [ERROR][com.freerdp.crypto] - [tls_print_certificate_error]: Add correct host key in /home/user/.config/freerdp/server/192.168.50.5_3389.pem to get rid of this message.
!!!Certificate for 192.168.50.5:3389 (RDP-Server) has changed!!!

New Certificate details:
\tCommon Name: DESKTOP-VM5P25T
\tSubject:     CN = DESKTOP-VM5P25T
\tThumbprint:  dd:75:49:0f:c1:57

Old Certificate details:
\tSubject:     CN = GNOME, C = US
\tThumbprint:  f9:7e:60:dc:7c:f5
";
        let info = ChangedCertificateInfo::parse_from_log(log).expect("should detect changed cert");
        assert_eq!(info.host_label, "192.168.50.5:3389 (RDP-Server)");
        assert_eq!(
            info.cached_cert_path,
            PathBuf::from("/home/user/.config/freerdp/server/192.168.50.5_3389.pem")
        );
        assert_eq!(info.new_subject.as_deref(), Some("CN = DESKTOP-VM5P25T"));
        assert_eq!(info.new_thumbprint.as_deref(), Some("dd:75:49:0f:c1:57"));
        assert_eq!(info.old_subject.as_deref(), Some("CN = GNOME, C = US"));
        assert_eq!(info.old_thumbprint.as_deref(), Some("f9:7e:60:dc:7c:f5"));
    }

    #[test]
    fn remove_cached_cert_rejects_outside_and_non_pem_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let server_dir = dir.path().join("server");
        std::fs::create_dir_all(&server_dir).unwrap();

        let outside_pem = dir.path().join("outside.pem");
        std::fs::write(&outside_pem, "secret").unwrap();
        assert!(ChangedCertificateInfo::remove_cached_cert_in(&outside_pem, &server_dir).is_err());
        assert!(outside_pem.exists());

        let traversal = server_dir.join("..").join("outside.pem");
        assert!(ChangedCertificateInfo::remove_cached_cert_in(&traversal, &server_dir).is_err());
        assert!(outside_pem.exists());

        let non_pem = server_dir.join("notes.txt");
        std::fs::write(&non_pem, "keep").unwrap();
        assert!(ChangedCertificateInfo::remove_cached_cert_in(&non_pem, &server_dir).is_err());
        assert!(non_pem.exists());

        #[cfg(unix)]
        {
            let link = server_dir.join("evil.pem");
            std::os::unix::fs::symlink(&outside_pem, &link).unwrap();
            assert!(ChangedCertificateInfo::remove_cached_cert_in(&link, &server_dir).is_err());
            assert!(outside_pem.exists());
        }

        let valid = server_dir.join("192.168.50.5_3389.pem");
        std::fs::write(&valid, "old-cert").unwrap();
        ChangedCertificateInfo::remove_cached_cert_in(&valid, &server_dir).unwrap();
        assert!(!valid.exists());
    }
}
