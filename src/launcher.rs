use crate::models::{
    bracket_ipv6, format_host_port, Connection, RdpCertHandling, RdpColorDepth, RdpNetworkProfile,
    RdpSecurityProtocol,
};
use std::env;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

mod tunnel;
pub(crate) use tunnel::open_ssh_tunnel_cancellable;
pub use tunnel::{build_tunnel_args, build_windows_tunnel_args, open_ssh_tunnel, SshTunnel};

/// Terminal emulator search order for interactive SSH sessions.
#[cfg(unix)]
pub const TERMINAL_CANDIDATES: &[&str] = &[
    "ptyxis",
    "kgx",
    "gnome-terminal",
    "konsole",
    "alacritty",
    "foot",
    "wezterm",
    "xterm",
];

/// Windows terminal emulator search order for interactive SSH sessions.
#[cfg(windows)]
pub const TERMINAL_CANDIDATES: &[&str] = &[
    "wt.exe",
    "alacritty.exe",
    "wezterm.exe",
    "ssh.exe",
    "pwsh.exe",
    "powershell.exe",
];

#[cfg(not(any(unix, windows)))]
pub const TERMINAL_CANDIDATES: &[&str] = &["xterm"];

/// Searches for a binary by name in the directories listed in system `PATH`.
pub fn find_binary_in_path(binary_name: &str) -> Option<PathBuf> {
    let path_os = env::var_os("PATH")?;
    #[cfg(windows)]
    let extensions: Vec<String> = {
        let has_ext = std::path::Path::new(binary_name).extension().is_some();
        if has_ext {
            vec![String::new()]
        } else {
            let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into());
            let mut exts = vec![String::new()];
            exts.extend(
                pathext
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string()),
            );
            exts
        }
    };

    for dir in env::split_paths(&path_os) {
        #[cfg(unix)]
        {
            let candidate = dir.join(binary_name);
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = candidate.metadata() {
                if meta.is_file() && (meta.permissions().mode() & 0o111 != 0) {
                    return Some(candidate);
                }
            }
        }
        #[cfg(windows)]
        {
            for ext in &extensions {
                let name = if ext.is_empty() {
                    binary_name.to_string()
                } else {
                    format!("{}{}", binary_name, ext)
                };
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let candidate = dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Detects the highest priority terminal emulator available in system `PATH`.
/// Returns `Option<(&'static str, PathBuf)>` matching binary name and executable path.
pub fn detect_terminal_emulator() -> Option<(&'static str, PathBuf)> {
    for &term in TERMINAL_CANDIDATES {
        if let Some(path) = find_binary_in_path(term) {
            return Some((term, path));
        }
    }
    None
}

/// Resolve the terminal emulator to launch for SSH: honors an explicit user preference first,
/// otherwise auto-detects from `TERMINAL_CANDIDATES`.
pub fn resolve_terminal_emulator(preferred: Option<&str>) -> Result<(String, PathBuf), String> {
    if let Some(pref) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(path) = find_binary_in_path(pref) {
            return Ok((pref.to_string(), path));
        }
        return Err(format!(
            "Preferred terminal emulator '{}' was not found on PATH. Choose another terminal or Auto-detect in Preferences.",
            pref
        ));
    }
    detect_terminal_emulator()
        .map(|(name, path)| (name.to_string(), path))
        .ok_or_else(|| {
            format!(
                "No supported terminal emulator found on PATH (searched: {})",
                TERMINAL_CANDIDATES.join(", ")
            )
        })
}

/// Reject hosts a viewer could parse as an option; imported files are not validated otherwise.
fn check_launch_host(conn: &Connection) -> Result<(), String> {
    let host = conn.host.trim();
    if host.is_empty() {
        return Err("Connection host cannot be empty".to_string());
    }
    if host.starts_with('-') {
        return Err(format!(
            "Refusing to launch: host '{}' starts with '-'",
            host
        ));
    }
    Ok(())
}

/// Build command-line argument list for `xfreerdp3` based on connection parameters.
/// Security Notice: Passwords must NEVER be passed in command line arguments (argv); FreeRDP
/// credentials must be piped via standard input with `/from-stdin:force` to prevent exposure in `ps`/`/proc`.
pub fn build_rdp_args(conn: &Connection, _password: Option<&str>) -> Vec<String> {
    let port = conn.resolve_port();
    let mut args = vec![format!("/v:{}", format_host_port(&conn.host, port))];

    let username = conn.username.trim();
    let domain = conn.advanced_settings.rdp_domain.trim();

    // FreeRDP 3 + Windows NLA requires MicrosoftAccount\email in /u: with /d: omitted.
    if domain.eq_ignore_ascii_case("MicrosoftAccount")
        && username.contains('@')
        && !username.contains('\\')
    {
        args.push(format!("/u:MicrosoftAccount\\{}", username));
    } else {
        if !username.is_empty() {
            args.push(format!("/u:{}", username));
        }
        if !domain.is_empty() {
            args.push(format!("/d:{}", domain));
        }
    }

    match conn.advanced_settings.rdp_security {
        RdpSecurityProtocol::Auto => {
            args.push("/auth-pkg-list:!kerberos".to_string());
        }
        RdpSecurityProtocol::Nla => {
            args.push("/sec:nla".to_string());
            args.push("/auth-pkg-list:!kerberos".to_string());
        }
        RdpSecurityProtocol::Tls => {
            args.push("/sec:tls".to_string());
        }
        RdpSecurityProtocol::Rdp => {
            args.push("/sec:rdp".to_string());
        }
        RdpSecurityProtocol::Ext => {
            args.push("/sec:ext".to_string());
        }
    }

    match conn.advanced_settings.rdp_cert_handling {
        RdpCertHandling::Ignore => args.push("/cert:ignore".to_string()),
        RdpCertHandling::Tofu => args.push("/cert:tofu".to_string()),
        RdpCertHandling::Deny => args.push("/cert:deny".to_string()),
        RdpCertHandling::Ask => {} // Omit flag to use FreeRDP default
    }

    if conn.advanced_settings.rdp_dynamic_resolution {
        args.push("/dynamic-resolution".to_string());
    }

    if conn.advanced_settings.clipboard_sharing {
        args.push("+clipboard".to_string());
    } else {
        args.push("-clipboard".to_string());
    }

    match conn.advanced_settings.rdp_color_depth {
        RdpColorDepth::Automatic => {} // No flags for Auto
        RdpColorDepth::GfxAvc444 => {
            args.push("/bpp:32".to_string());
            args.push("/gfx:AVC444".to_string());
        }
        RdpColorDepth::GfxAvc420 => {
            args.push("/bpp:32".to_string());
            args.push("/gfx:AVC420".to_string());
        }
        RdpColorDepth::GfxRfx => {
            args.push("/bpp:32".to_string());
            args.push("/gfx:RFX".to_string());
        }
        RdpColorDepth::GfxRfxProgressive => {
            args.push("/bpp:32".to_string());
            args.push("/gfx:progressive".to_string());
        }
        RdpColorDepth::RemoteFx => {
            args.push("/bpp:32".to_string());
            args.push("-gfx".to_string());
            args.push("/rfx".to_string());
        }
        RdpColorDepth::TrueColor32 => {
            args.push("/bpp:32".to_string());
            args.push("-gfx".to_string());
            args.push("-rfx".to_string());
        }
        RdpColorDepth::TrueColor24 => {
            args.push("/bpp:24".to_string());
            args.push("-gfx".to_string());
            args.push("-rfx".to_string());
        }
        RdpColorDepth::HighColor16 => {
            args.push("/bpp:16".to_string());
            args.push("-gfx".to_string());
            args.push("-rfx".to_string());
        }
        RdpColorDepth::HighColor15 => {
            args.push("/bpp:15".to_string());
            args.push("-gfx".to_string());
            args.push("-rfx".to_string());
        }
        RdpColorDepth::Colors256 => {
            args.push("/bpp:8".to_string());
            args.push("-gfx".to_string());
            args.push("-rfx".to_string());
        }
    }

    if conn.advanced_settings.rdp_multimon {
        args.push("/multimon".to_string());
    }

    if conn.advanced_settings.rdp_fullscreen {
        args.push("/f".to_string());
    }

    if conn.advanced_settings.rdp_audio {
        args.push("/sound".to_string());
    }

    if !conn.advanced_settings.rdp_gateway.trim().is_empty() {
        args.push(format!(
            "/gateway:g:{}",
            conn.advanced_settings.rdp_gateway.trim()
        ));
    }

    if !conn.advanced_settings.rdp_shared_folder.trim().is_empty() {
        args.push(format!(
            "/drive:shared,{}",
            conn.advanced_settings.rdp_shared_folder.trim()
        ));
    }

    if !conn
        .advanced_settings
        .rdp_custom_resolution
        .trim()
        .is_empty()
        && !conn.advanced_settings.rdp_fullscreen
    {
        args.push(format!(
            "/size:{}",
            conn.advanced_settings.rdp_custom_resolution.trim()
        ));
    }

    if conn.advanced_settings.rdp_glyph_cache {
        args.push("/cache:glyph:on".to_string());
    }

    if conn.advanced_settings.rdp_microphone {
        args.push("/microphone".to_string());
    }

    if conn.advanced_settings.rdp_usb_redirect {
        args.push("/usb:auto".to_string());
    }

    if conn.advanced_settings.rdp_smooth_fonts {
        args.push("+fonts".to_string());
    }

    if conn.advanced_settings.rdp_desktop_composition {
        args.push("+aero".to_string());
    }

    if conn.advanced_settings.rdp_hw_accel
        && !args.iter().any(|a| a == "-gfx" || a.starts_with("/gfx"))
    {
        args.push("/gfx".to_string());
    }

    match conn.advanced_settings.rdp_network_profile {
        RdpNetworkProfile::Auto => {} // Don't push any flag by default
        RdpNetworkProfile::Lan => args.push("/network:lan".to_string()),
        RdpNetworkProfile::Wan => args.push("/network:wan".to_string()),
        RdpNetworkProfile::Broadband => args.push("/network:broadband".to_string()),
        RdpNetworkProfile::Modem => args.push("/network:modem".to_string()),
    }

    if conn.advanced_settings.rdp_disable_wallpaper {
        args.push("-wallpaper".to_string());
    }

    if conn.advanced_settings.rdp_disable_themes {
        args.push("-themes".to_string());
    }

    if conn.advanced_settings.rdp_disable_animations {
        args.push("-window-drag".to_string());
        args.push("-menu-anims".to_string());
    }

    args
}

/// Build the `ssh` command argument vector with optional identity key file.
pub fn build_ssh_args_with_identity(conn: &Connection, identity_file: Option<&str>) -> Vec<String> {
    let mut ssh_args = vec!["ssh".to_string()];

    let resolved_port = conn.resolve_port();
    if resolved_port != 0 && resolved_port != 22 {
        ssh_args.push("-p".to_string());
        ssh_args.push(resolved_port.to_string());
    }

    if let Some(key_path) = identity_file {
        push_identity(&mut ssh_args, key_path);
    }

    let jump_host = conn.advanced_settings.ssh_jump_host.trim();
    if !jump_host.is_empty() {
        ssh_args.push("-J".to_string());
        ssh_args.push(jump_host.to_string());
    }

    for forward in &conn.advanced_settings.ssh_forwards {
        ssh_args.push(forward.kind.flag().to_string());
        ssh_args.push(forward.spec());
    }

    let target = if !conn.username.trim().is_empty() {
        format!("{}@{}", conn.username.trim(), conn.host.trim())
    } else {
        conn.host.trim().to_string()
    };
    ssh_args.push("--".to_string());
    ssh_args.push(target);

    ssh_args
}

/// Append `-i <key>`, expanding a leading `~/`.
fn push_identity(args: &mut Vec<String>, key_path: &str) {
    let trimmed_key = key_path.trim();
    if trimmed_key.is_empty() {
        return;
    }
    args.push("-i".to_string());
    let expanded = match (trimmed_key.strip_prefix("~/"), dirs::home_dir()) {
        (Some(stripped), Some(home)) => home.join(stripped).to_string_lossy().to_string(),
        _ => trimmed_key.to_string(),
    };
    args.push(expanded);
}

/// Standard `build_ssh_args` wrapper for backward compatibility with existing tests.
pub fn build_ssh_args(conn: &Connection) -> Vec<String> {
    build_ssh_args_with_identity(conn, None)
}

fn shell_escape(arg: &str) -> String {
    if arg.is_empty() {
        "''".to_string()
    } else if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '@' | '='))
    {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

/// Capture viewer output for the session log and isolate the process group on Unix.
fn viewer_command(binary: impl AsRef<std::ffi::OsStr>, pipe_stdin: bool) -> Command {
    let mut cmd = Command::new(binary);
    cmd.stdin(if pipe_stdin {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

pub(crate) fn tunnel_target(conn: &Connection, local_port: u16) -> Connection {
    let mut local = conn.clone();
    local.host = "127.0.0.1".into();
    local.port = local_port;
    local
}

/// Construct a configured `std::process::Command` for launching a specific terminal emulator.
pub fn build_terminal_command(
    term_name: &str,
    conn: &Connection,
    identity_file: Option<&str>,
) -> Command {
    let ssh_args = build_ssh_args_with_identity(conn, identity_file);
    let mut cmd = viewer_command(term_name, false);

    match term_name {
        "ptyxis" => {
            cmd.arg("--").args(&ssh_args);
        }
        "gnome-terminal" => {
            // Without --wait the client exits as soon as gnome-terminal-server opens the tab.
            cmd.arg("--wait").arg("--").args(&ssh_args);
        }
        "kgx" => {
            let ssh_str = ssh_args
                .iter()
                .map(|s| shell_escape(s))
                .collect::<Vec<_>>()
                .join(" ");
            cmd.arg("-e").arg(ssh_str);
        }
        "wezterm" | "wezterm.exe" => {
            cmd.arg("start").arg("--").args(&ssh_args);
        }
        "wt" | "wt.exe" => {
            cmd.arg("new-tab").arg("--").args(&ssh_args);
        }
        "ssh" | "ssh.exe" => {
            // Skip the leading "ssh" element because the command itself is ssh.exe.
            cmd.args(ssh_args.iter().skip(1));
        }
        "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe" => {
            cmd.arg("-NoLogo").arg("-Command").arg("&").args(&ssh_args);
        }
        _ => {
            // konsole, alacritty, foot, xterm and fallbacks
            cmd.arg("-e").args(&ssh_args);
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        if matches!(term_name, "ssh" | "ssh.exe") {
            cmd.creation_flags(CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP);
        } else {
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
        }
    }

    cmd
}

/// Build `.rdp` file content tailored for Windows `mstsc.exe`, optionally overriding the target
/// address when routing through a local SSH tunnel port.
pub fn build_mstsc_rdp_content(conn: &Connection, tunnel_port: Option<u16>) -> String {
    let local = tunnel_port.map(|port| tunnel_target(conn, port));
    crate::importers::export_rdp_file(local.as_ref().unwrap_or(conn))
}

/// Spawns an RDP session (`xfreerdp3` on Linux; `wfreerdp`/`mstsc.exe` on Windows).
pub fn launch_rdp(conn: &Connection, password: Option<&str>) -> Result<Child, String> {
    launch_rdp_with_proxy(conn, password, None)
}

#[cfg(not(windows))]
pub(crate) fn launch_rdp_with_proxy(
    conn: &Connection,
    password: Option<&str>,
    proxy_port: Option<u16>,
) -> Result<Child, String> {
    check_launch_host(conn)?;
    conn.advanced_settings.validate_rdp_gateway()?;
    let password = password.filter(|pass| !pass.is_empty());
    let cmd = rdp_command(conn, password.is_some(), proxy_port);
    spawn_freerdp(cmd, password)
}

fn spawn_freerdp(mut cmd: Command, password: Option<&str>) -> Result<Child, String> {
    use std::io::Write;
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "Failed to spawn {} process: {}",
            cmd.get_program().to_string_lossy(),
            e
        )
    })?;
    if let (Some(pass), Some(mut stdin)) = (password, child.stdin.take()) {
        if let Err(error) = writeln!(stdin, "{}", pass) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Failed to send RDP credentials: {}", error));
        }
    }
    Ok(child)
}

#[cfg(windows)]
pub(crate) fn launch_rdp_with_proxy(
    conn: &Connection,
    password: Option<&str>,
    tunnel_port: Option<u16>,
) -> Result<Child, String> {
    check_launch_host(conn)?;
    conn.advanced_settings.validate_rdp_gateway()?;
    let password = password.filter(|pass| !pass.is_empty());

    // If FreeRDP for Windows is installed and a password is supplied, prefer wfreerdp for
    // secure /from-stdin:force password delivery.
    let wfreerdp_bin =
        find_binary_in_path("wfreerdp3.exe").or_else(|| find_binary_in_path("wfreerdp.exe"));
    if let (Some(bin), Some(pass)) = (wfreerdp_bin, password) {
        let local = tunnel_port.map(|port| tunnel_target(conn, port));
        let mut cmd = viewer_command(bin, true);
        cmd.args(build_rdp_args(local.as_ref().unwrap_or(conn), None))
            .arg("/from-stdin:force");
        return spawn_freerdp(cmd, Some(pass));
    }

    // Native Windows default: launch mstsc.exe with a temporary .rdp profile (no password in file).
    let rdp_content = build_mstsc_rdp_content(conn, tunnel_port);
    let temp_path = env::temp_dir().join(format!("ver-{}.rdp", uuid::Uuid::new_v4()));
    std::fs::write(&temp_path, rdp_content)
        .map_err(|e| format!("Failed to write temporary .rdp file: {}", e))?;

    let child = viewer_command("mstsc.exe", false)
        .arg(&temp_path)
        .spawn()
        .map_err(|e| {
            let _ = std::fs::remove_file(&temp_path);
            format!("Failed to spawn mstsc.exe: {}", e)
        })?;

    // Allow mstsc.exe time to parse the temporary .rdp profile before removing it.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(10));
        let _ = std::fs::remove_file(&temp_path);
    });

    Ok(child)
}

