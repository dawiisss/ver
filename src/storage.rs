use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::ser::PrettyFormatter;
use serde_json::Serializer;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{
    sanitize_connections, sanitize_credential_profiles, AppConfig, Connection, CredentialProfile,
};

/// Returns the configuration directory path (`~/.config/ver` on Linux, `%APPDATA%\ver` on Windows).
pub fn get_config_dir() -> Result<PathBuf> {
    if let Some(config_base) = dirs::config_dir() {
        Ok(config_base.join("ver"))
    } else if let Ok(appdata) = std::env::var("APPDATA") {
        Ok(PathBuf::from(appdata).join("ver"))
    } else if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        Ok(PathBuf::from(home).join(".config").join("ver"))
    } else {
        anyhow::bail!("Could not determine configuration directory (HOME/APPDATA unset)")
    }
}

/// Returns the full path to connections.json (~/.config/ver/connections.json).
pub fn get_connections_file_path() -> Result<PathBuf> {
    Ok(get_config_dir()?.join("connections.json"))
}

/// Returns the full path to config.json (~/.config/ver/config.json).
pub fn get_config_file_path() -> Result<PathBuf> {
    Ok(get_config_dir()?.join("config.json"))
}

/// Returns the full path to credentials.json (~/.config/ver/credentials.json).
pub fn get_credentials_file_path() -> Result<PathBuf> {
    Ok(get_config_dir()?.join("credentials.json"))
}

/// Helper function to format serializable data to JSON string with 4-space indentation.
pub fn to_json_4spaces<T: Serialize + ?Sized>(data: &T) -> Result<String> {
    let mut buf = Vec::new();
    let formatter = PrettyFormatter::with_indent(b"    ");
    let mut serializer = Serializer::with_formatter(&mut buf, formatter);
    data.serialize(&mut serializer)
        .context("Failed to serialize data to JSON with 4-space indent")?;
    buf.push(b'\n');
    let json_str = String::from_utf8(buf).context("Serialized JSON is not valid UTF-8")?;
    Ok(json_str)
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static CORRUPT_BACKUP_CREATED: AtomicBool = AtomicBool::new(false);
/// Files that could not be read, or were corrupt and could not be backed up. Saving over them
/// would destroy the only copy.
static UNBACKED_CORRUPT_FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Returns true if a corrupt configuration file was detected and backed up during this session.
pub fn was_corrupt_backup_created() -> bool {
    CORRUPT_BACKUP_CREATED.load(Ordering::SeqCst)
}

/// Returns true if a configuration file could not be read, or was corrupt and could not be
/// backed up, so saves to it are refused.
pub fn was_corrupt_backup_failed() -> bool {
    !UNBACKED_CORRUPT_FILES.lock().unwrap().is_empty()
}

/// Refuse later saves to a file whose current contents were never loaded.
fn protect_unread_file(path: &Path) {
    let mut protected = UNBACKED_CORRUPT_FILES.lock().unwrap();
    if !protected.iter().any(|p| p == path) {
        protected.push(path.to_path_buf());
    }
}

fn backup_corrupt_file(path: &Path) {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let backup_path = PathBuf::from(format!("{}.corrupt.{}", path.display(), timestamp));
    if let Err(e) = fs::copy(path, &backup_path) {
        eprintln!("Failed to backup corrupt file {:?}: {}", path, e);
        protect_unread_file(path);
    } else {
        eprintln!("Corrupt file backed up to {:?}", backup_path);
        CORRUPT_BACKUP_CREATED.store(true, Ordering::SeqCst);
    }
}

fn load_json_or_default<T: serde::de::DeserializeOwned + Default>(
    path: &Path,
    kind: &str,
) -> Result<T> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                return Ok(T::default());
            }
            protect_unread_file(path);
            return Err(e).with_context(|| format!("Failed to read {kind} file at {:?}", path));
        }
    };
    let content = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Non-UTF8 {kind} file at {:?}: {}", path, e);
            backup_corrupt_file(path);
            return Ok(T::default());
        }
    };
    if content.trim().is_empty() {
        return Ok(T::default());
    }
    match serde_json::from_str::<T>(&content) {
        Ok(data) => Ok(data),
        Err(e) => {
            eprintln!("Corrupt {kind} JSON at {:?}: {}", path, e);
            backup_corrupt_file(path);
            Ok(T::default())
        }
    }
}

