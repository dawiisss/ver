use super::check_launch_host;
use crate::models::{format_host_port, Connection, Protocol, SshDestination};
#[cfg(unix)]
use std::io::{self, Read};
use std::net::{Ipv4Addr, TcpListener};
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
#[cfg(unix)]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(unix)]
use tokio::net::{TcpStream, UnixStream};
#[cfg(unix)]
use tokio::sync::oneshot;
#[cfg(unix)]
use tokio::task::JoinSet;

const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const OPEN_POLL_INTERVAL: Duration = Duration::from_millis(50);
#[cfg(unix)]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(unix)]
const MAX_CONNECTIONS: usize = 8;

/// Owns the foreground SSH process and the loopback listener for one viewer.
pub struct SshTunnel {
    child: Child,
    #[cfg(unix)]
    relay: Option<ViewerRelay>,
    #[cfg(unix)]
    _socket_dir: tempfile::TempDir,
    pub local_port: u16,
}

impl SshTunnel {
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }
}

impl Drop for SshTunnel {
    fn drop(&mut self) {
        #[cfg(unix)]
        drop(self.relay.take());
        if self.child.try_wait().ok().flatten().is_none() {
            #[cfg(unix)]
            {
                // The foreground SSH process and its ProxyCommand children share this group.
                unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Forward only the configured destination to a local TCP port (used on Windows where
/// OpenSSH does not support ControlMaster Unix sockets).
pub fn build_windows_tunnel_args(
    conn: &Connection,
    local_port: u16,
) -> Result<Vec<String>, String> {
    let gateway = SshDestination::parse(&conn.advanced_settings.ssh_tunnel_host)
        .map_err(|err| format!("SSH tunnel: {}", err))?;
    let mut args: Vec<String> = [
        "-N",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "ServerAliveInterval=30",
        "-L",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    args.push(format!(
        "127.0.0.1:{}:{}",
        local_port,
        format_host_port(&conn.host, conn.resolve_port())
    ));
    if let Some(port) = gateway.port {
        args.extend(["-p".to_string(), port.to_string()]);
    }
    super::push_identity(&mut args, &conn.advanced_settings.ssh_tunnel_identity_file);
    args.extend(["--".to_string(), gateway.target()]);
    Ok(args)
}

/// Forward only the configured destination to a socket in a private directory.
pub fn build_tunnel_args(conn: &Connection, socket: &Path) -> Result<Vec<String>, String> {
    let gateway = SshDestination::parse(&conn.advanced_settings.ssh_tunnel_host)
        .map_err(|err| format!("SSH tunnel: {}", err))?;
    let control = socket.with_file_name("control");
    let socket = socket
        .to_str()
        .ok_or("SSH tunnel socket path is not valid UTF-8")?;
    let mut args: Vec<String> = [
        "-N",
        "-M",
        "-S",
        control
            .to_str()
            .ok_or("SSH control socket path is not valid UTF-8")?,
        "-o",
        "ControlPersist=no",
        "-o",
        "ForkAfterAuthentication=no",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "ServerAliveInterval=30",
        "-L",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    args.push(format!(
        "{}:{}",
        socket,
        format_host_port(&conn.host, conn.resolve_port())
    ));
    if let Some(port) = gateway.port {
        args.extend(["-p".to_string(), port.to_string()]);
    }
    super::push_identity(&mut args, &conn.advanced_settings.ssh_tunnel_identity_file);
    args.extend(["--".to_string(), gateway.target()]);
    Ok(args)
}

pub fn open_ssh_tunnel(conn: &Connection) -> Result<SshTunnel, String> {
    open_ssh_tunnel_cancellable(conn, &AtomicBool::new(false))
}

pub(crate) fn open_ssh_tunnel_cancellable(
    conn: &Connection,
    cancelled: &AtomicBool,
) -> Result<SshTunnel, String> {
    #[cfg(unix)]
    {
        open_ssh_tunnel_with(conn, Command::new("ssh"), OPEN_TIMEOUT, cancelled)
    }
    #[cfg(windows)]
    {
        open_ssh_tunnel_windows(conn, OPEN_TIMEOUT, cancelled)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (conn, cancelled);
        Err("SSH tunneling is not supported on this platform".into())
    }
}

#[cfg(windows)]
fn open_ssh_tunnel_windows(
    conn: &Connection,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<SshTunnel, String> {
    use std::io::Read;
    use std::net::{SocketAddr, TcpStream as StdTcpStream};
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    check_launch_host(conn)?;
    conn.validate_fields()?;
    let rdp = matches!(conn.protocol, Protocol::Rdp | Protocol::Xrdp);
    if rdp && !conn.advanced_settings.rdp_gateway.trim().is_empty() {
        return Err("Choose either an SSH tunnel or an RD Gateway for this connection.".into());
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("SSH tunnel cancelled".into());
    }

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|err| format!("Could not reserve local port for SSH tunnel: {}", err))?;
    let local_port = listener.local_addr().map_err(|err| err.to_string())?.port();
    drop(listener);

    let child = Command::new("ssh.exe")
        .args(build_windows_tunnel_args(conn, local_port)?)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("Failed to start ssh.exe for the tunnel: {}", err))?;

    let mut tunnel = SshTunnel { child, local_port };
    let gateway = conn.advanced_settings.ssh_tunnel_host.trim();
    let deadline = Instant::now() + timeout;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, local_port));

    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("SSH tunnel cancelled".into());
        }
        if let Some(status) = tunnel.child.try_wait().map_err(|err| err.to_string())? {
            let mut diagnostics = String::new();
            if let Some(mut err_pipe) = tunnel.take_stderr() {
                let _ = err_pipe.read_to_string(&mut diagnostics);
            }
            let message = diagnostics
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with("Warning: Permanently added"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(if message.is_empty() {
                format!("SSH tunnel through {} exited ({})", gateway, status)
            } else {
                format!("SSH tunnel through {} failed: {}", gateway, message)
            });
        }
        if StdTcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
            return Ok(tunnel);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "SSH tunnel through {} did not open in time",
                gateway
            ));
        }
        thread::sleep(OPEN_POLL_INTERVAL);
    }
}