#[cfg(not(windows))]
fn rdp_command(conn: &Connection, has_password: bool, proxy_port: Option<u16>) -> Command {
    let mut args = build_rdp_args(conn, None);
    let mut cmd = viewer_command("xfreerdp3", has_password);
    if let Some(port) = proxy_port {
        args.push(format!("/proxy:http://127.0.0.1:{}", port));
        // FreeRDP can bypass an explicit proxy if the server is listed in NO_PROXY.
        cmd.env_remove("NO_PROXY").env_remove("no_proxy");
    }
    if has_password {
        args.push("/from-stdin:force".to_string());
    }

    cmd.args(args);
    cmd
}

/// Launches an SSH session using an optional preferred terminal emulator and identity key file.
pub fn launch_ssh_with_options(
    conn: &Connection,
    identity_file: Option<&str>,
    preferred_terminal: Option<&str>,
) -> Result<Child, String> {
    check_launch_host(conn)?;

    let (term_name, _path) = resolve_terminal_emulator(preferred_terminal)?;

    let mut cmd = build_terminal_command(&term_name, conn, identity_file);
    cmd.spawn()
        .map_err(|e| format!("Failed to spawn terminal emulator '{}': {}", term_name, e))
}

/// Launches an SSH session in an available terminal emulator with an optional SSH identity key file.
pub fn launch_ssh_with_identity(
    conn: &Connection,
    identity_file: Option<&str>,
) -> Result<Child, String> {
    launch_ssh_with_options(conn, identity_file, None)
}