/// Loads connections from a specific file path.
/// Returns an empty vector if the file does not exist.
/// Automatically backs up corrupt JSON or non-UTF8 files and returns an empty vector.
/// A file with some unreadable entries is backed up too, and its valid entries are kept.
pub fn load_connections_from_path(path: &Path) -> Result<Vec<Connection>> {
    let entries: Vec<serde_json::Value> = load_json_or_default(path, "connections")?;
    // One entry this version cannot read must not discard the others.
    let total = entries.len();
    let mut connections: Vec<Connection> = Vec::with_capacity(total);
    for (index, entry) in entries.into_iter().enumerate() {
        match serde_json::from_value(entry) {
            Ok(connection) => connections.push(connection),
            Err(e) => eprintln!("Skipping connection {} in {:?}: {}", index + 1, path, e),
        }
    }
    if connections.len() < total {
        // The next save drops the skipped entries, so keep a copy of the original.
        backup_corrupt_file(path);
    }
    sanitize_connections(&mut connections);
    Ok(connections)
}

/// Saves connections to a specific file path atomically using 4-space indentation.
/// Automatically creates parent directories if needed.
pub fn save_connections_to_path(path: &Path, connections: &[Connection]) -> Result<()> {
    let mut ids = std::collections::HashSet::new();
    anyhow::ensure!(
        connections.iter().all(|c| ids.insert(&c.id)),
        "Connection IDs must be unique"
    );
    write_json_atomically(path, connections)
}

fn write_json_atomically<T: Serialize + ?Sized>(path: &Path, data: &T) -> Result<()> {
    anyhow::ensure!(
        !UNBACKED_CORRUPT_FILES
            .lock()
            .unwrap()
            .iter()
            .any(|p| p == path),
        "{:?} is unreadable, or is corrupt and could not be backed up, so it will not be overwritten. Move it aside and restart VER.",
        path
    );
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory structure for {:?}", parent))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .context("Failed to secure configuration directory")?;
    }
    let json_str = to_json_4spaces(data)?;
    let mut temp_file = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("Failed to create temp file in {:?}", parent))?;
    temp_file
        .write_all(json_str.as_bytes())
        .with_context(|| format!("Failed to write to temp file for {:?}", path))?;
    temp_file
        .as_file()
        .sync_all()
        .context("Failed to sync configuration contents")?;
    temp_file
        .persist(path)
        .map_err(|e| e.error)
        .with_context(|| format!("Failed to persist temp file to {:?}", path))?;
    Ok(())
}

/// Loads connections from standard location (~/.config/ver/connections.json).
pub fn load_connections() -> Result<Vec<Connection>> {
    let path = get_connections_file_path()?;
    load_connections_from_path(&path)
}

/// Saves connections to standard location (~/.config/ver/connections.json).
pub fn save_connections(connections: &[Connection]) -> Result<()> {
    let path = get_connections_file_path()?;
    save_connections_to_path(&path, connections)
}

/// Commit a proposed change only after its complete snapshot has been persisted.
pub fn update_connections_at_path<T>(
    path: &Path,
    connections: &mut Vec<Connection>,
    update: impl FnOnce(&mut Vec<Connection>) -> T,
) -> Result<T> {
    let mut proposed = connections.clone();
    let result = update(&mut proposed);
    save_connections_to_path(path, &proposed)?;
    *connections = proposed;
    Ok(result)
}

pub fn update_connections<T>(
    connections: &mut Vec<Connection>,
    update: impl FnOnce(&mut Vec<Connection>) -> T,
) -> Result<T> {
    update_connections_at_path(&get_connections_file_path()?, connections, update)
}

/// Loads app configuration from a specific file path.
/// Returns default AppConfig if the file does not exist.
/// Automatically backs up corrupt JSON or non-UTF8 files and returns default AppConfig.
pub fn load_config_from_path(path: &Path) -> Result<AppConfig> {
    load_json_or_default(path, "config")
}

