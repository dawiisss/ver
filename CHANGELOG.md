# Changelog

All notable changes to **VER (Very Easy Remote Manager)** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Added
- **Shared Credential Profiles**: Create reusable credential profiles (username, RDP domain, SSH identity key, and OS keyring password under `credential:<id>`) from the toolbar key button, **Preferences → Credential profiles**, or the connection editor's **Authentication** section. Updating a profile automatically updates every linked host.
- **Preferences & Window Persistence**: Choose a preferred SSH terminal emulator, toggle **Close Window to System Tray**, enable or disable startup reachability probes, configure periodic background reachability probing (30s / 1m / 5m), and automatically persist and restore the main window size and position.
- **Sidebar Organization, Notes & Tags**: Collapse and expand sidebar groups (persisted across restarts), filter by protocol (`All`, `RDP`, `SSH`, `VNC`, `SPICE`) or `Online` status, add comma-separated `#tags` and multi-line notes (all searchable in the sidebar), and right-click any sidebar row for a quick context menu (**Connect**, **Pin/Unpin**, **Wake-on-LAN**, **Copy Host**, **Duplicate**, **Delete**).

## [2.1.0] - 2026-12-27

### Added
- Check for stable GitHub releases from **Preferences → Software updates** or **About VER**. Startup checks are off by default. When a newer version is available, the toolbar shows **Update**.
- **Install update** supports x86-64 release builds at `~/.local/bin/ver`, user-owned AppImages in the home directory, and writable Windows portable copies named `ver.exe`. Other installations can use **View release** or their package manager.
- Downloads start only when you choose to install. VER checks the package size, GitHub-provided SHA-256 checksum, and executable format before replacement. Finish your sessions, quit VER with `Ctrl+Q`, and reopen it to use the new version.
- Use `Tab` and `Shift+Tab` to move between fields, `Enter` to select the first search result, and `Esc` to close a dialog or clear the search filter.

### Changed
- Reorganized the sidebar and connection editor, labeled **Quick Connect** and **Discover**, and refreshed both themes.
- **New** starts a draft that stays in memory until you save it. VER asks before discarding edits when you switch profiles or quit.
- Consolidated connection setup, session retries, profile loading, and shared UI controls. Session logs are now copied only when you click **Copy Log**.
- Release builds now reject tags that disagree with the version in `Cargo.toml`, preventing repeated update prompts after installation.

### Fixed
- Fixed a crash caused by truncating a session error message in the middle of a multibyte Unicode character.
- Kept **Copy Log**, **Edit Settings**, and **Retry** visible at the minimum window size and improved the contrast of dialog close buttons in light mode.
- Prevented delayed keyring reads from overwriting newly typed passwords and delayed reachability checks from showing the previous host's status.
- VER now reports errors when saving preferences or updating a password in the system keyring.

## [2.0.0] - 2026-12-26

### Changed
- **Migrated UI from GTK4 + Libadwaita to Iced 0.14 (`iced_aw` 0.14)**: Rebuilt the entire frontend in pure Rust using Iced's Elm architecture with native Tokio integration, reactive rendering, bundled SVG icons, and zero GTK/GLib/Libadwaita dependencies.
- **Custom Frameless CSD Header Bar**: Replaced the OS window titlebar with a draggable client-side header bar featuring Minimize, Maximize/Restore, and Hide-to-Tray/Close controls plus frameless edge resize handles.
- **Daemon Mode for Wayland Close-to-Tray**: Switched to `iced::daemon` so pressing Close genuinely hides the window on Wayland while keeping background sessions, SSH tunnels, and the system tray alive.
- **Cross-Platform Network Discovery**: Replaced raw `unsafe libc::getifaddrs` with safe cross-platform `if-addrs` interface enumeration across Linux and Windows.
- **Simplified Linux Packaging & CI**: Dropped `libgtk-4`, `libadwaita-1`, and `xvfb` from CI workflows and `.deb` / Arch `pacman` packaging scripts.