/// Launches an SSH session in an available terminal emulator.
pub fn launch_ssh(conn: &Connection) -> Result<Child, String> {
    let identity = if conn.advanced_settings.ssh_identity_file.trim().is_empty() {
        None
    } else {
        Some(conn.advanced_settings.ssh_identity_file.as_str())
    };
    launch_ssh_with_options(conn, identity, None)
}

/// Launches an SSH session honoring an optional preferred terminal emulator.
pub fn launch_ssh_with_terminal(
    conn: &Connection,
    preferred_terminal: Option<&str>,
) -> Result<Child, String> {
    let identity = if conn.advanced_settings.ssh_identity_file.trim().is_empty() {
        None
    } else {
        Some(conn.advanced_settings.ssh_identity_file.as_str())
    };
    launch_ssh_with_options(conn, identity, preferred_terminal)
}

/// Build command-line argument list for `remote-viewer` based on connection parameters.
pub fn build_spice_args(conn: &Connection) -> Vec<String> {
    let mut args = Vec::new();
    args.push(format!("--title={}", conn.name));

    if conn.advanced_settings.spice_fullscreen {
        args.push("--fullscreen".to_string());
    }

    if conn.advanced_settings.spice_scale_to_window {
        args.push("--auto-resize=always".to_string());
    }

    if conn.advanced_settings.spice_usb_redirect {
        args.push("--spice-usbredir-auto-redirect-filter=-1,-1,-1,-1,0".to_string());
    }

    let port = conn.resolve_port();
    let uri = format!("spice://{}", format_host_port(&conn.host, port));
    args.push(uri);
    args
}