/// Saves app configuration to a specific file path atomically using 4-space indentation.
/// Automatically creates parent directories if needed.
pub fn save_config_to_path(path: &Path, config: &AppConfig) -> Result<()> {
    write_json_atomically(path, config)
}

/// Loads app configuration from standard location (~/.config/ver/config.json).
pub fn load_config() -> Result<AppConfig> {
    let path = get_config_file_path()?;
    load_config_from_path(&path)
}

/// Saves app configuration to standard location (~/.config/ver/config.json).
pub fn save_config(config: &AppConfig) -> Result<()> {
    let path = get_config_file_path()?;
    save_config_to_path(&path, config)
}

pub fn update_config(config: &mut AppConfig, update: impl FnOnce(&mut AppConfig)) -> Result<()> {
    let mut proposed = config.clone();
    update(&mut proposed);
    save_config(&proposed)?;
    *config = proposed;
    Ok(())
}

/// Loads shared credential profiles from a specific path, skipping unreadable entries with backup.
pub fn load_credentials_from_path(path: &Path) -> Result<Vec<CredentialProfile>> {
    let entries: Vec<serde_json::Value> = load_json_or_default(path, "credentials")?;
    let total = entries.len();
    let mut profiles: Vec<CredentialProfile> = Vec::with_capacity(total);
    for (index, entry) in entries.into_iter().enumerate() {
        match serde_json::from_value(entry) {
            Ok(profile) => profiles.push(profile),
            Err(e) => eprintln!(
                "Skipping credential profile {} in {:?}: {}",
                index + 1,
                path,
                e
            ),
        }
    }
    if profiles.len() < total {
        backup_corrupt_file(path);
    }
    sanitize_credential_profiles(&mut profiles);
    Ok(profiles)
}

/// Saves shared credential profiles atomically using 4-space indentation.
pub fn save_credentials_to_path(path: &Path, profiles: &[CredentialProfile]) -> Result<()> {
    let mut ids = std::collections::HashSet::new();
    anyhow::ensure!(
        profiles.iter().all(|p| ids.insert(&p.id)),
        "Credential profile IDs must be unique"
    );
    write_json_atomically(path, profiles)
}

/// Loads shared credential profiles from standard location (~/.config/ver/credentials.json).
pub fn load_credentials() -> Result<Vec<CredentialProfile>> {
    let path = get_credentials_file_path()?;
    load_credentials_from_path(&path)
}

/// Saves shared credential profiles to standard location (~/.config/ver/credentials.json).
pub fn save_credentials(profiles: &[CredentialProfile]) -> Result<()> {
    let path = get_credentials_file_path()?;
    save_credentials_to_path(&path, profiles)
}

/// Commit a proposed credential profile change only after it has been persisted.
pub fn update_credentials_at_path<T>(
    path: &Path,
    profiles: &mut Vec<CredentialProfile>,
    update: impl FnOnce(&mut Vec<CredentialProfile>) -> T,
) -> Result<T> {
    let mut proposed = profiles.clone();
    let result = update(&mut proposed);
    save_credentials_to_path(path, &proposed)?;
    *profiles = proposed;
    Ok(result)
}

