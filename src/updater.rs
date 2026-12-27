//! Stable releases from VER's public GitHub repository. No profile data or credentials are sent.
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use reqwest::{blocking::Client, redirect, StatusCode};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

pub const RELEASES: &str = "https://github.com/dawiisss/ver/releases";
const LATEST: &str = "https://api.github.com/repos/dawiisss/ver/releases/latest";
const MAX_METADATA: u64 = 2 * 1024 * 1024;
const MAX_ASSET: u64 = 128 * 1024 * 1024;
const MAX_BINARY: u64 = 256 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    #[cfg(unix)]
    Linux,
    #[cfg(unix)]
    AppImage,
    #[cfg(any(windows, test))]
    Windows,
}

impl Format {
    fn filename(self, tag: &str) -> String {
        match self {
            #[cfg(unix)]
            Self::Linux => format!("ver-linux-x86_64-{tag}.tar.gz"),
            #[cfg(unix)]
            Self::AppImage => format!("ver-{}-x86_64.AppImage", tag.trim_start_matches('v')),
            #[cfg(any(windows, test))]
            Self::Windows => format!("ver-windows-x86_64-{tag}.zip"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    path: PathBuf,
    format: Format,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    inode: u64,
}

impl Target {
    fn detect() -> Option<Self> {
        if !cfg!(target_arch = "x86_64") || cfg!(debug_assertions) {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        #[cfg(unix)]
        let (path, format) = {
            use std::os::unix::fs::MetadataExt;
            if !cfg!(target_os = "linux") {
                return None;
            }
            let home = dirs::home_dir()?.canonicalize().ok()?;
            let (path, format) = if let Some(image) = std::env::var_os("APPIMAGE") {
                // APPIMAGE can be inherited by unrelated processes.
                let appdir = PathBuf::from(std::env::var_os("APPDIR")?);
                let image = PathBuf::from(image);
                if appdir.join("usr/bin/ver").canonicalize().ok()? != exe
                    || image.extension()? != "AppImage"
                    || !image.is_absolute()
                {
                    return None;
                }
                (image, Format::AppImage)
            } else {
                if exe != home.join(".local/bin/ver") {
                    return None;
                }
                (exe, Format::Linux)
            };
            let meta = path.symlink_metadata().ok()?;
            if meta.uid() == 0
                || meta.uid() != home.metadata().ok()?.uid()
                || meta.nlink() != 1
                || !path.canonicalize().ok()?.starts_with(&home)
            {
                return None;
            }
            (path, format)
        };
        #[cfg(windows)]
        let (path, format) = {
            if !exe.file_name()?.to_str()?.eq_ignore_ascii_case("ver.exe")
                || ["ProgramFiles", "ProgramFiles(x86)", "SystemRoot"]
                    .iter()
                    .filter_map(std::env::var_os)
                    .filter_map(|dir| fs::canonicalize(dir).ok())
                    .any(|dir| exe.starts_with(dir))
            {
                return None;
            }
            (exe, Format::Windows)
        };
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.permissions().readonly() {
            return None;
        }
        Some(Self {
            path,
            format,
            modified: meta.modified().ok()?,
            #[cfg(unix)]
            inode: std::os::unix::fs::MetadataExt::ino(&meta),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Package {
    target: Target,
    url: String,
    digest: String,
    size: u64,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub package: Result<Package, &'static str>,
}

impl Package {
    pub fn path(&self) -> &Path {
        &self.target.path
    }
    pub fn size_mb(&self) -> f64 {
        self.size as f64 / 1_000_000.0
    }

    fn select(meta: &Metadata, target: Option<Target>) -> Result<Self, &'static str> {
        let target = target.ok_or(
            "Use your package manager or download the matching release for this installation.",
        )?;
        let name = target.format.filename(&meta.tag_name);
        let asset = meta.assets.iter().find(|a| a.name == name).ok_or(
            "The matching package is not available yet. Check again later or view the release.",
        )?;
        let digest = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(
                "GitHub has no valid checksum for this package. In-app installation is disabled.",
            )?;
        if !(1..=MAX_ASSET).contains(&asset.size) {
            return Err("The package size is outside the allowed range.");
        }
        // Never follow a URL supplied by a release description or asset.
        Ok(Self {
            target,
            url: format!("{RELEASES}/download/{}/{name}", meta.tag_name),
            digest: digest.to_ascii_lowercase(),
            size: asset.size,
        })
    }

    fn verify(&self, mut input: impl Read) -> Result<File> {
        let mut archive = tempfile::tempfile()?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0;
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            ensure!(
                total <= self.size,
                "The download exceeded its expected size."
            );
            hash.update(&buffer[..n]);
            archive.write_all(&buffer[..n])?;
        }
        ensure!(
            total == self.size,
            "The download was incomplete. Please try again."
        );
        ensure!(
            format!("{:x}", hash.finalize()) == self.digest,
            "SHA-256 verification failed. The download was discarded."
        );
        archive.rewind()?;
        Ok(archive)
    }

    fn stage(&self, archive: File) -> Result<NamedTempFile> {
        let parent = self
            .path()
            .parent()
            .context("Invalid installation directory")?;
        let mut staged =
            NamedTempFile::new_in(parent).context("Cannot write to the installation directory")?;
        match self.target.format {
            #[cfg(unix)]
            Format::Linux => {
                let decoded = flate2::read::GzDecoder::new(archive).take(MAX_BINARY + 1024 * 1024);
                let mut tar = tar::Archive::new(decoded);
                let mut found = false;
                for entry in tar.entries()? {
                    let entry = entry?;
                    if matches!(entry.path_bytes().as_ref(), b"ver" | b"./ver") {
                        ensure!(
                            !found && entry.header().entry_type().is_file(),
                            "Invalid VER archive entry"
                        );
                        copy_binary(entry, &mut staged, Format::Linux)?;
                        found = true;
                    }
                }
                ensure!(found, "The download does not contain the VER executable.");
            }
            #[cfg(unix)]
            Format::AppImage => copy_binary(archive, &mut staged, Format::AppImage)?,
            #[cfg(any(windows, test))]
            Format::Windows => {
                let mut zip = zip::ZipArchive::new(archive)?;
                let entry = zip.by_name("ver.exe")?;
                ensure!(entry.is_file(), "Invalid VER archive entry");
                copy_binary(entry, &mut staged, Format::Windows)?;
            }
        }
        staged.as_file().sync_all()?;
        Ok(staged)
    }

    fn download(&self) -> Result<NamedTempFile> {
        let response = client(180)?.get(&self.url).send()?.error_for_status()?;
        self.stage(self.verify(response)?)
    }

    pub fn install(&self) -> Result<()> {
        let staged = self.download()?;
        ensure!(
            Target::detect().as_ref() == Some(&self.target),
            "VER changed during the update. Restart and check again."
        );
        replace(staged, self.path())
    }
}

// Extract a single bounded stream into a file we created. Never unpack paths from a release.
fn copy_binary(input: impl Read, output: &mut NamedTempFile, format: Format) -> Result<()> {
    let bytes = io::copy(&mut input.take(MAX_BINARY + 1), output)?;
    ensure!(
        bytes <= MAX_BINARY,
        "The executable exceeds the size limit."
    );
    output.rewind()?;
    let mut header = [0; 64];
    output.read_exact(&mut header)?;
    let valid = match format {
        #[cfg(unix)]
        Format::Linux | Format::AppImage => {
            header.starts_with(b"\x7fELF\x02\x01")
                && header[18..20] == [62, 0]
                && (format != Format::AppImage || &header[8..11] == b"AI\x02")
        }
        #[cfg(any(windows, test))]
        Format::Windows => {
            let offset = u32::from_le_bytes(header[60..64].try_into().unwrap());
            output.seek(io::SeekFrom::Start(offset.into()))?;
            let mut pe = [0; 6];
            output.read_exact(&mut pe)?;
            header.starts_with(b"MZ") && &pe == b"PE\0\0\x64\x86"
        }
    };
    ensure!(valid, "The executable does not match this platform.");
    Ok(())
}

#[cfg(unix)]
fn replace(staged: NamedTempFile, path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = path.metadata()?.permissions().mode() & 0o777;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    staged.persist(path).context("Could not replace VER")?;
    Ok(())
}

#[cfg(windows)]
fn replace(staged: NamedTempFile, path: &Path) -> Result<()> {
    // Windows must relocate the running executable before it can install the new file.
    let backup = NamedTempFile::new_in(path.parent().context("Invalid installation directory")?)?;
    fs::copy(path, backup.path())?;
    if let Err(err) = self_replace::self_replace(staged.path()) {
        if !path.try_exists()? {
            if let Err(restore) = backup.persist_noclobber(path) {
                let (_, saved) = restore.file.keep()?;
                bail!("Restore VER manually from {}", saved.display());
            }
        }
        return Err(err.into());
    }
    Ok(())
}

fn client(seconds: u64) -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .user_agent(concat!("VER/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(seconds))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 5
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.error("Unexpected release redirect")
            }
        }))
        .build()?)
}

fn latest() -> Result<Metadata> {
    let response = client(20)?
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()?;
    match response.status() {
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            bail!("GitHub limited this request. Please try again later.")
        }
        StatusCode::NOT_FOUND => bail!("No public release is available yet."),
        _ => {}
    }
    let mut body = Vec::new();
    response
        .error_for_status()?
        .take(MAX_METADATA + 1)
        .read_to_end(&mut body)?;
    ensure!(
        body.len() as u64 <= MAX_METADATA,
        "Release information exceeded the size limit."
    );
    serde_json::from_slice(&body).context("Invalid release information from GitHub")
}

fn available(meta: Metadata, current: &str, target: Option<Target>) -> Result<Option<Release>> {
    ensure!(
        !meta.draft && !meta.prerelease,
        "GitHub did not return a stable release."
    );
    let tag = &meta.tag_name;
    let version =
        Version::parse(tag.strip_prefix('v').unwrap_or(tag)).context("Invalid release version")?;
    ensure!(version.pre.is_empty(), "Expected a stable release.");
    if !version.cmp_precedence(&Version::parse(current)?).is_gt() {
        return Ok(None);
    }
    let package = Package::select(&meta, target);
    Ok(Some(Release {
        tag: meta.tag_name,
        package,
    }))
}

pub fn check() -> Result<Option<Release>> {
    available(latest()?, env!("CARGO_PKG_VERSION"), Target::detect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata(tag: &str) -> Metadata {
        Metadata {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![],
        }
    }

    fn target(dir: &Path, format: Format) -> Target {
        Target {
            format,
            path: dir.join("ver"),
            modified: std::time::SystemTime::now(),
            #[cfg(unix)]
            inode: 0,
        }
    }

    fn package(dir: &Path, format: Format, bytes: &[u8]) -> Package {
        let mut meta = metadata("v2.1.0");
        meta.assets.push(Asset {
            name: format.filename(&meta.tag_name),
            digest: Some(format!("sha256:{:x}", Sha256::digest(bytes))),
            size: bytes.len() as u64,
        });
        Package::select(&meta, Some(target(dir, format))).unwrap()
    }

    #[test]
    fn only_newer_stable_versions_are_offered() {
        let check = |tag| available(metadata(tag), "2.9.1", None);
        for tag in ["v2.8.0", "v2.9.1", "2.9.1+build"] {
            assert!(check(tag).unwrap().is_none());
        }
        let update = check("v2.10.0").unwrap().unwrap();
        assert!(update.package.is_err());
        for tag in ["v3.0.0-beta", "v2.9.2/extra", "../other", "latest"] {
            assert!(check(tag).is_err());
        }
        let mut meta = metadata("v3.0.0");
        meta.prerelease = true;
        assert!(available(meta, "2.0.0", None).is_err());
    }

    #[test]
    fn unknown_packages_and_missing_or_malformed_digests_disable_install() {
        let dir = tempfile::tempdir().unwrap();
        let target = target(dir.path(), Format::Windows);
        let mut meta = metadata("v2.1.0");
        let select = |m: &Metadata| Package::select(m, Some(target.clone()));
        assert!(select(&meta).is_err());
        meta.assets.push(Asset {
            name: "ver-windows-x86_64-v2.1.0.zip".into(),
            size: 2500,
            digest: None,
        });
        assert!(select(&meta).is_err());
        meta.assets[0].digest = Some("sha256:abc".into());
        assert!(select(&meta).is_err());
        meta.assets[0].digest = Some(format!("sha256:{}", "a".repeat(64)));
        assert_eq!(select(&meta).unwrap().url, "https://github.com/dawiisss/ver/releases/download/v2.1.0/ver-windows-x86_64-v2.1.0.zip");
        meta.assets[0].size = MAX_ASSET + 1;
        assert!(select(&meta).is_err());
    }

    #[test]
    fn installation_requires_an_explicit_action_and_cannot_be_started_twice() {
        use crate::ui::updates::{Action, State};
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::Idle;
        let _ = state.update(Action::Check);
        let release = Release {
            tag: "v2.1.0".into(),
            package: Ok(package(dir.path(), Format::Windows, b"sample")),
        };
        let _ = state.update(Action::Checked(Ok(Some(release))));
        assert!(matches!(state, State::Available(_)));
        // Dropping the task avoids network and installation side effects.
        let _ = state.update(Action::Install);
        let _ = state.update(Action::Install);
        let _ = state.update(Action::Check);
        let _ = state.update(Action::Checked(Ok(None)));
        assert!(matches!(state, State::Installing(_)));
        let _ = state.update(Action::Installed(Ok(())));
        let _ = state.update(Action::Check);
        assert!(matches!(state, State::Installed(ref tag) if tag == "v2.1.0"));
    }

    #[test]
    fn corrupt_or_incomplete_download_preserves_existing_install() {
        let dir = tempfile::tempdir().unwrap();
        let p = package(dir.path(), Format::Windows, b"not a zip");
        fs::write(p.path(), "previous").unwrap();
        for bytes in [b"too short".as_slice(), b"not", b"not a zip plus extra"] {
            assert!(p.verify(bytes).is_err());
        }
        assert!(p.stage(p.verify(&b"not a zip"[..]).unwrap()).is_err());
        assert_eq!(fs::read(p.path()).unwrap(), b"previous");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn linux_stages_only_ver_and_preserves_executable_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mut binary = [0u8; 128];
        binary[..6].copy_from_slice(b"\x7fELF\x02\x01");
        binary[18] = 62;
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            Default::default(),
        ));
        for name in ["ignored", "ver"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(binary.len() as u64);
            header.set_cksum();
            tar.append_data(&mut header, name, &binary[..]).unwrap();
        }
        let archive = tar.into_inner().unwrap().finish().unwrap();
        let p = package(dir.path(), Format::Linux, &archive);
        fs::write(p.path(), "previous").unwrap();
        fs::set_permissions(p.path(), fs::Permissions::from_mode(0o750)).unwrap();
        let staged = p.stage(p.verify(archive.as_slice()).unwrap()).unwrap();
        assert_eq!(fs::read(p.path()).unwrap(), b"previous");
        replace(staged, p.path()).unwrap();
        assert_eq!(fs::read(p.path()).unwrap(), binary);
        assert_eq!(
            p.path().metadata().unwrap().permissions().mode() & 0o777,
            0o750
        );
        assert!(!dir.path().join("ignored").exists());
        let image = package(dir.path(), Format::AppImage, &binary);
        assert!(image.stage(image.verify(&binary[..]).unwrap()).is_err());
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "downloads public GitHub assets into a temporary directory without installing or executing them"]
    fn verify_live_release_packages() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let metadata = latest()?;
        for format in [Format::Linux, Format::AppImage, Format::Windows] {
            let p = Package::select(&metadata, Some(target(dir.path(), format)))
                .map_err(anyhow::Error::msg)?;
            let staged = p.download()?;
            println!(
                "Verified and staged {:?} for {} ({} bytes)",
                format,
                metadata.tag_name,
                staged.as_file().metadata()?.len()
            );
            assert!(!p.path().exists());
        }
        Ok(())
    }
}