pub fn build_vnc_args(conn: &Connection) -> Vec<String> {
    let mut args = vec![];

    if conn.advanced_settings.vnc_viewonly {
        args.push("-ViewOnly".to_string());
    }

    if conn.advanced_settings.vnc_shared {
        args.push("-Shared".to_string());
    }

    use crate::models::{VncColorLevel, VncEncodingOption};
    match conn.advanced_settings.vnc_encoding {
        VncEncodingOption::Tight => args.push("-PreferredEncoding=Tight".to_string()),
        VncEncodingOption::Zrle => args.push("-PreferredEncoding=ZRLE".to_string()),
        VncEncodingOption::Raw => args.push("-PreferredEncoding=Raw".to_string()),
        VncEncodingOption::Auto => {} // Auto is TigerVNC default
    }

    if conn.advanced_settings.vnc_fullscreen {
        args.push("-FullScreen=1".to_string());
    }

    if !conn.advanced_settings.vnc_clipboard {
        args.push("-AcceptClipboard=0".to_string());
        args.push("-SendClipboard=0".to_string());
    }

    match conn.advanced_settings.vnc_color_level {
        VncColorLevel::Full => {} // AutoSelect is default. Passing -FullColor=1 disables AutoSelect.
        VncColorLevel::Medium => args.push("-LowColorLevel=2".to_string()),
        VncColorLevel::Low => args.push("-LowColorLevel=1".to_string()),
        VncColorLevel::VeryLow => args.push("-LowColorLevel=0".to_string()),
    }

    if conn.advanced_settings.vnc_compress_level > 0 {
        args.push(format!(
            "-CompressLevel={}",
            conn.advanced_settings.vnc_compress_level
        ));
    }

    if conn.advanced_settings.vnc_quality_level > 0 {
        args.push(format!(
            "-QualityLevel={}",
            conn.advanced_settings.vnc_quality_level
        ));
    }

    args.push(format!(
        "{}::{}",
        bracket_ipv6(conn.host.trim()),
        conn.resolve_port()
    ));

    args
}