pub fn update_credentials<T>(
    profiles: &mut Vec<CredentialProfile>,
    update: impl FnOnce(&mut Vec<CredentialProfile>) -> T,
) -> Result<T> {
    update_credentials_at_path(&get_credentials_file_path()?, profiles, update)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Connection, Protocol};
    use tempfile::tempdir;

    #[test]
    fn test_python_4space_indent_formatting() {
        let conn = Connection {
            id: "11111111-2222-3333-4444-555555555555".to_string(),
            name: "Test Server".to_string(),
            protocol: Protocol::Vnc,
            host: "192.168.1.100".to_string(),
            port: 5900,
            username: "admin".to_string(),
            group: "Servers".to_string(),
            ..Default::default()
        };

        let connections = vec![conn];
        let json_str = to_json_4spaces(&connections).expect("JSON serialization failed");

        let lines: Vec<&str> = json_str.lines().collect();
        assert!(lines.len() > 5);
        assert!(
            lines[1].starts_with("    {"),
            "Line 1 must start with 4 spaces: '{}'",
            lines[1]
        );
        assert!(
            lines[2].starts_with("        \"id\":"),
            "Line 2 must start with 8 spaces: '{}'",
            lines[2]
        );
    }

    #[test]
    fn test_roundtrip_storage_save_load() {
        let dir = tempdir().expect("Failed to create temp dir");
        let file_path = dir.path().join("connections.json");

        let conn1 = Connection {
            id: "11111111-1111-1111-1111-111111111111".to_string(),
            name: "Server 1".to_string(),
            protocol: Protocol::Rdp,
            ..Default::default()
        };

        let conn2 = Connection {
            id: "22222222-2222-2222-2222-222222222222".to_string(),
            name: "Server 2".to_string(),
            protocol: Protocol::Vnc,
            advanced_settings: crate::models::AdvancedSettings {
                vnc_shared: true,
                ..Default::default()
            },
            ..Default::default()
        };

        let original = vec![conn1, conn2];

        save_connections_to_path(&file_path, &original).expect("Save must succeed");
        assert!(file_path.exists());

        let loaded = load_connections_from_path(&file_path).expect("Load must succeed");
        assert_eq!(
            original, loaded,
            "Loaded connections must match original exactly"
        );
    }

    #[test]
    fn test_load_nonexistent_file_returns_empty_vec() {
        let dir = tempdir().expect("Failed to create temp dir");
        let non_existent_path = dir.path().join("does_not_exist.json");

        let loaded = load_connections_from_path(&non_existent_path)
            .expect("Loading non-existent file should succeed with empty vec");
        assert!(loaded.is_empty());
    }

    #[test]
    fn test_load_corrupted_json_backs_up_and_returns_empty() {
        let dir = tempdir().expect("Failed to create temp dir");
        let corrupted_path = dir.path().join("corrupted.json");

        fs::write(&corrupted_path, "{ invalid json content ...").unwrap();

        let loaded =
            load_connections_from_path(&corrupted_path).expect("Should recover gracefully");
        assert!(loaded.is_empty());

        let entries = fs::read_dir(dir.path()).unwrap();
        let backup_exists = entries.filter_map(|e| e.ok()).any(|e| {
            e.file_name()
                .to_string_lossy()
                .contains("corrupted.json.corrupt.")
        });
        assert!(
            backup_exists,
            "Corrupt backup file should have been created"
        );
    }

    #[test]
    fn test_load_save_config_roundtrip() {
        let dir = tempdir().expect("Failed to create temp dir");
        let config_path = dir.path().join("config.json");

        let config = AppConfig {
            theme: "dark".to_string(),
            ..Default::default()
        };

        save_config_to_path(&config_path, &config).expect("Save config must succeed");
        let loaded = load_config_from_path(&config_path).expect("Load config must succeed");
        assert_eq!(config, loaded);
    }

    #[test]
    fn test_dir_autocreate_on_save() {
        let dir = tempdir().expect("Failed to create temp dir");
        let nested_path = dir
            .path()
            .join("sub")
            .join("folder")
            .join("connections.json");

        let conn = Connection::default();
        save_connections_to_path(&nested_path, &[conn]).expect("Save to nested path must succeed");
        assert!(nested_path.exists());
    }

    #[test]
    fn test_load_non_utf8_binary_backs_up_and_returns_empty() {
        let dir = tempdir().expect("Failed to create temp dir");
        let bin_path = dir.path().join("binary.json");

        fs::write(&bin_path, [0xFF, 0xFE, 0xFD, 0xFC, 0x00, 0x01]).unwrap();

        let loaded = load_connections_from_path(&bin_path)
            .expect("Should recover gracefully from non-UTF8 binary");
        assert!(loaded.is_empty());

        let entries = fs::read_dir(dir.path()).unwrap();
        let backup_exists = entries.filter_map(|e| e.ok()).any(|e| {
            e.file_name()
                .to_string_lossy()
                .contains("binary.json.corrupt.")
        });
        assert!(
            backup_exists,
            "Corrupt backup file should have been created for non-UTF8 binary"
        );
    }

    #[test]
    fn unreadable_entries_are_skipped_and_the_original_is_backed_up() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("connections.json");
        let original = r#"[
            {"id": "a", "name": "Kept", "protocol": "ssh", "host": "one"},
            {"id": "b", "name": "From a newer version", "protocol": "telnet"},
            42,
            {"id": "c", "name": "Also kept", "protocol": "vnc", "host": "two"}
        ]"#;
        fs::write(&path, original).unwrap();

        let loaded = load_connections_from_path(&path).unwrap();
        let names: Vec<&str> = loaded.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Kept", "Also kept"]);

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .find(|e| e.file_name().to_string_lossy().contains(".corrupt."))
            .expect("the original file should be backed up");
        assert_eq!(fs::read_to_string(backup.path()).unwrap(), original);
    }

    #[test]
    fn file_that_could_not_be_read_is_never_overwritten() {
        let dir = tempdir().unwrap();
        // Reading a directory fails with an error other than NotFound, even as root.
        let path = dir.path().join("connections.json");
        fs::create_dir(&path).unwrap();
        assert!(load_connections_from_path(&path).is_err());
        assert!(was_corrupt_backup_failed());

        let err = save_connections_to_path(&path, &[Connection::default()]).unwrap_err();
        assert!(err.to_string().contains("unreadable"), "{:#}", err);
        assert!(path.is_dir());

        let config_path = dir.path().join("config.json");
        fs::create_dir(&config_path).unwrap();
        assert!(load_config_from_path(&config_path).is_err());
        assert!(save_config_to_path(&config_path, &AppConfig::default()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn failed_directory_lookup_protects_both_files_on_a_later_save() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let connections = dir.path().join("connections.json");
        let config = dir.path().join("config.json");
        fs::write(&connections, br#"[{"name":"existing"}]"#).unwrap();
        fs::write(&config, br#"{"theme":"dark"}"#).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o600)).unwrap();
        // A privileged test process can traverse even a non-searchable directory.
        if fs::metadata(&config).is_ok() {
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
            return;
        }
        let read_connections = load_connections_from_path(&connections);
        let read_config = load_config_from_path(&config);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(read_connections.is_err());
        assert!(read_config.is_err());
        assert!(save_connections_to_path(&connections, &[]).is_err());
        assert!(save_config_to_path(&config, &AppConfig::default()).is_err());
        assert_eq!(fs::read(&connections).unwrap(), br#"[{"name":"existing"}]"#);
        assert_eq!(fs::read(&config).unwrap(), br#"{"theme":"dark"}"#);
    }

    #[cfg(unix)]
    #[test]
    fn corrupt_file_that_cannot_be_backed_up_is_never_overwritten() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let path = dir.path().join("connections.json");
        fs::write(&path, b"{ not json").unwrap();

        // A read-only directory makes the backup copy fail.
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let loaded = load_connections_from_path(&path).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(loaded.is_empty());
        assert!(was_corrupt_backup_failed());

        let err = save_connections_to_path(&path, &[Connection::default()]).unwrap_err();
        assert!(
            err.to_string().contains("could not be backed up"),
            "{:#}",
            err
        );
        assert_eq!(fs::read(&path).unwrap(), b"{ not json");

        // Other files can still be saved.
        let other = dir.path().join("other.json");
        save_connections_to_path(&other, &[Connection::default()]).unwrap();
    }

    #[test]
    fn test_credentials_roundtrip_and_corrupt_entry_recovery() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("credentials.json");

        let profiles = vec![CredentialProfile {
            id: "11111111-1111-1111-1111-111111111111".into(),
            name: "Corp AD".into(),
            username: "admin".into(),
            rdp_domain: "CORP".into(),
            ssh_identity_file: "~/.ssh/id_ed25519".into(),
        }];

        save_credentials_to_path(&path, &profiles).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("password"));
        let loaded = load_credentials_from_path(&path).unwrap();
        assert_eq!(loaded, profiles);

        let partial_path = dir.path().join("partial_credentials.json");
        fs::write(
            &partial_path,
            r#"[{"id":"a","name":"Good","username":"alice"}, 123, {"id":"b","name":"Also Good"}]"#,
        )
        .unwrap();
        let recovered = load_credentials_from_path(&partial_path).unwrap();
        let names: Vec<&str> = recovered.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Good", "Also Good"]);
    }
}