#[cfg(unix)]
fn private_socket_dir() -> io::Result<tempfile::TempDir> {
    // Unix socket paths have a small fixed limit even when TMPDIR is long.
    tempfile::Builder::new()
        .prefix("ver-ssh-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
}

#[cfg(unix)]
fn open_ssh_tunnel_with(
    conn: &Connection,
    mut ssh: Command,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<SshTunnel, String> {
    check_launch_host(conn)?;
    conn.validate_fields()?;
    let rdp = matches!(conn.protocol, Protocol::Rdp | Protocol::Xrdp);
    if rdp && !conn.advanced_settings.rdp_gateway.trim().is_empty() {
        return Err("Choose either an SSH tunnel or an RD Gateway for this connection.".into());
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("SSH tunnel cancelled".into());
    }

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|err| format!("Could not bind SSH tunnel listener: {}", err))?;
    let local_port = listener.local_addr().map_err(|err| err.to_string())?.port();
    let dir = private_socket_dir()
        .map_err(|err| format!("Could not create private tunnel directory: {}", err))?;
    let socket = dir.path().join("forward");
    let control = dir.path().join("control");
    let child = ssh
        .args(build_tunnel_args(conn, &socket)?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|err| format!("Failed to start ssh for the tunnel: {}", err))?;

    let mut tunnel = SshTunnel {
        child,
        relay: None,
        _socket_dir: dir,
        local_port,
    };
    let mut stderr = tunnel.take_stderr().expect("ssh has piped stderr");
    set_nonblocking(&stderr, true).map_err(|err| err.to_string())?;
    let mut diagnostics = Vec::new();
    let mut chunk = [0; 4096];
    let deadline = Instant::now() + timeout;
    let gateway = conn.advanced_settings.ssh_tunnel_host.trim();

    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("SSH tunnel cancelled".into());
        }
        let exit = tunnel.child.try_wait().map_err(|err| err.to_string())?;
        if let Ok(count) = stderr.read(&mut chunk) {
            let available = 8192 - diagnostics.len();
            diagnostics.extend_from_slice(&chunk[..count.min(available)]);
        }
        if let Some(status) = exit {
            let message = String::from_utf8_lossy(&diagnostics)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with("Warning: Permanently added"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(if message.is_empty() {
                format!("SSH tunnel through {} exited ({})", gateway, status)
            } else {
                format!("SSH tunnel through {} failed: {}", gateway, message)
            });
        }

        // OpenSSH publishes the control socket after authenticating and starting its forwards.
        // Both sockets must exist in the directory VER reserved for this process.
        if [&control, &socket].into_iter().all(|path| {
            path.symlink_metadata()
                .is_ok_and(|meta| meta.file_type().is_socket())
        }) {
            set_nonblocking(&stderr, false).map_err(|err| err.to_string())?;
            tunnel.child.stderr = Some(stderr);
            let authority = rdp.then(|| format_host_port(&conn.host, conn.resolve_port()));
            tunnel.relay = Some(
                ViewerRelay::start(listener, socket, authority)
                    .map_err(|err| format!("Could not start SSH tunnel relay: {}", err))?,
            );
            return Ok(tunnel);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "SSH tunnel through {} did not open in time",
                gateway
            ));
        }
        thread::sleep(OPEN_POLL_INTERVAL);
    }
}

