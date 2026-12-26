use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use iced::alignment::Vertical;
use iced::widget::{
    button, column, container, pick_list, row, scrollable, space, text, text_input,
};
use iced::{Element, Length, Theme};
use iced_aw::Spinner;

use crate::models::{Connection, Protocol};
use crate::network::{local_ipv4_subnets, Ipv4Subnet};
use crate::ui::components::{modal_overlay, protocol_pill};
use crate::ui::icons::{icon, IconKind};
use crate::ui::theme::{self, VerColors};

#[derive(Debug, Clone)]
pub enum ScanEvent {
    Service(DiscoveredService),
    Progress(usize, usize),
    Complete,
}

#[derive(Debug, Clone)]
pub struct DiscoveredService {
    pub name: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
}

#[derive(Default, Debug, Clone)]
pub struct DiscoveryDialog {
    pub discovered_services: Vec<DiscoveredService>,
}

impl DiscoveryDialog {
    pub fn new() -> Self {
        Self {
            discovered_services: Vec::new(),
        }
    }

    pub fn add_service(&mut self, service: DiscoveredService) {
        self.discovered_services.push(service);
    }

    pub fn is_service_in_connections(
        service: &DiscoveredService,
        connections: &[Connection],
    ) -> bool {
        connections
            .iter()
            .any(|conn| Self::matches_connection(service, conn))
    }

    pub fn filter_unadded(&self, connections: &[Connection]) -> Vec<DiscoveredService> {
        self.discovered_services
            .iter()
            .filter(|s| !Self::is_service_in_connections(s, connections))
            .cloned()
            .collect()
    }

    pub fn matches_connection(service: &DiscoveredService, conn: &Connection) -> bool {
        let (conn_host, conn_port) =
            crate::importers::parse_host_port(&conn.host, conn.resolve_port());
        let (serv_host, serv_port) = crate::importers::parse_host_port(&service.host, service.port);

        let network_match = Self::protocol_matches(conn.protocol, &service.protocol)
            && conn_port == serv_port
            && Self::hosts_match(&conn_host, &serv_host);

        let name_match = !conn.name.trim().is_empty()
            && !service.name.trim().is_empty()
            && conn.name.trim().eq_ignore_ascii_case(service.name.trim())
            && Self::protocol_matches(conn.protocol, &service.protocol);

        network_match || name_match
    }

    pub fn services_match(s1: &DiscoveredService, s2: &DiscoveredService) -> bool {
        let (h1, p1) = crate::importers::parse_host_port(&s1.host, s1.port);
        let (h2, p2) = crate::importers::parse_host_port(&s2.host, s2.port);

        s1.protocol.trim().eq_ignore_ascii_case(s2.protocol.trim())
            && p1 == p2
            && Self::hosts_match(&h1, &h2)
    }

    pub fn protocol_matches(conn_proto: Protocol, service_proto: &str) -> bool {
        let s = service_proto.trim().to_ascii_lowercase();
        match conn_proto {
            Protocol::Rdp | Protocol::Xrdp => s == "rdp" || s == "xrdp",
            Protocol::Vnc => s == "vnc",
            Protocol::Ssh => s == "ssh",
            Protocol::Spice => s == "spice",
        }
    }

    pub fn hosts_match(h1: &str, h2: &str) -> bool {
        let t1 = h1.trim();
        let t2 = h2.trim();
        if t1.is_empty() || t2.is_empty() {
            return false;
        }
        if t1.eq_ignore_ascii_case(t2) {
            return true;
        }
        if Self::is_loopback(t1) && Self::is_loopback(t2) {
            return true;
        }
        if let (Ok(ip1), Ok(ip2)) = (t1.parse::<IpAddr>(), t2.parse::<IpAddr>()) {
            return ip1 == ip2;
        }
        false
    }