### Added
- **Full Windows Support**:
  - **Windows Credential Manager** backend (`keyring`) for secure password storage.
  - **Native Windows System Tray** (`tray-icon`) with left-click restore, pinned launches, and Recent submenu.
  - **Windows Protocol Launchers**: Native `mstsc.exe` (via password-free temporary `.rdp` profiles with SSH tunnel support) plus automatic `wfreerdp` `/from-stdin:force` support when installed; `wt.exe` / Alacritty / WezTerm / PowerShell / built-in `ssh.exe` for SSH; `vncviewer.exe` + `vncpasswd.exe` for VNC; `remote-viewer.exe` for SPICE.
  - **Windows SSH Tunnels**: Loopback TCP forwarding (`ssh.exe -N -L`) without Unix `ControlMaster` sockets.
  - **Embedded Windows Icon & Resources**: Multi-resolution `.ico` embedded into `ver.exe` via `build.rs` (`winresource`), with `windows_subsystem = "windows"` on release builds.
  - **Windows CI & Release Packaging**: Added `windows-latest` GitHub Actions CI testing and portable `ver-windows-x86_64-<tag>.zip` release artifacts.
- **In-App Connection Failure Diagnostics & Changed-Certificate Handling**: Preserves full stdout/stderr and exit codes on failed sessions with Copy Log, Retry, and a dedicated **Host Certificate Changed** review card featuring a safely validated **Trust New Certificate & Retry** button.
- **Interactive RDP Credentials Modal**: Prompts for Username, Domain, and Password (with opt-in save to connection & keyring) when launching an RDP/XRDP connection without a stored password.
- **UI/UX Enhancements**: Double-click sidebar rows to connect, `Up`/`Down` keyboard navigation, `Ctrl+S` quick save with highlighted dirty-Save indicator, reachability status dot hover tooltips, selective multi-select JSON export checklist, Quick Connect recent-connection shortcuts, and automated 30-second post-Wake-on-LAN online polling.

### Fixed
- **FreeRDP 3 Microsoft Account Authentication**: Automatically combines `Domain = MicrosoftAccount` with `@`-formatted usernames into `/u:MicrosoftAccount\<email>` (omitting `/d:`) so Windows NLA accepts Microsoft account logins cleanly.
- **SPICE & Tray GTK Decoupling**: Replaced `gtk::glib::KeyFile` with a pure-Rust GKeyFile-spec INI escaper and replaced `gdk_pixbuf` with `png` decoding.

## [1.6.1] - 2026-12-03

### Security
- Importing with *Overwrite* gives a connection a new ID when its protocol, host, port, user, RDP domain or gateway, or SSH tunnel server changes, and deletes the old saved password, so a stored password is never sent to a different server.
- If a corrupt configuration file cannot be backed up, VER reports it and refuses to save over it instead of reporting a backup and destroying the only copy.
- VER now protects the connection library and preferences from later writes if it loses read access to their directory. Partially unreadable libraries are backed up and their readable entries are kept.
- Disabling RDP clipboard sharing explicitly turns it off in FreeRDP. SSH tunnels create their socket directory with owner-only permissions.

### Fixed
- Refreshing reachability while a check is running no longer lets the older results overwrite the newer ones.
- Restoring a backup preserves separate accounts on the same endpoint, including when only part of the backup is selected.
- Quick Connect clears a previous destination when the new address is invalid. Recent connections record saved profiles after their viewer or terminal starts. Auto-connect can recover the most recent saved profile from older history.
- VER blocks duplicate launches while a profile’s SSH tunnel is opening, including when the profile is edited to use a direct connection. Tunneled RDP retains the original destination for certificate checks.
- RDP and XRDP launches pass the configured RD Gateway to FreeRDP. RDP file import reads UTF-16 files with or without a byte-order mark and reports missing destinations.
- SSH config imports give each alias its own destination when a multi-alias host block omits `HostName`.
- User installs put desktop files and icons under `XDG_DATA_HOME` and the executable in `~/.local/bin`. The uninstaller also removes files from the older layout.
- Restore the main window if the system tray becomes unavailable.

## [1.6.0] - 2026-10-31