#[cfg(unix)]
fn set_nonblocking(stderr: &ChildStderr, nonblocking: bool) -> io::Result<()> {
    let fd = stderr.as_raw_fd();
    // SAFETY: stderr owns the open pipe descriptor throughout both fcntl calls.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    let flags = if nonblocking {
        flags | libc::O_NONBLOCK
    } else {
        flags & !libc::O_NONBLOCK
    };
    if unsafe { libc::fcntl(fd, libc::F_SETFL, flags) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
struct ViewerRelay {
    stop: Option<oneshot::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

#[cfg(unix)]
impl ViewerRelay {
    fn start(
        listener: TcpListener,
        socket: PathBuf,
        authority: Option<String>,
    ) -> io::Result<Self> {
        listener.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let listener = {
            let _guard = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let (stop, mut stopped) = oneshot::channel();
        let worker = thread::Builder::new()
            .name("ver-tunnel-relay".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let mut clients = JoinSet::new();
                    loop {
                        tokio::select! {
                            biased;
                            _ = &mut stopped => break,
                            _ = clients.join_next(), if !clients.is_empty() => {}
                            accepted = listener.accept(), if clients.len() < MAX_CONNECTIONS => {
                                let Ok((viewer, _)) = accepted else { break };
                                clients.spawn(relay_connection(viewer, socket.clone(), authority.clone()));
                            }
                        }
                    }
                });
            })?;
        Ok(Self {
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}

#[cfg(unix)]
impl Drop for ViewerRelay {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(unix)]
async fn relay_connection(
    mut viewer: TcpStream,
    socket: PathBuf,
    authority: Option<String>,
) -> io::Result<()> {
    let mut remote = tokio::time::timeout(CONNECT_TIMEOUT, async {
        if let Some(authority) = authority.as_deref() {
            // FreeRDP keeps the real hostname and port in /v and uses this fixed CONNECT
            // endpoint for transport, so its normal TLS and known-host checks still apply.
            if !read_connect_request(&mut viewer, authority).await? {
                viewer.write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n").await?;
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Unexpected RDP destination",
                ));
            }
        }
        let remote = UnixStream::connect(socket).await?;
        if authority.is_some() {
            viewer
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await?;
        }
        Ok::<_, io::Error>(remote)
    })
    .await??;

    tokio::io::copy_bidirectional(&mut viewer, &mut remote).await?;
    Ok(())
}

#[cfg(unix)]
async fn read_connect_request(viewer: &mut TcpStream, authority: &str) -> io::Result<bool> {
    let mut headers = Vec::new();
    while headers.len() < 4096 {
        headers.push(viewer.read_u8().await?);
        if headers.ends_with(b"\r\n\r\n") {
            let expected = format!("CONNECT {} HTTP/1.1\r\n", authority);
            return Ok(headers
                .get(..expected.len())
                .is_some_and(|line| line.eq_ignore_ascii_case(expected.as_bytes())));
        }
    }
    Ok(false)
}

#[cfg(test)]
mod cross_platform_tests {
    use super::*;

    #[test]
    fn windows_tunnel_args_forward_loopback_tcp_port() {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "10.0.0.5".into();
        conn.port = 3389;
        conn.advanced_settings.ssh_tunnel_host = "ops@bastion.example.test:2222".into();
        let args = build_windows_tunnel_args(&conn, 54321).unwrap();
        assert!(args
            .windows(2)
            .any(|pair| pair == ["-L", "127.0.0.1:54321:10.0.0.5:3389"]));
        assert!(args.windows(2).any(|pair| pair == ["-p", "2222"]));
        assert!(!args.iter().any(|a| a == "-M" || a == "-S"));
        assert_eq!(args.last().unwrap(), "ops@bastion.example.test");
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::net::UnixListener;

    fn connection() -> Connection {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "rdp.example.test".into();
        conn.advanced_settings.ssh_tunnel_host = "user@bastion.example.test:2222".into();
        conn
    }

    fn stub(dir: &Path, script: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script, "ssh-stub"])
            .arg(dir.join("ssh.pid"));
        cmd
    }

    fn await_pid(dir: &Path) -> i32 {
        let pid_path = dir.join("ssh.pid");
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(pid) = std::fs::read_to_string(&pid_path) {
                if let Ok(pid) = pid.parse() {
                    return pid;
                }
            }
            assert!(Instant::now() < deadline, "SSH stub did not start");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn tunnel_socket_directory_is_owner_only() {
        let dir = private_socket_dir().unwrap();
        let mode = dir.path().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }

    #[test]
    fn tunnel_routes_to_a_private_socket_and_honors_the_gateway_port() {
        let conn = connection();
        let args = build_tunnel_args(&conn, Path::new("/tmp/ver-test/forward")).unwrap();
        assert!(args
            .windows(2)
            .any(|pair| pair == ["-L", "/tmp/ver-test/forward:rdp.example.test:3389"]));
        assert!(args.windows(2).any(|pair| pair == ["-p", "2222"]));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["-S", "/tmp/ver-test/control"]));
        assert_eq!(args.last().unwrap(), "user@bastion.example.test");
    }

    #[test]
    fn tunnel_reports_ssh_errors() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = stub(
            dir.path(),
            "echo 'Permission denied (publickey).' >&2; exit 255",
        );
        let error = open_ssh_tunnel_with(
            &connection(),
            ssh,
            Duration::from_secs(3),
            &AtomicBool::new(false),
        )
        .err()
        .unwrap();
        assert!(error.contains("Permission denied (publickey)"), "{}", error);
    }

    #[test]
    fn tunnel_timeout_reaps_ssh_without_its_forward() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = stub(dir.path(), r#"printf '%s' "$$" > "$1"; exec sleep 30"#);
        let error = open_ssh_tunnel_with(
            &connection(),
            ssh,
            Duration::from_millis(500),
            &AtomicBool::new(false),
        )
        .err()
        .unwrap();
        assert!(error.contains("did not open in time"), "{}", error);
        assert_eq!(unsafe { libc::kill(await_pid(dir.path()), 0) }, -1);
    }

    #[test]
    fn cancelling_an_opening_tunnel_reaps_ssh() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = stub(dir.path(), r#"printf '%s' "$$" > "$1"; exec sleep 30"#);
        let cancelled = AtomicBool::new(false);
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                open_ssh_tunnel_with(&connection(), ssh, Duration::from_secs(10), &cancelled)
            });
            let pid = await_pid(dir.path());
            cancelled.store(true, Ordering::Release);
            assert_eq!(
                worker.join().unwrap().err().as_deref(),
                Some("SSH tunnel cancelled")
            );
            assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        });
    }

    #[test]
    fn relay_preserves_rdp_authority_and_only_connects_to_its_ssh_socket() {
        use std::net::TcpStream as BlockingStream;
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("forward");
        let ssh = UnixListener::bind(&socket).unwrap();
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = tcp.local_addr().unwrap();
        let relay = ViewerRelay::start(tcp, socket, Some("rdp.example.test:3389".into())).unwrap();

        let connect = |request: &[u8], response: &[u8]| {
            let mut viewer = BlockingStream::connect(address).unwrap();
            viewer
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            viewer.write_all(request).unwrap();
            let mut actual = vec![0; response.len()];
            viewer.read_exact(&mut actual).unwrap();
            assert_eq!(actual, response);
            viewer
        };
        connect(
            b"CONNECT another.example.test:3389 HTTP/1.1\r\n\r\n",
            b"HTTP/1.1 403 Forbidden\r\n\r\n",
        );
        let mut viewer = connect(
            b"CONNECT rdp.example.test:3389 HTTP/1.1\r\nHost: rdp.example.test:3389\r\n\r\n",
            b"HTTP/1.1 200 Connection Established\r\n\r\n",
        );
        ssh.set_nonblocking(true).unwrap();
        let (mut remote, _) = ssh.accept().unwrap();
        remote
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        viewer.write_all(b"request").unwrap();
        let mut request = [0; 7];
        remote.read_exact(&mut request).unwrap();
        assert_eq!(&request, b"request");
        remote.write_all(b"reply").unwrap();
        let mut reply = [0; 5];
        viewer.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"reply");
        drop(relay);
        assert_eq!(viewer.read(&mut reply).unwrap(), 0);
    }
}