pub fn launch_vnc(conn: &Connection, password: Option<&str>) -> Result<Child, String> {
    launch_vnc_with_binary(conn, password, "vncviewer")
}

pub fn launch_vnc_with_binary(
    conn: &Connection,
    password: Option<&str>,
    vncviewer_bin: &str,
) -> Result<Child, String> {
    check_launch_host(conn)?;

    let mut cmd = viewer_command(vncviewer_bin, false);
    cmd.args(build_vnc_args(conn));

    // Keep the anonymous file open through spawn. The viewer owns the inherited descriptor
    // for reconnects, and the kernel releases it even if VER quits first.
    let _password_file = password
        .filter(|pass| !pass.is_empty())
        .map(|pass| configure_vnc_password(&mut cmd, pass))
        .transpose()?;

    cmd.spawn()
        .map_err(|err| format!("Failed to spawn {} process: {}", vncviewer_bin, err))
}

#[cfg(windows)]
struct VncPasswordGuard(PathBuf);

#[cfg(windows)]
impl Drop for VncPasswordGuard {
    fn drop(&mut self) {
        let path = self.0.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let _ = std::fs::remove_file(path);
        });
    }
}

#[cfg(any(unix, windows))]
fn encode_vnc_password(password: &str) -> Result<Vec<u8>, String> {
    use std::io::Write;

    let binary = if cfg!(windows) {
        "vncpasswd.exe"
    } else {
        "vncpasswd"
    };
    let mut command = Command::new(binary);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut encoder = command
        .arg("-f")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("Could not start TigerVNC's {binary}: {err}"))?;
    let wrote_password = writeln!(
        encoder.stdin.take().expect("vncpasswd has piped stdin"),
        "{}",
        password
    );
    let output = encoder
        .wait_with_output()
        .map_err(|err| format!("{binary} failed: {err}"))?;
    wrote_password.map_err(|err| format!("Could not send password to {binary}: {err}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(format!(
            "{binary} failed to generate an obfuscated password"
        ));
    }
    Ok(output.stdout)
}