### Added
- Pin connections with the star button on their sidebar row or <kbd>Ctrl+P</kbd>. Pinned connections are listed first, under a "Pinned" header.
- A Recent Connections menu in the header bar lists the last five connections launched.
- The tray menu launches pinned connections directly and recent connections from a "Recent" submenu.
- SSH jump hosts (`ssh -J`) and local, remote and dynamic (SOCKS) port forwards for SSH connections.
- RDP, XRDP, VNC and SPICE connections can be tunnelled through an SSH server. VER opens the tunnel in the background, starts the viewer once it is ready, and closes it when the session ends. Tunnel output appears in the session log.
- Import `ProxyJump` and `LocalForward`/`RemoteForward`/`DynamicForward` from `~/.ssh/config`, and SSH tunnel settings from Remmina profiles.

### Changed
- Reachability for tunnelled and jump-host connections checks the first SSH hop, since the target is often unreachable directly.

### Security
- Refuse to launch any viewer for a host that starts with `-`, and reject such hosts when validating connections, so imported profiles cannot inject `vncviewer` options.
- Store VNC password files in the per-user runtime directory (`$XDG_RUNTIME_DIR`) instead of `/tmp`.

### Fixed
- SSH config import no longer applies directives from wildcard `Host` patterns or conditional `Match` blocks to unrelated hosts. `Host *` and `Match all` still supply defaults, and `Key = value` spacing is parsed.
- Remmina import treats `viewmode=1` as windowed and view modes 2–4 as fullscreen; the mapping was inverted.
- Connections imported or loaded without a port now default to their protocol's port (22 for SSH, 5900 for VNC/SPICE) instead of 3389.
- Wake-on-LAN reports send failures instead of always showing "packet sent" and polling for 30 seconds.
- Keep the VNC password file until the viewer exits, so authentication on slow connections and reconnects no longer fails after 10 seconds. Report password file errors instead of silently launching without a password.
- Track SSH sessions in GNOME Terminal with `--wait`. When another terminal hands the session to an already running instance, say that it cannot be tracked or disconnected instead of reporting that it ended.

## [1.5.2] - 2026-10-17

### Security
- Pass SPICE credentials as escaped connection settings over stdin, and remove `SPICE_PASSWORD` from the child environment.
- Return and display keyring read, write, and deletion errors. Retry failed initialization and bound requests to 30 seconds.

### Fixed
- Load passwords asynchronously, guard against stale selection results, and preserve unread passwords when saving unrelated settings.
- Commit connection changes to disk before updating in-memory state and sidebar rows. Keep import and Quick Connect entries open when saving fails.
- Report preference save failures and restore their previous values.
- Include ports in import conflict matching, repair duplicate IDs while preserving legacy keyring IDs, and assign unique names to repeated imports.
- Reject malformed or unsupported JSON backup envelopes while continuing to accept earlier backups and unfinished connections.
- Prevent non-ASCII MAC input from panicking during byte slicing and preserve significant password whitespace in Quick Connect.

### Added
- Discovery interface selection using actual IPv4 netmasks, editable CIDR ranges, scan progress, and cancellation. Limit individual scans to 4096 hosts.
- Bounded session output queues, bounded reads for output without newlines, and retained log limits of 2000 lines and 256K characters with undo disabled.
- Regression coverage for persistence failures, keyring failures, credential transport, import integrity, subnet ranges, and log limits. Live keyring integration tests are opt-in.

## [1.5.1] - 2026-10-13

### Security
- **SSH Target Flag Injection Protection**: Inserted `--` command delimiter before SSH remote host targets to prevent parameter injection attacks.
- **Pango Dynamic Markup Injection Protection**: Explicitly disabled markup rendering (`.use_markup(false)`) across dynamic labels and subtitles in Sidebar, Discovery, Import, and Export dialogs to prevent Pango markup injection from untrusted remote hostnames or service banners.
- **Strict MAC Address Validation & Normalization**: Enforced validation and normalized uppercase hex formatting for MAC addresses via `network::parse_mac_address` to prevent malformed or malicious broadcast payloads.
- **VNC Temporary Password Cleanup on Spawn Error**: Ensured temporary VNC password files (`/tmp/ver_vnc_*.pwd`) are synchronously removed if viewer process spawning fails.
- **Keyring Thread & Session Protection**: Cached Secret Service Keyring instances via `OnceCell<Option<Keyring>>` to eliminate redundant D-Bus handshakes, and guarded against duplicate concurrent session spawns for active connections.

