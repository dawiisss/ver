# VER - Very Easy Remote Manager

[![Rust](https://img.shields.io/badge/Rust-1.85+-orange.svg?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Iced](https://img.shields.io/badge/Iced-0.14-blue.svg?style=flat-square)](https://iced.rs)
[![Platforms](https://img.shields.io/badge/Platforms-Linux%20%7C%20Windows-purple.svg?style=flat-square)](https://github.com/dawiisss/ver/releases/latest)
[![Release](https://img.shields.io/github/v/release/dawiisss/ver?style=flat-square&color=success)](https://github.com/dawiisss/ver/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg?style=flat-square)](https://opensource.org/licenses/MIT)

**VER (Very Easy Remote Manager)** is a modern, lightweight, cross-platform (**Linux & Windows**) Remote Connection Manager built from the ground up in pure **Rust** and **Iced**. Engineered for efficiency with a minimal memory footprint, single-binary distribution, and near-instant startup, it provides a fast, secure, and intuitive interface for organizing, discovering, and connecting to remote infrastructure via **RDP**, **XRDP**, **VNC**, **SSH**, and **SPICE**.

---

## Quick Install

Install the latest release of VER on any Linux distribution with a single command (no root required):

```bash
# Using curl
curl -fsSL https://raw.githubusercontent.com/dawiisss/ver/main/install.sh | bash

# Or using wget
wget -qO- https://raw.githubusercontent.com/dawiisss/ver/main/install.sh | bash
```

> **Note:** Installs the standalone binary to `~/.local/bin/ver` and registers desktop menu launchers and icons.  
> Please check the [Runtime Dependencies](#runtime-dependencies) section to ensure you have the required protocol backends installed (e.g. `xfreerdp3`, `vncviewer`, `remote-viewer`).  
> For system-wide installation, distro packages, or building from source, see [Installation & Packaging](#installation--packaging).

---

## Table of Contents

- [Quick Install](#quick-install)
- [Key Features](#key-features)
  - [Quick Connect (<kbd>Ctrl+K</kbd>)](#quick-connect-ctrlk)
  - [Pinned & Recent Connections](#pinned--recent-connections)
  - [Host Reachability Prober & Smart Wake-on-LAN](#host-reachability-prober--smart-wake-on-lan)
  - [Import & Export Ecosystem (<kbd>Ctrl+I</kbd> / <kbd>Ctrl+E</kbd>)](#import--export-ecosystem-ctrli--ctrle)
  - [Local Network & Service Discovery (<kbd>Ctrl+D</kbd>)](#local-network--service-discovery-ctrld)
  - [Multi-Protocol Support](#multi-protocol-support)
  - [SSH Jump Hosts, Port Forwards & Tunnels](#ssh-jump-hosts-port-forwards--tunnels)
  - [Enterprise-Grade Security](#enterprise-grade-security)
  - [Active Session Tracking & System Tray](#active-session-tracking--system-tray)
  - [Blazing Fast & Memory Efficient](#blazing-fast--memory-efficient)
- [Global Keyboard Shortcuts](#global-keyboard-shortcuts)
- [Installation & Packaging](#installation--packaging)
  - [Updating VER](#updating-ver)
  - [Automated Installation](#automated-installation)
  - [Install Options & Version Pinning](#install-options--version-pinning)
  - [Uninstallation](#uninstallation)
  - [Runtime Dependencies](#runtime-dependencies)
  - [Pre-Built Distribution Packages](#pre-built-distribution-packages)
  - [Build from Source](#build-from-source)
- [Running Tests](#running-tests)
- [Acknowledgments](#acknowledgments)
- [License & Changelog](#license--changelog)

---

## Key Features

Choose **New** to start a draft. **Save** adds it to the sidebar. **Connect** uses the current details without saving them. If you switch profiles or quit with unsaved edits, VER asks whether to keep editing or discard them.

### Quick Connect (<kbd>Ctrl+K</kbd>)
* **Universal URI & Shorthand Parsing**: Connect instantly using URIs (`ssh://user@host:port`, `rdp://admin@server`, `vnc://10.0.0.5:5901`, `spice://hypervisor:5900`) or intuitive shorthands (`user@host:2222`, `host:3389`, IPv6 `[fe80::1]:22`).
* **Live Autocomplete**: Dynamic, real-time extraction and field population for protocols, hosts, ports, and usernames as you type.
* **Dual Execution Modes**: Launch immediately for one-off ad-hoc sessions ("Connect") or persist directly to your connection library ("Save & Connect").

### Pinned & Recent Connections
* **Pin to Top (<kbd>Ctrl+P</kbd>)**: Turn on **Pin to sidebar and tray** and save the profile, or use the shortcut to pin a saved profile immediately.
* **Recent Connections**: Open **Quick Connect** to choose from your five most recent saved connections.
* **Launch from the Tray**: The system tray menu launches pinned connections directly and recent ones from its "Recent" submenu, without opening the main window first.

### Host Reachability Prober & Smart Wake-on-LAN
* **Non-Blocking Reachability Status**: Asynchronous background TCP probing displays real-time connection status in the sidebar:
  * 🟢 **Online**: Live host reachable with latency tooltip (e.g. `Online (12 ms)`).
  * 🔴 **Offline**: Host unreachable with specific failure reason (e.g. `Connection refused`, `Connection timed out`).
  * 🟡 **Probing**: Live verification in progress.
  * ⚪ **Unknown**: Pending initial probe.
* **Integrated Wake-on-LAN (WoL)**: Send magic packets directly from the Connection Editor with support for standard, hyphenated, Cisco dot, and raw MAC formats.
* **Automated Post-WoL Polling**: Initiates a 30-second background polling cycle, automatically transitioning the status dot to 🟢 Online and triggering a desktop toast notification as soon as the target machine responds.

### Import & Export Ecosystem (<kbd>Ctrl+I</kbd> / <kbd>Ctrl+E</kbd>)
* **Remmina Migration**: Auto-scan `~/.local/share/remmina/*.remmina` profiles or import individual files with automatic extraction of display depths, audio redirection, multimon, and SSH keys.
* **OpenSSH `~/.ssh/config`**: Auto-detects and imports host blocks, hostnames, usernames, custom ports, and expanded identity files (`~/.ssh/id_*`).
* **Microsoft `.rdp` Support**: Seamless import and export of standard Windows Remote Desktop `.rdp` configuration files.
* **JSON Backups**: Connection settings with an explicit schema version and timestamp. Passwords stay in the system keyring and are excluded from backups.
* **Selective Export (<kbd>Ctrl+E</kbd>)**: Granular multi-selection checklist with "Select All" / "Deselect All", dynamic counter, and smart focus pre-selection.
* **Conflict Resolution**: Choose between *Skip Duplicates*, *Overwrite Existing*, or *Keep Both (Rename with Suffix)* when importing.

### Local Network & Service Discovery (<kbd>Ctrl+D</kbd>)
* **Subnet Scanning**: Choose an active IPv4 interface using its actual subnet mask, or enter a CIDR range, to discover RDP (3389), VNC (5900), and SSH (22) services. Scans show progress, can be cancelled, and support up to 4096 hosts per range; larger networks require a smaller CIDR selection.
* **Smart Deduplication**: Automatically detects and hides machines already added to your connections list (matching host, port, protocol, and localhost equivalents) so only new, unconfigured services appear.
* **One-Click Import**: Quickly add discovered network machines directly into your connection inventory, immediately removing them from the discovered section.

### Multi-Protocol Support
* **RDP & XRDP**: Powered by `xfreerdp3` on Linux (with in-app changed-certificate verification, interactive credential prompt, dynamic resolution, multimon, audio redirection, clipboard sharing, gateway servers, shared folders, security protocol negotiation, and certificate policies) and native `mstsc.exe` (or `wfreerdp` when installed) on Windows.
* **VNC**: Seamless integration with TigerVNC (`vncviewer` / `vncviewer.exe`) with automated credential passing and color level selection.
* **SPICE**: Hypervisor and VM streaming via `remote-viewer`, with saved credentials passed through its [stdin connection settings interface](https://gitlab.com/virt-viewer/virt-viewer/-/raw/master/man/remote-viewer.pod). Passwords are excluded from command arguments and the child environment.
* **SSH**: Direct launch into your favorite terminal emulator (`ptyxis`, `kgx`, `gnome-terminal`, `konsole`, `alacritty`, `foot`, `wezterm`, `xterm` on Linux; Windows Terminal `wt.exe`, Alacritty, WezTerm, PowerShell, or built-in `ssh.exe` on Windows) with custom private key identity paths (`-i`).

### SSH Jump Hosts, Port Forwards & Tunnels
* **Jump Hosts**: Reach SSH hosts through one or more bastions (`user@bastion:22`, comma separated), passed to `ssh -J`. Jump hosts authenticate with your `~/.ssh/config` and ssh-agent.
* **Port Forwards**: Attach local (`L 8080:localhost:80`), remote (`R 9000:localhost:3000`) and SOCKS (`D 1080`) forwards to an SSH connection. They stay open while the session runs.
* **SSH Tunnels for RDP, VNC & SPICE**: Set an SSH server on a graphical connection. VER waits for SSH to open a private forward and closes it when the session ends or VER quits. The SSH server resolves the destination, so internal names work. RDP keeps the original hostname and port for certificate verification. Choose either SSH tunneling or an RD Gateway for an RDP profile. Tunnels authenticate with a key or ssh-agent and use SSH host-key trust on first use.
* **Reachability**: Tunnelled and jump-host connections show the status of their first SSH hop.
* **Imports**: `ProxyJump`, `LocalForward`, `RemoteForward` and `DynamicForward` are read from `~/.ssh/config`, and Remmina SSH tunnel settings are imported.

### Enterprise-Grade Security
* **RDP Stdin Credential Hardening**: Passwords are piped over standard input via `xfreerdp3 /from-stdin:force`, eliminating credential exposure in `/proc/<pid>/cmdline` and process monitoring utilities (`ps`, `top`).
* **Native Credential Storage**: Store connection passwords in your OS keyring — Freedesktop Secret Service (`gnome-keyring`, `kwallet`, `keepassxc` via `oo7`) on Linux, and **Windows Credential Manager** (`keyring`) on Windows. Requests run asynchronously with a 30-second timeout. TigerVNC on Linux receives the obfuscated password through an anonymous `memfd` descriptor.
* **Configuration Hardening**: Strict `0700` Unix directory permissions on all user configuration paths (`~/.config/ver`).
* **Safe Process Group Signaling**: Process group signal termination (`-(pid as i32)`) with PID validity and liveness guards ensures child shells, SSH sessions, and terminal wrappers exit cleanly without orphan processes or accidental self-termination.
* **Corrupt File Auto-Recovery & User Alerting**: Automatic timestamped backup creation for non-UTF8 or malformed configuration files with proactive GUI warning notifications preventing accidental data loss.

### Active Session Tracking & System Tray
* **Live Session Badges**: Real-time "Active" sidebar indicators showing currently connected sessions.
* **Session Logs**: Embedded log view with a bounded event queue, retaining the latest 2000 lines within a 256K-character limit. Undo history is disabled to avoid retaining discarded output.
* **System Tray Indicator**: Background StatusNotifierItem tray icon with embedded in-memory ARGB32 pixmap and theme fallback for quick window toggle and persistent daemon mode.

### Blazing Fast & Memory Efficient
* **Minimal Memory Footprint**: Pure native compiled Rust architecture with **Iced** consumes negligible RAM with zero GTK/Qt/WebView runtime dependencies.
* **Instant Startup & Responsive UI**: Reactive rendering, sub-second launch times, custom frameless header bar, and non-blocking Tokio async handling across background network probes and connection sessions.

---

## Global Keyboard Shortcuts

VER features comprehensive keyboard shortcuts across Linux and Windows:

| Shortcut | Action |
| :--- | :--- |
| <kbd>Ctrl</kbd> + <kbd>K</kbd> | Open **Quick Connect** dialog |
| <kbd>Ctrl</kbd> + <kbd>N</kbd> | Create **New Connection** |
| <kbd>Ctrl</kbd> + <kbd>S</kbd> | Save the current connection |
| <kbd>Ctrl</kbd> + <kbd>F</kbd> | Focus search and select its contents |
| <kbd>Tab</kbd> / <kbd>Shift</kbd> + <kbd>Tab</kbd> | Move between input fields |
| <kbd>Esc</kbd> | Close the dialog or clear the search filter |
| <kbd>Ctrl</kbd> + <kbd>I</kbd> | Open **Import Connections** dialog |
| <kbd>Ctrl</kbd> + <kbd>E</kbd> | Open **Export Connections** dialog |
| <kbd>Ctrl</kbd> + <kbd>D</kbd> | Open **Network Device Discovery** |
| <kbd>Ctrl</kbd> + <kbd>,</kbd> | Open **Preferences** window |
| <kbd>F5</kbd> / <kbd>Ctrl</kbd> + <kbd>R</kbd> | **Refresh Reachability** status for all hosts |
| <kbd>Return</kbd> | Select the first result in search, or launch the selected connection outside text fields |
| <kbd>Delete</kbd> | **Delete** selected connection |
| <kbd>Ctrl</kbd> + <kbd>P</kbd> | **Pin / Unpin** selected connection |
| <kbd>Ctrl</kbd> + <kbd>?</kbd> / <kbd>F1</kbd> | Open **Keyboard Shortcuts** cheat sheet |
| <kbd>Ctrl</kbd> + <kbd>Q</kbd> | **Quit** application |

---

## Installation & Packaging

### Updating VER

Open **Preferences → Software updates** or the **ⓘ** button in the toolbar. Choose **Check for updates** to look for a newer stable [GitHub release](https://github.com/dawiisss/ver/releases). **Check for updates on startup** is off by default. Enabling it checks once per launch and shows **Update** in the toolbar when a newer version is available. Downloads require a separate click.

- **Install update** is available for x86-64 release builds installed as `~/.local/bin/ver`, user-owned `.AppImage` files in your home directory, and writable Windows portable installations named `ver.exe`.
- For system packages, custom prefixes, development builds and other architectures, choose **View release** or update through your package manager.
- Keep VER running until installation finishes. Finish your remote sessions, close the dialog, press **Ctrl+Q** and reopen VER to use the new version. Closing to the tray leaves the old version running.

VER requests release metadata over HTTPS without sending connection profiles or credentials. The updater checks the package size and GitHub-provided SHA-256 digest before staging the executable. It trusts the GitHub release and its publisher. The digest is not an independent publisher signature. Only the executable or AppImage is replaced. Your settings, profiles and keyring remain in place.

### Automated Installation

#### User Installation (No root / sudo required):
```bash
# Using curl
curl -fsSL https://raw.githubusercontent.com/dawiisss/ver/main/install.sh | bash

# Or using wget
wget -qO- https://raw.githubusercontent.com/dawiisss/ver/main/install.sh | bash
```
Installs the binary to `~/.local/bin/ver`. The desktop launcher and icons go under `$XDG_DATA_HOME`, which defaults to `~/.local/share`.

#### System-wide Installation:
```bash
curl -fsSL https://raw.githubusercontent.com/dawiisss/ver/main/install.sh | sudo bash -s -- --system
```
Installs the binary to `/usr/local/bin/ver` and desktop launchers to `/usr/local/share/applications/`.

#### Install Options & Version Pinning:
```bash
# Install a specific release version
curl -fsSL https://raw.githubusercontent.com/dawiisss/ver/main/install.sh | bash -s -- --version v2.0.0

# Install to a custom prefix directory
./install.sh --prefix /opt/ver

# Install from a local build (target/release/ver)
./install.sh --local

# Preview actions without making changes
./install.sh --dry-run
```

---

### Uninstallation

To remove VER and its desktop launchers, run the uninstallation script:

```bash
# Using curl
curl -fsSL https://raw.githubusercontent.com/dawiisss/ver/main/uninstall.sh | bash

# Or from local repository clone
./uninstall.sh

# Remove application and also purge configuration / connection data (~/.config/ver)
./uninstall.sh --purge

# Remove system-wide installation
sudo ./uninstall.sh --system
```

---

### Runtime Dependencies

Ensure the backend tools for your required protocols are installed on your system:

| Protocol | Linux Backend | Windows Backend |
| :--- | :--- | :--- |
| **RDP / XRDP** | `xfreerdp3` (`freerdp3`, `freerdp3-x11`) | Built-in `mstsc.exe` (or optional `wfreerdp.exe` / `wfreerdp3.exe`) |
| **VNC** | `vncviewer`, `vncpasswd` (`tigervnc`) | `vncviewer.exe`, `vncpasswd.exe` (TigerVNC for Windows) |
| **SPICE** | `remote-viewer` (`virt-viewer`) | `remote-viewer.exe` (`virt-viewer` Windows MSI) |
| **SSH** | `ptyxis`, `gnome-terminal`, `konsole`, `alacritty`, `foot`, `wezterm`, `xterm` | Built-in `ssh.exe` + Windows Terminal (`wt.exe`), PowerShell, Alacritty, or WezTerm |

---

### Pre-Built Distribution Packages

You can download pre-built packages for **Linux** (`.deb`, `.rpm`, `.pkg.tar.zst`, `.AppImage`, `.tar.gz`) and **Windows** (`ver-windows-x86_64-*.zip`) from [GitHub Releases](https://github.com/dawiisss/ver/releases/latest) or build Linux packages locally:

```bash
./build_deb.sh        # Generates Debian / Ubuntu .deb package
./build_pacman.sh     # Generates Arch Linux pacman .pkg.tar.zst package
./build_rpm.sh        # Generates RedHat / Fedora .rpm package
./build_appimage.sh   # Generates standalone x86_64 AppImage
```

---

### Build from Source

#### 1. Install Build Dependencies

**Debian / Ubuntu / Pop!_OS:**
```bash
sudo apt update
sudo apt install build-essential rustc cargo pkg-config libfontconfig1-dev libxkbcommon-dev libwayland-dev
```

**Arch Linux / Manjaro / EndeavourOS:**
```bash
sudo pacman -S base-devel rust fontconfig libxkbcommon
```

**Fedora / RHEL:**
```bash
sudo dnf install @development-tools rust cargo fontconfig-devel libxkbcommon-devel wayland-devel
```

**Windows (10/11):**
Install [Rustup](https://rustup.rs/) with the MSVC toolchain (Visual Studio Build Tools). No external C/GTK libraries are required.

#### 2. Compile and Run
```bash
# Run in development mode
cargo run

# Build optimized release binary
cargo build --release
```
The compiled binary will be located at `target/release/ver` (Linux) or `target\release\ver.exe` (Windows). On Linux you can install it locally using `./install.sh --local`.

---

## Running Tests

Run the complete test suite across all unit, boundary, network, prober, and UI targets:
```bash
cargo test --all-targets
```

Tests that need a live, unlocked Secret Service keyring (Linux) are opt-in. They use test-specific IDs; run them separately with:
```bash
cargo test --all-targets keyring -- --ignored
```
The default suite tests unavailable-keyring errors in a separate process with an isolated D-Bus address. Network tests need permission to bind loopback sockets.

Verify linter compliance:
```bash
cargo clippy --all-targets --all-features -- -D warnings
```

---

## Acknowledgments

VER is built on the shoulders of remarkable open-source projects and communities:

* **[Iced](https://iced.rs/) & [iced_aw](https://github.com/iced-rs/iced_aw)**: For a fast, pure-Rust cross-platform GUI toolkit.
* **[FreeRDP](https://www.freerdp.com/)**: For the industry-standard `xfreerdp3` / `wfreerdp` client providing RDP/XRDP protocol support.
* **[TigerVNC](https://tigervnc.org/)**: For high-performance, secure VNC remote desktop client tooling.
* **[SPICE Project](https://www.spice-space.org/)**: For low-latency VM and hypervisor streaming via `remote-viewer`.
* **[OpenSSH](https://www.openssh.com/)**: For the gold standard in secure remote shell connectivity.
* **[oo7](https://github.com/bilelmoussaoui/oo7) & [keyring-rs](https://github.com/open-source-cooperative/keyring-rs)**: For native Linux Secret Service and Windows Credential Manager integration.
* **[ksni](https://github.com/iovxw/ksni) & [tray-icon](https://github.com/tauri-apps/tray-icon)**: For native Linux StatusNotifierItem and Windows system tray integration.
* **[Remmina](https://remmina.org/)**: For inspiring Linux remote management workflows.

---

## License & Changelog

* **License**: Distributed under the [MIT License](LICENSE).
* **Changelog**: See [CHANGELOG.md](CHANGELOG.md) for detailed version history and release notes.