#[cfg(unix)]
fn configure_vnc_password(cmd: &mut Command, password: &str) -> Result<std::fs::File, String> {
    use std::io::{Seek, Write};
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::process::CommandExt;

    let encoded = encode_vnc_password(password)?;
    // SAFETY: the name is a terminated C string and a successful call returns a new fd.
    let fd = unsafe { libc::memfd_create(c"ver-vnc-password".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(format!(
            "Could not create VNC password buffer: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    // SAFETY: file owns fd and no other thread can close it before this call.
    if unsafe { libc::fchmod(fd, 0o600) } != 0 {
        return Err(format!(
            "Could not protect VNC password buffer: {}",
            std::io::Error::last_os_error()
        ));
    }
    file.write_all(&encoded)
        .and_then(|_| file.rewind())
        .map_err(|err| format!("Could not write VNC password buffer: {}", err))?;

    let fd = file.as_raw_fd();
    cmd.arg("-passwd").arg(format!("/proc/self/fd/{}", fd));
    // SAFETY: this callback only invokes async-signal-safe fcntl in the forked child.
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(file)
}

#[cfg(windows)]
fn configure_vnc_password(cmd: &mut Command, password: &str) -> Result<VncPasswordGuard, String> {
    let encoded = encode_vnc_password(password)?;
    let path = env::temp_dir().join(format!("ver-vnc-{}.pwd", uuid::Uuid::new_v4()));
    std::fs::write(&path, encoded)
        .map_err(|err| format!("Could not write VNC password file: {}", err))?;
    cmd.arg("-passwd").arg(&path);
    Ok(VncPasswordGuard(path))
}

#[cfg(not(any(unix, windows)))]
fn configure_vnc_password(_cmd: &mut Command, _password: &str) -> Result<(), String> {
    Err("VNC password passing is not supported on this platform".into())
}

/// Spawns a `remote-viewer` SPICE session detached from parent process group.
pub fn launch_spice(conn: &Connection, password: Option<&str>) -> Result<Child, String> {
    launch_spice_with_binary(conn, password, "remote-viewer")
}

/// Escape a string value according to the GLib `GKeyFile` specification so
/// `remote-viewer` parses the exact value and cannot be injected with new keys or groups.
fn escape_keyfile_value(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    let mut leading = true;
    for ch in value.chars() {
        match ch {
            ' ' if leading => escaped.push_str("\\s"),
            '\t' => {
                leading = false;
                escaped.push_str("\\t");
            }
            '\n' => {
                leading = false;
                escaped.push_str("\\n");
            }
            '\r' => {
                leading = false;
                escaped.push_str("\\r");
            }
            '\\' => {
                leading = false;
                escaped.push_str("\\\\");
            }
            other => {
                leading = false;
                escaped.push(other);
            }
        }
    }
    escaped
}

fn spice_connection_data(conn: &Connection, password: &str) -> String {
    let host = conn.host.trim().trim_matches(['[', ']']);
    format!(
        "[virt-viewer]\ntype=spice\nhost={}\nport={}\npassword={}\n",
        escape_keyfile_value(host),
        conn.resolve_port(),
        escape_keyfile_value(password),
    )
}

fn spice_command(conn: &Connection, has_password: bool, binary: &str) -> Command {
    let mut args = build_spice_args(conn);
    if has_password {
        // remote-viewer accepts a connection settings file from stdin with URI '-'.
        *args.last_mut().expect("SPICE arguments include a URI") = "-".into();
    }
    let mut cmd = viewer_command(binary, has_password);
    cmd.env_remove("SPICE_PASSWORD").args(args);
    cmd
}

fn launch_spice_with_binary(
    conn: &Connection,
    password: Option<&str>,
    binary: &str,
) -> Result<Child, String> {
    check_launch_host(conn)?;

    let password = password.filter(|p| !p.is_empty());
    let mut child = spice_command(conn, password.is_some(), binary)
        .spawn()
        .map_err(|e| format!("Failed to spawn remote-viewer process: {}", e))?;
    if let Some(password) = password {
        use std::io::Write;
        let data = spice_connection_data(conn, password);
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(error) = stdin.write_all(data.as_bytes()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Failed to send SPICE credentials: {}", error));
            }
        }
    }
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Protocol;

    #[cfg(unix)]
    #[test]
    fn spice_credentials_are_escaped_and_sent_only_through_stdin() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let shim = dir.path().join("remote-viewer");
        std::fs::write(&shim, "#!/bin/sh\ncat\n").unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o700)).unwrap();
        let conn = Connection {
            host: "2001:db8::1".into(),
            protocol: Protocol::Spice,
            port: 5901,
            ..Default::default()
        };
        let password = " leading \\secret\n[virt-viewer]\nhost=attacker\r\n尾 ";
        let cmd = spice_command(&conn, true, shim.to_str().unwrap());
        assert_eq!(cmd.get_args().last().unwrap(), "-");
        assert!(cmd
            .get_args()
            .all(|arg| !arg.to_string_lossy().contains("secret")));
        assert!(cmd
            .get_envs()
            .any(|(key, value)| key == "SPICE_PASSWORD" && value.is_none()));
        let output = launch_spice_with_binary(&conn, Some(password), shim.to_str().unwrap())
            .unwrap()
            .wait_with_output()
            .unwrap();
        assert!(output.status.success());
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        let mut section = String::new();
        let mut parsed = std::collections::HashMap::new();
        for line in stdout.lines() {
            if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = s.to_string();
            } else if let Some((k, v)) = line.split_once('=') {
                assert_eq!(section, "virt-viewer");
                let prev = parsed.insert(k.to_string(), unescape_keyfile_value(v));
                assert!(prev.is_none(), "Duplicate key injected: {}", k);
            }
        }
        assert_eq!(parsed.get("type").map(String::as_str), Some("spice"));
        assert_eq!(parsed.get("password").map(String::as_str), Some(password));
        assert_eq!(parsed.get("host").map(String::as_str), Some("2001:db8::1"));
        assert_eq!(parsed.get("port").map(String::as_str), Some("5901"));
    }

    #[cfg(unix)]
    fn unescape_keyfile_value(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        let mut chars = value.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('s') => out.push(' '),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn test_build_rdp_args_standard() {
        let conn = Connection {
            host: "rdp.example.com".to_string(),
            port: 3389,
            username: "administrator".to_string(),
            advanced_settings: crate::models::AdvancedSettings {
                clipboard_sharing: true,
                rdp_color_depth: RdpColorDepth::TrueColor32,
                rdp_multimon: true,
                rdp_fullscreen: true,
                rdp_audio: true,
                rdp_gateway: "gw.example.test:443".into(),
                rdp_cert_handling: RdpCertHandling::Ignore,
                ..Default::default()
            },
            ..Default::default()
        };

        let args = build_rdp_args(&conn, Some("MySecretPass"));

        assert!(args.contains(&"/v:rdp.example.com:3389".to_string()));
        assert!(args.contains(&"/u:administrator".to_string()));
        // Security: Ensure password is never passed via argv
        assert!(!args.iter().any(|a| a.starts_with("/p:")));
        assert!(args.contains(&"/cert:ignore".to_string()));
        assert!(args.contains(&"/dynamic-resolution".to_string()));
        assert!(args.contains(&"+clipboard".to_string()));
        assert!(!args.contains(&"-clipboard".to_string()));
        assert!(args.contains(&"/gateway:g:gw.example.test:443".to_string()));
        assert!(args.contains(&"/bpp:32".to_string()));
        assert!(args.contains(&"/multimon".to_string()));
        assert!(args.contains(&"/f".to_string()));
        assert!(args.contains(&"/sound".to_string()));
    }

    #[test]
    fn test_build_rdp_args_default_port_resolution() {
        let conn = Connection {
            protocol: Protocol::Rdp,
            host: "10.0.0.1".to_string(),
            port: 0, // Default port should resolve to 3389
            ..Default::default()
        };

        let args = build_rdp_args(&conn, None);
        assert!(args.contains(&"/v:10.0.0.1:3389".to_string()));
        assert!(args.contains(&"-clipboard".to_string()));
        assert!(!args.contains(&"+clipboard".to_string()));
    }

    #[test]
    fn test_build_rdp_args_cert_handling_modes() {
        let mut conn = Connection {
            host: "10.0.0.1".to_string(),
            ..Default::default()
        };

        conn.advanced_settings.rdp_cert_handling = RdpCertHandling::Ignore;
        assert!(build_rdp_args(&conn, None).contains(&"/cert:ignore".to_string()));

        conn.advanced_settings.rdp_cert_handling = RdpCertHandling::Tofu;
        assert!(build_rdp_args(&conn, None).contains(&"/cert:tofu".to_string()));

        conn.advanced_settings.rdp_cert_handling = RdpCertHandling::Deny;
        assert!(build_rdp_args(&conn, None).contains(&"/cert:deny".to_string()));

        conn.advanced_settings.rdp_cert_handling = RdpCertHandling::Ask;
        let ask_args = build_rdp_args(&conn, None);
        assert!(!ask_args.iter().any(|a| a.starts_with("/cert:")));
    }

    #[test]
    fn test_build_rdp_args_security_protocols() {
        let mut conn = Connection {
            host: "10.0.0.1".to_string(),
            ..Default::default()
        };

        conn.advanced_settings.rdp_security = RdpSecurityProtocol::Auto;
        assert!(build_rdp_args(&conn, None).contains(&"/auth-pkg-list:!kerberos".to_string()));

        conn.advanced_settings.rdp_security = RdpSecurityProtocol::Nla;
        let nla_args = build_rdp_args(&conn, None);
        assert!(nla_args.contains(&"/sec:nla".to_string()));
        assert!(nla_args.contains(&"/auth-pkg-list:!kerberos".to_string()));

        conn.advanced_settings.rdp_security = RdpSecurityProtocol::Tls;
        assert!(build_rdp_args(&conn, None).contains(&"/sec:tls".to_string()));

        conn.advanced_settings.rdp_security = RdpSecurityProtocol::Rdp;
        assert!(build_rdp_args(&conn, None).contains(&"/sec:rdp".to_string()));

        conn.advanced_settings.rdp_security = RdpSecurityProtocol::Ext;
        assert!(build_rdp_args(&conn, None).contains(&"/sec:ext".to_string()));
    }

    #[test]
    fn test_build_ssh_args_custom_port() {
        let conn = Connection {
            protocol: Protocol::Ssh,
            host: "bastion.example.com".to_string(),
            port: 2222,
            username: "devops".to_string(),
            ..Default::default()
        };

        let args = build_ssh_args(&conn);

        assert_eq!(args[0], "ssh");
        assert_eq!(args[1], "-p");
        assert_eq!(args[2], "2222");
        assert_eq!(args[3], "--");
        assert_eq!(args[4], "devops@bastion.example.com");
    }

    #[test]
    fn test_build_ssh_args_default_port_22() {
        let conn = Connection {
            protocol: Protocol::Ssh,
            host: "shell.example.com".to_string(),
            port: 22,
            username: "root".to_string(),
            ..Default::default()
        };

        let args = build_ssh_args(&conn);

        assert_eq!(args, vec!["ssh", "--", "root@shell.example.com"]);
    }

    #[test]
    fn test_build_ssh_args_with_identity_file() {
        let conn = Connection {
            protocol: Protocol::Ssh,
            host: "secure.example.com".to_string(),
            port: 2222,
            username: "admin".to_string(),
            ..Default::default()
        };

        let args = build_ssh_args_with_identity(&conn, Some("/home/user/.ssh/id_ed25519"));

        assert_eq!(
            args,
            vec![
                "ssh",
                "-p",
                "2222",
                "-i",
                "/home/user/.ssh/id_ed25519",
                "--",
                "admin@secure.example.com"
            ]
        );
    }

    #[test]
    fn test_build_ssh_args_tilde_expansion() {
        let conn = Connection {
            protocol: Protocol::Ssh,
            host: "bastion.example.com".to_string(),
            port: 22,
            username: "devops".to_string(),
            ..Default::default()
        };

        let args = build_ssh_args_with_identity(&conn, Some("~/.ssh/id_ed25519"));
        if let Some(home) = dirs::home_dir() {
            let expected_key = home.join(".ssh/id_ed25519").to_string_lossy().to_string();
            assert_eq!(
                args,
                vec![
                    "ssh",
                    "-i",
                    &expected_key,
                    "--",
                    "devops@bastion.example.com"
                ]
            );
        }
    }

    #[test]
    fn test_build_rdp_args_hw_accel_no_conflict_with_gfx() {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "192.168.1.1".to_string();
        conn.advanced_settings.rdp_color_depth = RdpColorDepth::TrueColor32;
        conn.advanced_settings.rdp_hw_accel = true;

        let args = build_rdp_args(&conn, None);
        assert!(args.contains(&"-gfx".to_string()));
        assert!(!args.contains(&"/gfx".to_string()));
    }

    #[test]
    fn test_format_host_port_ipv6() {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "2001:db8::1".to_string();
        conn.port = 3389;

        let args = build_rdp_args(&conn, None);
        assert!(args.contains(&"/v:[2001:db8::1]:3389".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn vnc_viewer_can_reopen_its_anonymous_password_file() {
        if find_binary_in_path("vncpasswd").is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let viewer = shim(
            dir.path(),
            r#"test "$2" = -passwd && test "$(wc -c < "$3")" = 8 && test "$(wc -c < "$3")" = 8"#,
        );
        let conn = Connection {
            host: "127.0.0.1".into(),
            ..Connection::new_with_protocol(Protocol::Vnc)
        };
        let mut child = launch_vnc_with_binary(&conn, Some("dummy_password"), &viewer).unwrap();
        assert!(child.wait().unwrap().success());
        assert!(
            launch_vnc_with_binary(&conn, Some("dummy_password"), "/nonexistent/viewer").is_err()
        );
    }

    #[test]
    fn test_detect_terminal_emulator_candidates_list() {
        #[cfg(unix)]
        assert_eq!(
            TERMINAL_CANDIDATES,
            &[
                "ptyxis",
                "kgx",
                "gnome-terminal",
                "konsole",
                "alacritty",
                "foot",
                "wezterm",
                "xterm"
            ]
        );
        #[cfg(windows)]
        assert_eq!(
            TERMINAL_CANDIDATES,
            &[
                "wt.exe",
                "alacritty.exe",
                "wezterm.exe",
                "ssh.exe",
                "pwsh.exe",
                "powershell.exe"
            ]
        );
    }

    #[test]
    fn test_launch_rdp_empty_host_validation() {
        let conn = Connection::default();
        assert!(launch_rdp(&conn, None).is_err());
    }

    #[test]
    fn test_launch_ssh_empty_host_validation() {
        let conn = Connection::default();
        assert!(launch_ssh(&conn).is_err());
    }

    #[test]
    fn test_build_vnc_args() {
        use crate::models::{VncColorLevel, VncEncodingOption};
        let mut conn = Connection::new_with_protocol(Protocol::Vnc);
        conn.name = "Test VNC".to_string();
        conn.host = "192.168.1.100".to_string();
        conn.port = 5900;
        conn.advanced_settings.vnc_shared = true;
        conn.advanced_settings.vnc_encoding = VncEncodingOption::Tight;
        conn.advanced_settings.vnc_color_level = VncColorLevel::Full;

        let args = build_vnc_args(&conn);
        assert!(args.contains(&"-Shared".to_string()));
        assert!(args.contains(&"-PreferredEncoding=Tight".to_string()));
        assert!(args.contains(&"192.168.1.100::5900".to_string()));
    }

    #[cfg(unix)]
    fn shim(dir: &std::path::Path, script: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("ssh");
        std::fs::write(&path, format!("#!/bin/sh\n{}\n", script)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn test_build_ssh_args_with_jump_hosts_and_forwards() {
        let mut conn = Connection::new_with_protocol(Protocol::Ssh);
        conn.host = "internal".into();
        conn.advanced_settings.ssh_jump_host = "me@bastion:2222,second".into();
        conn.advanced_settings.ssh_forwards = vec![
            crate::models::SshForward::parse("L 8080:localhost:80").unwrap(),
            crate::models::SshForward::parse("D 1080").unwrap(),
        ];
        let args = build_ssh_args(&conn);
        assert_eq!(
            args,
            [
                "ssh",
                "-J",
                "me@bastion:2222,second",
                "-L",
                "8080:localhost:80",
                "-D",
                "1080",
                "--",
                "internal"
            ]
        );
    }

    #[test]
    fn vnc_explicit_ports_support_low_numbers_and_ipv6() {
        let mut conn = Connection::new_with_protocol(Protocol::Vnc);
        conn.host = "vnc.example.test".into();
        conn.port = 80;
        assert_eq!(
            build_vnc_args(&conn).last().unwrap(),
            "vnc.example.test::80"
        );
        conn.host = "2001:db8::1".into();
        assert_eq!(build_vnc_args(&conn).last().unwrap(), "[2001:db8::1]::80");
    }

    #[cfg(not(windows))]
    #[test]
    fn rdp_proxy_keeps_the_original_server_and_certificate_policy() {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "rdp.example.test".into();
        conn.port = 3391;

        for proxy_port in [40123, 40124] {
            let cmd = rdp_command(&conn, true, Some(proxy_port));
            let args: Vec<_> = cmd.get_args().collect();
            assert!(args.contains(&std::ffi::OsStr::new("/v:rdp.example.test:3391")));
            assert!(args.contains(&std::ffi::OsStr::new("/cert:tofu")));
            assert!(args.contains(&std::ffi::OsStr::new(&format!(
                "/proxy:http://127.0.0.1:{}",
                proxy_port
            ))));
        }
    }

    #[test]
    fn rdp_microsoft_account_domain_combines_into_username() {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "192.168.50.5".into();
        conn.username = "alice@outlook.com".into();
        conn.advanced_settings.rdp_domain = "MicrosoftAccount".into();

        let args = build_rdp_args(&conn, None);
        assert!(args.contains(&"/u:MicrosoftAccount\\alice@outlook.com".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("/d:")));
    }

    #[test]
    fn mstsc_rdp_content_uses_tunnel_port_when_present() {
        let mut conn = Connection::new_with_protocol(Protocol::Rdp);
        conn.host = "10.0.0.50".into();
        conn.port = 3389;
        conn.username = "admin".into();
        conn.advanced_settings.rdp_domain = "CORP".into();

        let direct = build_mstsc_rdp_content(&conn, None);
        assert!(direct.contains("full address:s:10.0.0.50:3389"));
        assert!(direct.contains("domain:s:CORP"));

        let tunnelled = build_mstsc_rdp_content(&conn, Some(54321));
        assert!(tunnelled.contains("full address:s:127.0.0.1:54321"));
    }

    #[test]
    fn windows_terminal_commands_build_expected_args() {
        let mut conn = Connection::new_with_protocol(Protocol::Ssh);
        conn.host = "server.example.com".into();
        conn.username = "ops".into();

        let wt = build_terminal_command("wt.exe", &conn, None);
        let wt_args: Vec<_> = wt
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(wt_args[0], "new-tab");
        assert_eq!(wt_args[1], "--");
        assert_eq!(wt_args[2], "ssh");

        let direct_ssh = build_terminal_command("ssh.exe", &conn, None);
        let ssh_args: Vec<_> = direct_ssh
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(ssh_args.first().map(String::as_str), Some("--"));
        assert_eq!(
            ssh_args.last().map(String::as_str),
            Some("ops@server.example.com")
        );
    }

    #[test]
    fn resolve_terminal_emulator_reports_missing_preference() {
        let err = resolve_terminal_emulator(Some("ver-nonexistent-terminal-9999")).unwrap_err();
        assert!(err.contains("ver-nonexistent-terminal-9999"));
        assert!(err.contains("Preferences"));
    }
}