### Fixed
- **System Tray Window Restoration**: Reused existing hidden application window on tray activation and desktop entry launch instead of instantiating redundant duplicate windows.
- **Keyboard Shortcut Focus Scoping**: Scoped `Delete` and `Return` key accelerators to the connection list sidebar so form entry fields (e.g. typing in editor, quick connect, or search) are not intercepted.
- **Network Discovery Rescan Race Condition**: Replaced global scanning state flags with per-scan cancellation tokens, enabling immediate rescan without deadlocks or missed sweep events.
- **Editor Wake-on-LAN Stale State**: Propagated live unsaved editor fields (MAC, host, port, name) to Wake-on-LAN actions rather than falling back to stale saved connection data.
- **Delete Confirmation Name Verification**: Ensured delete confirmation modal verifies against current editor entry name.
- **Sidebar Connection Row Live Update**: Added dynamic connection row updates (`update_connection_row`) on connection save to immediately refresh title, subtitle, icon, and reachability indicator without requiring a full sidebar rebuild.
- **XRDP Protocol Export**: Included `Protocol::Xrdp` in `.rdp` export format generation.
- **FreeRDP Graphics Flag Collision**: Eliminated conflicting `-gfx` / `/gfx` arguments when hardware acceleration is toggled.
- **VNC Color Level Preference**: Applied default VNC color level preferences to newly created VNC connections.

### Changed
- **IPv6 Host-Port Formatting**: Standardized bracketed IPv6 formatting (`[host]:port`) across RDP, FreeRDP, and VNC command launchers via `format_host_port`.
- **SSH Identity Path Expansion**: Expanded leading tildes (`~/`) in SSH identity file paths to absolute home paths before process execution.
- **Deterministic Test Harness**: Extracted `launch_vnc_with_binary` in `launcher.rs` to allow deterministic unit testing of process spawn failure and temporary file cleanup on systems with `vncviewer` installed on `PATH`.

## [1.5.0] - 2026-10-13

### Security
- **Credential Protection in FreeRDP**: Removed password injection into command-line arguments (`/p:<pass>`) in `build_rdp_args`, enforcing password transmission strictly via stdin pipe (`/from-stdin:force`) to prevent leakage in `/proc` and `ps` (CWE-214).
- **VNC Temporary Password Cleanup & Validation**: Added availability verification for the `vncpasswd` tool and improved temporary password file cleanup to monitor client lifecycle instead of relying on an arbitrary 5-second sleep (CWE-377 / CWE-379).
- **Safe Process Termination**: Guarded `libc::kill` process group signaling with PID sanity checks (`pid > 1`) and child liveness verification to prevent accidental self-termination or signaling recycled PIDs.

### Added
- **Deduplication in Network Discovery**: Discovered network devices (RDP, VNC, SSH) already present in the user's connection library (matching host, port, protocol, or loopback/localhost equivalents) are automatically filtered out from the Network Discovery dialog. Clicking "Add" immediately imports the connection and removes the row from the discovered section with dynamic summary reporting.