    fn is_loopback(h: &str) -> bool {
        let t = h.trim();
        if t.eq_ignore_ascii_case("localhost") {
            return true;
        }
        if let Ok(ip) = t.parse::<IpAddr>() {
            return ip.is_loopback() || ip.is_unspecified();
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveryModalState {
    pub interfaces: Vec<(String, String)>,
    pub interface_labels: Vec<String>,
    pub selected_interface: Option<String>,
    pub subnet_input: String,
    pub description: String,
    pub status_text: String,
    pub scanning: bool,
    pub scan_id: u64,
    pub cancel_token: Arc<AtomicBool>,
    pub dialog: DiscoveryDialog,
    pub skipped_count: usize,
    pub progress_done: usize,
    pub progress_total: usize,
}

#[derive(Debug, Clone)]
pub enum DiscoveryMessage {
    InterfaceSelected(String),
    SubnetChanged(String),
    StartScan,
    CancelScan,
    ScanUpdate(u64, ScanEvent),
    AddService(usize),
    Close,
}

impl DiscoveryModalState {
    pub fn open() -> Self {
        let (choices, description) = match local_ipv4_subnets() {
            Ok(choices) => (
                choices,
                "Scan up to 4096 hosts per range. Choose a smaller CIDR for larger networks."
                    .to_string(),
            ),
            Err(err) => (Vec::new(), format!("{}. Enter a CIDR range manually.", err)),
        };

        let interfaces: Vec<(String, String)> = choices
            .into_iter()
            .map(|(name, subnet)| {
                let s = subnet.to_string();
                (format!("{} — {}", name, s), s)
            })
            .collect();
        let interface_labels: Vec<String> = interfaces.iter().map(|(l, _)| l.clone()).collect();
        let selected_interface = interface_labels.first().cloned();
        let subnet_input = interfaces
            .first()
            .map(|(_, s)| s.clone())
            .unwrap_or_default();

        Self {
            interfaces,
            interface_labels,
            selected_interface,
            subnet_input,
            description,
            status_text: "Ready to scan local network for RDP, VNC, and SSH services.".to_string(),
            scanning: false,
            scan_id: 0,
            cancel_token: Arc::new(AtomicBool::new(false)),
            dialog: DiscoveryDialog::new(),
            skipped_count: 0,
            progress_done: 0,
            progress_total: 0,
        }
    }

    pub fn cancel(&mut self) {
        self.cancel_token.store(true, Ordering::SeqCst);
        self.scanning = false;
        self.status_text = "Scan cancelled.".to_string();
    }

    /// Spawn a background 16-thread scanner that streams events into `tx`.
    #[allow(clippy::manual_is_multiple_of)]
    pub fn begin_scan(
        &mut self,
        tx: async_channel::Sender<(u64, ScanEvent)>,
    ) -> Result<(), String> {
        let subnet: Ipv4Subnet = self.subnet_input.trim().parse()?;
        let hosts = subnet.hosts()?;

        self.cancel_token.store(true, Ordering::SeqCst);
        self.scan_id = self.scan_id.wrapping_add(1);
        let scan_id = self.scan_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_token = cancel.clone();
        self.scanning = true;
        self.dialog.discovered_services.clear();
        self.skipped_count = 0;
        self.progress_done = 0;
        self.progress_total = hosts.len() + 1;
        self.status_text = format!("Scanning {} for RDP, VNC, and SSH hosts…", subnet);

        thread::spawn(move || {
            let mut targets = hosts;
            targets.push(std::net::Ipv4Addr::LOCALHOST);
            targets.sort_unstable();
            targets.dedup();
            let total = targets.len();
            let completed = Arc::new(AtomicUsize::new(0));
            let (host_tx, host_rx) = async_channel::unbounded::<std::net::Ipv4Addr>();
            for host in targets {
                let _ = host_tx.send_blocking(host);
            }
            drop(host_tx);

            let mut handles = Vec::new();
            for _ in 0..16 {
                let host_rx = host_rx.clone();
                let sender = tx.clone();
                let cancel = cancel.clone();
                let completed = completed.clone();
                handles.push(thread::spawn(move || {
                    while let Ok(ip) = host_rx.recv_blocking() {
                        for (port, protocol) in [(5900, "vnc"), (3389, "rdp"), (22, "ssh")] {
                            if cancel.load(Ordering::SeqCst) {
                                return;
                            }
                            let addr = SocketAddr::new(IpAddr::V4(ip), port);
                            if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
                            {
                                let service = DiscoveredService {
                                    name: format!("Host {} ({})", ip, protocol.to_uppercase()),
                                    protocol: protocol.into(),
                                    host: ip.to_string(),
                                    port,
                                };
                                if sender
                                    .send_blocking((scan_id, ScanEvent::Service(service)))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                        let done = completed.fetch_add(1, Ordering::SeqCst) + 1;
                        if (done % 16 == 0 || done == total)
                            && sender
                                .send_blocking((scan_id, ScanEvent::Progress(done, total)))
                                .is_err()
                        {
                            return;
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.join();
            }
            if !cancel.load(Ordering::SeqCst) {
                let _ = tx.send_blocking((scan_id, ScanEvent::Complete));
            }
        });

        Ok(())
    }

    pub fn handle_scan_event(&mut self, scan_id: u64, event: ScanEvent, existing: &[Connection]) {
        if scan_id != self.scan_id {
            return;
        }
        match event {
            ScanEvent::Service(service) => {
                if self
                    .dialog
                    .discovered_services
                    .iter()
                    .any(|s| DiscoveryDialog::services_match(s, &service))
                {
                    return;
                }
                if DiscoveryDialog::is_service_in_connections(&service, existing) {
                    self.skipped_count += 1;
                    return;
                }
                self.dialog.add_service(service);
            }
            ScanEvent::Progress(done, total) => {
                self.progress_done = self.progress_done.max(done);
                self.progress_total = total;
                self.status_text = format!(
                    "Scanning hosts: {}/{} · {} new service{}",
                    self.progress_done,
                    total,
                    self.dialog.discovered_services.len(),
                    if self.dialog.discovered_services.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                );
            }
            ScanEvent::Complete => {
                self.scanning = false;
                let found = self.dialog.discovered_services.len();
                self.status_text =
                    if found == 0 {
                        if self.skipped_count > 0 {
                            format!(
                            "Scan complete. {} discovered device{} already in your connections.",
                            self.skipped_count,
                            if self.skipped_count == 1 { " is" } else { "s are" }
                        )
                        } else {
                            "Scan complete. No remote desktop or SSH devices found.".to_string()
                        }
                    } else if self.skipped_count > 0 {
                        format!(
                            "Scan complete. Found {} new device{} ({} already in connections).",
                            found,
                            if found == 1 { "" } else { "s" },
                            self.skipped_count
                        )
                    } else {
                        format!(
                            "Scan complete. Found {} new device{}.",
                            found,
                            if found == 1 { "" } else { "s" }
                        )
                    };
            }
        }
    }

    pub fn view(&self) -> Element<'_, DiscoveryMessage> {
        let mut controls =
            column![text(&self.description)
                .size(12)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),]
            .spacing(8);

        if !self.interface_labels.is_empty() {
            controls = controls.push(
                row![
                    text("Interface").size(12).width(Length::Fixed(80.0)),
                    pick_list(
                        self.interface_labels.as_slice(),
                        self.selected_interface.clone(),
                        DiscoveryMessage::InterfaceSelected,
                    )
                    .padding([6, 10])
                    .text_size(13)
                    .width(Length::Fill)
                    .style(theme::pick_list_style),
                ]
                .spacing(8)
                .align_y(Vertical::Center),
            );
        }

        controls = controls.push(
            row![
                text("CIDR").size(12).width(Length::Fixed(80.0)),
                text_input("192.168.1.0/24", &self.subnet_input)
                    .on_input(DiscoveryMessage::SubnetChanged)
                    .on_submit(DiscoveryMessage::StartScan)
                    .padding([7, 10])
                    .size(13)
                    .width(Length::Fill)
                    .style(theme::input_style),
                if self.scanning {
                    button(text("Cancel").size(12))
                        .on_press(DiscoveryMessage::CancelScan)
                        .padding([7, 12])
                        .style(theme::danger_button)
                } else {
                    button(
                        row![icon(IconKind::Radar, 14.0), text("Scan").size(12)]
                            .spacing(5)
                            .align_y(Vertical::Center),
                    )
                    .on_press(DiscoveryMessage::StartScan)
                    .padding([7, 12])
                    .style(theme::primary_button)
                },
            ]
            .spacing(8)
            .align_y(Vertical::Center),
        );

        let mut status_row = row![].spacing(8).align_y(Vertical::Center);
        if self.scanning {
            status_row = status_row.push(
                Spinner::new()
                    .width(Length::Fixed(16.0))
                    .height(Length::Fixed(16.0)),
            );
        }
        status_row =
            status_row.push(
                text(&self.status_text)
                    .size(12)
                    .style(|t: &Theme| text::Style {
                        color: Some(VerColors::from_theme(t).text_muted),
                    }),
            );

        let list: Element<'_, DiscoveryMessage> = if self.dialog.discovered_services.is_empty() {
            container(
                text(if self.scanning {
                    "Listening for responding hosts…"
                } else {
                    "No new devices listed."
                })
                .size(13)
                .style(|t: &Theme| text::Style {
                    color: Some(VerColors::from_theme(t).text_muted),
                }),
            )
            .padding(24)
            .center_x(Length::Fill)
            .into()
        } else {
            let mut rows = column![].spacing(6);
            for (idx, svc) in self.dialog.discovered_services.iter().enumerate() {
                rows = rows.push(
                    container(
                        row![
                            column![
                                row![
                                    text(&svc.name).size(13),
                                    protocol_pill(svc.protocol.as_str()),
                                ]
                                .spacing(8)
                                .align_y(Vertical::Center),
                                text(format!("{}:{}", svc.host, svc.port)).size(11).style(
                                    |t: &Theme| text::Style {
                                        color: Some(VerColors::from_theme(t).text_muted),
                                    }
                                ),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(
                                row![icon(IconKind::Plus, 13.0), text("Add").size(12)]
                                    .spacing(4)
                                    .align_y(Vertical::Center)
                            )
                            .on_press(DiscoveryMessage::AddService(idx))
                            .padding([6, 12])
                            .style(theme::secondary_button),
                        ]
                        .align_y(Vertical::Center),
                    )
                    .padding([8, 12])
                    .style(theme::surface_card_container),
                );
            }
            scrollable(rows).height(Length::Fixed(280.0)).into()
        };

        let body = column![controls, status_row, list].spacing(12);
        let footer = row![
            space::horizontal(),
            button(text("Close").size(13))
                .on_press(DiscoveryMessage::Close)
                .padding([8, 16])
                .style(theme::secondary_button),
        ];

        modal_overlay(
            "Network Discovery",
            body.into(),
            Some(footer.into()),
            560.0,
            DiscoveryMessage::Close,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_matches_loopback_and_ipv4() {
        assert!(DiscoveryDialog::hosts_match("localhost", "127.0.0.1"));
        assert!(DiscoveryDialog::hosts_match("192.168.1.5", "192.168.1.5"));
        assert!(!DiscoveryDialog::hosts_match("192.168.1.5", "192.168.1.6"));
    }

    #[test]
    fn discovery_matches_protocol_aliases() {
        assert!(DiscoveryDialog::protocol_matches(Protocol::Rdp, "rdp"));
        assert!(DiscoveryDialog::protocol_matches(Protocol::Xrdp, "rdp"));
        assert!(DiscoveryDialog::protocol_matches(Protocol::Vnc, "VNC"));
        assert!(!DiscoveryDialog::protocol_matches(Protocol::Ssh, "rdp"));
    }
}
