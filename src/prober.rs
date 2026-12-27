use std::net::{SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::models::format_host_port;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostStatus {
    Unknown,
    Probing,
    Online { latency_ms: u64 },
    Offline { reason: String },
}

impl HostStatus {
    pub fn is_online(&self) -> bool {
        matches!(self, HostStatus::Online { .. })
    }

    pub fn status_icon_name(&self) -> &'static str {
        match self {
            HostStatus::Unknown => "emblem-unreadable-symbolic",
            HostStatus::Probing => "view-refresh-symbolic",
            HostStatus::Online { .. } => "emblem-ok-symbolic",
            HostStatus::Offline { .. } => "emblem-important-symbolic",
        }
    }

    pub fn status_css_class(&self) -> &'static str {
        match self {
            HostStatus::Unknown => "status-unknown",
            HostStatus::Probing => "status-probing",
            HostStatus::Online { .. } => "status-online",
            HostStatus::Offline { .. } => "status-offline",
        }
    }

    pub fn description(&self) -> String {
        match self {
            HostStatus::Unknown => "Not checked".to_string(),
            HostStatus::Probing => "Checking reachability...".to_string(),
            HostStatus::Online { latency_ms } => format!("Online ({} ms)", latency_ms),
            HostStatus::Offline { reason } => format!("Offline ({})", reason),
        }
    }
}

/// Probes a single host and port synchronously with a timeout.
pub fn probe_host_sync(host: &str, port: u16, timeout: Duration) -> HostStatus {
    if host.trim().is_empty() {
        return HostStatus::Offline {
            reason: "Empty hostname".to_string(),
        };
    }

    let target = format_host_port(host, port);
    let start = Instant::now();

    // Fast path: If host is an IP address, parse directly without blocking libc getaddrinfo DNS resolution
    let socket_addrs: Vec<SocketAddr> = if let Ok(ip) = host.trim().parse::<std::net::IpAddr>() {
        vec![SocketAddr::new(ip, port)]
    } else {
        match target.to_socket_addrs() {
            Ok(addrs) => addrs.collect(),
            Err(e) => {
                return HostStatus::Offline {
                    reason: format!("DNS lookup failed: {}", e),
                };
            }
        }
    };

    if socket_addrs.is_empty() {
        return HostStatus::Offline {
            reason: "No IP address found for host".to_string(),
        };
    }

    let mut last_err = String::from("Connection timed out");
    for addr in socket_addrs {
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            break;
        }
        let per_addr_timeout = timeout - elapsed;
        match std::net::TcpStream::connect_timeout(&addr, per_addr_timeout) {
            Ok(_) => {
                let latency_ms = start.elapsed().as_millis().max(1) as u64;
                return HostStatus::Online { latency_ms };
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }

    HostStatus::Offline { reason: last_err }
}

/// Spawns a background thread pool to probe multiple connection targets concurrently
/// and stream results over an `async_channel::Sender`. Does not depend on Tokio reactor.
pub fn spawn_batch_probe<Id: Send + 'static>(
    targets: Vec<(Id, String, u16)>, // (request identifier, host, port)
    timeout: Duration,
    concurrency: usize,
    tx: async_channel::Sender<(Id, HostStatus)>,
) {
    if targets.is_empty() {
        return;
    }

    let num_workers = concurrency.clamp(1, 16).min(targets.len());
    std::thread::spawn(move || {
        let (work_tx, work_rx) = async_channel::unbounded::<(Id, String, u16)>();

        for item in targets {
            let _ = work_tx.send_blocking(item);
        }
        drop(work_tx); // close queue

        let mut handles = Vec::new();

        for _ in 0..num_workers {
            let rx_worker = work_rx.clone();
            let tx_out = tx.clone();
            let handle = std::thread::spawn(move || {
                while let Ok((id, host, port)) = rx_worker.recv_blocking() {
                    let status = probe_host_sync(&host, port, timeout);
                    if tx_out.send_blocking((id, status)).is_err() {
                        break;
                    }
                }
            });
            handles.push(handle);
        }

        for h in handles {
            let _ = h.join();
        }
    });
}

/// Probes a single host asynchronously from any context (GLib, Tokio, or sync thread).
pub async fn probe_host_async(host: String, port: u16, timeout: Duration) -> HostStatus {
    let (tx, rx) = async_channel::bounded::<HostStatus>(1);
    std::thread::spawn(move || {
        let status = probe_host_sync(&host, port, timeout);
        let _ = tx.send_blocking(status);
    });

    rx.recv().await.unwrap_or_else(|_| HostStatus::Offline {
        reason: "Prober channel closed".to_string(),
    })
}

/// Probes multiple connection targets concurrently with bounded concurrency.
pub async fn probe_connections_batch(
    targets: Vec<(String, String, u16)>,
    timeout: Duration,
    concurrency: usize,
) -> Vec<(String, HostStatus)> {
    let count = targets.len();
    let (tx, rx) = async_channel::unbounded::<(String, HostStatus)>();
    spawn_batch_probe(targets, timeout, concurrency, tx);

    let mut results = Vec::with_capacity(count);
    while let Ok(res) = rx.recv().await {
        results.push(res);
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn test_host_status_methods() {
        let online = HostStatus::Online { latency_ms: 15 };
        assert!(online.is_online());
        assert_eq!(online.status_icon_name(), "emblem-ok-symbolic");
        assert_eq!(online.status_css_class(), "status-online");
        assert_eq!(online.description(), "Online (15 ms)");

        let offline = HostStatus::Offline {
            reason: "Connection refused".to_string(),
        };
        assert!(!offline.is_online());
        assert_eq!(offline.status_icon_name(), "emblem-important-symbolic");
        assert_eq!(offline.status_css_class(), "status-offline");
        assert_eq!(offline.description(), "Offline (Connection refused)");

        let probing = HostStatus::Probing;
        assert!(!probing.is_online());
        assert_eq!(probing.status_icon_name(), "view-refresh-symbolic");
        assert_eq!(probing.status_css_class(), "status-probing");
        assert_eq!(probing.description(), "Checking reachability...");

        let unknown = HostStatus::Unknown;
        assert!(!unknown.is_online());
        assert_eq!(unknown.status_icon_name(), "emblem-unreadable-symbolic");
        assert_eq!(unknown.status_css_class(), "status-unknown");
        assert_eq!(unknown.description(), "Not checked");
    }

    #[test]
    fn test_probe_host_sync_empty() {
        let status = probe_host_sync("", 22, Duration::from_millis(100));
        assert!(!status.is_online());
        if let HostStatus::Offline { reason } = status {
            assert!(reason.contains("Empty hostname"));
        } else {
            panic!("Expected offline for empty hostname");
        }
    }

    #[test]
    fn test_probe_host_sync_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("Must bind test listener");
        let port = listener.local_addr().unwrap().port();

        let status = probe_host_sync("127.0.0.1", port, Duration::from_millis(500));
        assert!(status.is_online());
    }
}