### Fixed
- **System Tray Startup Panic**: Gracefully handle missing StatusNotifierItem DBus service on minimal compositors and window managers without crashing on launch.
- **Keyring Threading & Panic Safety**: Fixed Tokio runtime panic when invoking `get_password_sync` from `CurrentThread` runtimes; moved Secret Service operations on connection save/delete/duplicate to asynchronous GLib tasks to prevent freezing the GTK UI.
- **Rust MSRV Compatibility**: Replaced `usize::is_multiple_of` with standard modulo arithmetic in RDP file decoder to restore full compatibility with Rust 1.75+.
- **Executable Detection**: Enhanced `find_binary_in_path` to verify Unix executable permissions (`0o111`) rather than only file existence.
- **Network Probing Latency**: Added fast-path IP address parsing in `probe_host_sync` to bypass blocking libc `getaddrinfo` lookups when probing numeric IP addresses.
- **SSH Config Importer Wildcard Filtering**: Filter out pattern match directives containing `*` or `?` from imported connection aliases.
- **Corrupt File Recovery Alerts**: Added UI toast notification on startup alerting the user if a corrupt connection file was detected and backed up, preventing silent data loss upon subsequent save.
- **Missing Window and System Tray Icons**: Embedded 64x64 ARGB32 tray icon pixmap directly in `VerTray::icon_pixmap` over DBus so the tray indicator renders on all StatusNotifierItem hosts without requiring external disk assets. Added automatic icon caching to `~/.local/share/icons/hicolor` and `~/.local/share/pixmaps` on startup, registered GTK icon theme search paths, and explicitly set `.icon_name("io.github.dawiisss.ver")` on `ApplicationWindow` to eliminate broken window icon placeholders in the top-left corner.

### Changed
- **Model Cleanliness**: Maintained legacy `color_depth: u8` in `AdvancedSettings` with serde defaults for complete backward configuration compatibility while standardizing internal usage on `rdp_color_depth: RdpColorDepth`.
- **Test Consolidation**: Consolidated scratch integration tests into unit test suites and removed redundant test files.
- **Repository Hygiene**: Purged untracked precompiled binary distribution archives from the workspace.

## [1.4.0] - 2026-08-18

### Added
- **Keyboard Accelerators & Shortcuts**:
  - Added <kbd>Delete</kbd> accelerator in main window to trigger connection deletion with confirmation dialog.
  - Added <kbd>F1</kbd> (Open Shortcuts Window) and <kbd>Ctrl+R</kbd> (Probe / Refresh) accelerator entries in the `GtkShortcutsWindow` cheat sheet.
- **In-Dialog Visual Validation & Banners**:
  - Added `adw::Banner` visual feedback in Quick Connect dialog for target format validation errors.
  - Added `adw::Banner` in Export dialog displaying format requirements (e.g., RDP single-connection export) and surfacing file write error messages.
- **Confirmation Prompts for Destructive Actions**:
  - Added modal `adw::MessageDialog` confirmation prompts when deleting connections via the Connection Editor delete button or <kbd>Delete</kbd> key accelerator.
- **Smart Port Preservation**:
  - Added protocol default tracking in Connection Editor to only auto-update port numbers if matching the previous protocol's default, preserving custom configured ports (e.g., `2222`, `3390`).
- **Thread Cancellation in Network Discovery**:
  - Added `Arc<AtomicBool>` cancellation tokens in local network discovery worker threads to immediately terminate background subnet sweeps upon dialog dismissal or re-scan.
- **Unit & Prober Test Coverage**:
  - Added unit test suite in `src/prober.rs` validating `HostStatus` display methods and TCP stream probing.

### Security
- **Terminal Emulator Argument Shell Escaping**:
  - Added safe POSIX argument escaping for single-command terminal launchers (e.g., `kgx` / GNOME Console via `-e`), preventing injection or argument splitting on paths with spaces or special characters.
- **VNC Temporary Password Cleanup Hardening**:
  - Enforced strict `0600` permissions on temporary VNC password files with asynchronous cleanup upon viewer process spawn.

### Changed
- **Prober Timeout Budgeting**:
  - Updated TCP prober to calculate and distribute remaining timeout (`per_addr_timeout = timeout - elapsed`) across multi-IP resolved hosts, preventing total probe time from exceeding requested timeouts.
- **Unified Host & Port Parsing**:
  - Consolidated duplicate host/port parsing logic across RDP and Remmina importers into a shared, robust `parse_host_port` function in `src/importers/mod.rs` supporting IPv4, bracketed IPv6, and hostnames.

### Fixed
- **Storage Error Propagation & Surfacing**:
  - Fixed `load_connections_from_path` and `load_config_from_path` to distinguish non-existent files (`ErrorKind::NotFound`) from permission or disk I/O errors (`EACCES`), propagating genuine errors instead of silently returning empty configurations.
  - Added `adw::Toast` notifications in main window to surface storage save failures and keyring deletion errors.
- **RDP File UTF-16 / BOM Decoding**:
  - Implemented multi-encoding decoding (`decode_rdp_bytes`) supporting UTF-16LE/BE with BOM, UTF-8 with BOM, and standard Windows `mstsc` UTF-16 exports without BOM.
- **OpenSSH Config Directive Precedence**:
  - Fixed directive parsing in `src/importers/ssh_config.rs` to enforce OpenSSH's standard "first-match-wins" precedence rule so specific host directives are not overridden by wildcard sections.
- **Test Assertion Coverage**:
  - Fixed `tests/serde_test.rs` to assert deserialized field values explicitly instead of printing to stdout.

## [1.3.1] - 2026-08-17

### Changed
- **Branding & Identity**: Updated project title to **VER - Very Easy Remote Manager** across the application, desktop metadata, and documentation.
- **Documentation Overhaul**: Added Table of Contents, moved Quick Install to top of README, added Runtime Dependencies guidance, and documented low memory footprint (~25 MB RAM).
- **Build Reproducibility**: Added `Cargo.lock` to version control for deterministic builds across all platforms and CI runners.

## [1.3.0] - 2026-08-15

### Added
- **Quick Connect Bar (<kbd>Ctrl+K</kbd>)**:
  - Global Quick Connect dialog accessible from the header bar or keyboard shortcut.
  - Multi-protocol URI and shorthand syntax parser supporting `ssh://`, `rdp://`, `vnc://`, `spice://`, `xrdp://`, `user@host:port`, `user@host`, plain IPs/hostnames, and IPv6 brackets (`[fe80::1]:22`).
  - Dynamic live field auto-population supporting instant ad-hoc connection ("Connect") and persistent saving ("Save & Connect").
- **Global Keyboard Accelerators & Shortcuts Overlay (<kbd>Ctrl+?</kbd> / <kbd>F1</kbd>)**:
  - Registered GNOME accelerators: <kbd>Ctrl+K</kbd> (Quick Connect), <kbd>Ctrl+N</kbd> (New Connection), <kbd>Ctrl+F</kbd> (Search), <kbd>Ctrl+I</kbd> (Import), <kbd>Ctrl+E</kbd> (Export), <kbd>Ctrl+D</kbd> (Discovery), <kbd>Ctrl+,</kbd> (Preferences), <kbd>F5</kbd> / <kbd>Ctrl+R</kbd> (Refresh Reachability), <kbd>Enter</kbd> (Launch), <kbd>Delete</kbd> (Remove), and <kbd>Ctrl+Q</kbd> (Quit).
  - Built a native `GtkShortcutsWindow` cheat sheet with built-in search and clean <kbd>Esc</kbd> dismissal.
- **Import & Export Ecosystem**:
  - **Remmina Profile Importer**: Native INI parser with auto-discovery for `~/.local/share/remmina/*.remmina` profiles.
  - **OpenSSH Config Importer**: Auto-detects and extracts host aliases, ports, users, and expanded identity files from `~/.ssh/config`.
  - **Microsoft `.rdp` Support**: Import and export standard `.rdp` configuration files.
  - **JSON Backup / Restore**: Export and import full profile libraries with timestamp and version metadata.
  - **Conflict Resolution Engine**: Three strategies when importing matching profiles: *Skip Duplicates*, *Overwrite Existing*, or *Keep Both (Rename with Suffix)*.
  - **Interactive Import Dialog (<kbd>Ctrl+I</kbd>)**: Preview list with multi-selection checkboxes, auto-scan buttons, and Select/Deselect All controls.
  - **Interactive Export Dialog (<kbd>Ctrl+E</kbd>)**: Selective multi-connection checklist with live item counter, Select/Deselect All, format toggle, and smart focus pre-selection.
- **Live Host Reachability Prober & Integrated Wake-on-LAN**:
  - **Asynchronous TCP Prober**: Runtime-agnostic TCP reachability prober with roundtrip latency tracking and worker pool batching.
  - **Sidebar Status Indicators**: Real-time status dots next to connections in the sidebar (🟢 **Online**, 🔴 **Offline**, 🟡 **Probing**, ⚪ **Unknown**).
  - **Context-Aware Wake-on-LAN Workflow**: Sends magic packet and begins an automated 30-second polling loop, updating the status dot to 🟢 Online and displaying a desktop toast alert as soon as the target host responds.
- **SSH Private Key Identity Support**: Added `ssh_identity_file` to `AdvancedSettings` with an "Advanced SSH Settings" entry in the Connection Editor, enabling custom SSH private key paths (`-i <key>`).

### Security
- **RDP Stdin Credential Hardening**: Hardened `xfreerdp3` launching to pass passwords over standard input via `/from-stdin:force`, preventing cleartext credential exposure in `/proc/<pid>/cmdline` and process inspection tools (`ps`, `top`).
- **Configuration Directory Permissions**: Enforced strict Unix permissions (`0700`) on `~/.config/ver` parent directories to protect connection metadata and server lists.

### Changed
- **Process Group Termination**: Updated session disconnection and termination handlers to signal the entire process group (`-(pid as i32)`) with `SIGTERM` and fallback `SIGKILL`, ensuring terminal emulator wrappers and child SSH processes are terminated cleanly without orphaning.
- **Runtime-Agnostic Background Worker Pool**: Decoupled prober and keyring tasks from ambient Tokio runtime requirements to ensure full stability and crash prevention within the GLib/GTK event loop.
- **Modernized Discovery Channel**: Replaced deprecated `glib::MainContext::channel` with `async_channel` dispatched directly onto the GLib main context.
- **Collision-Resistant Corrupt File Backups**: Upgraded corrupt storage backups to millisecond timestamp precision (`.corrupt.<timestamp_millis>`) to prevent file collisions during rapid recovery.

---

## [1.1.0]

### Added
- **Active Session Tracking**: Live session management tracking active connection states with real-time "Active" sidebar badges and interactive session log streaming.
- **RDP Security Protocol Negotiation**: Added support for choosing RDP security negotiation protocols (Negotiate / Auto, NLA, TLS, RDP, and Extended NLA) with automatic disabling of unconfigured Kerberos fallback.
- **RDP Certificate Validation Policies**: Dedicated RDP Security & Certificates settings section supporting Ignore, Trust on First Use (TOFU), Strict Deny, and Prompt/Ask verification policies.
- **Multi-Format Packaging & CI Automation**: Added native package building scripts for Debian (`.deb`), RedHat (`.rpm`), Arch Linux (`.pkg.tar.zst` via pacman), and AppImage (`.AppImage`), with tag-triggered GitHub Actions release automation.

### Fixed
- Fixed packaging scripts to resolve dynamic versions directly from `Cargo.toml` and compile release binaries prior to packaging.
- Resolved all compiler and Clippy linter warnings across library, binary, and test targets.

---

## [1.0.0]

### Added
- **Native Rust GTK4/Libadwaita Architecture**: Full native reimplementation with modern GNOME Human Interface Guidelines (HIG) compliance, dark/light adaptive theming, and responsive layouts.
- **Multi-Protocol Support**: First-class support for RDP/XRDP (`xfreerdp3`), VNC (`vncviewer`), SPICE (`remote-viewer`), and SSH across popular Linux terminal emulators.
- **Secret Service Keyring Storage**: Passwords stored securely in the native system keyring via Freedesktop Secret Service API (`oo7`) with legacy credential migration support.
- **Wake-on-LAN (WoL)**: Magic packet generator and UDP broadcast dispatcher supporting colon, hyphen, Cisco dot, byte dot, and unseparated MAC address formats.
- **Network Service Discovery**: Multi-threaded scanner probing local interfaces and subnet targets for open RDP, VNC, and SSH ports with one-click connection import.
- **Atomic Persistence**: Indented JSON configuration storage with atomic file replacement (`NamedTempFile`) and automatic self-healing for corrupt files.
- **System Tray Integration**: Background StatusNotifierItem system tray support with quick show/hide and graceful shutdown actions.
