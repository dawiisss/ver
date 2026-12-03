use std::collections::HashSet;
use std::fs;
use ver::importers::{
    export_connections_json, import_connections_json, merge_imported_connections,
    ImportConflictStrategy,
};
use ver::models::{Connection, Protocol};
use ver::network::{parse_mac_address, Ipv4Subnet};
use ver::storage::{
    load_connections_from_path, save_connections_to_path, update_connections_at_path,
};

fn endpoint(port: u16) -> Connection {
    Connection {
        name: "Bastion".into(),
        host: "example.test".into(),
        port,
        protocol: Protocol::Ssh,
        ..Default::default()
    }
}

#[test]
fn failed_commits_preserve_memory_and_the_previous_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("connections.json");
    let mut connections = vec![endpoint(22)];
    save_connections_to_path(&path, &connections).unwrap();
    let original = connections.clone();
    let original_file = fs::read(&path).unwrap();
    // A destination directory cannot be replaced by the atomic file rename.
    let blocked = dir.path().join("blocked");
    fs::create_dir(&blocked).unwrap();
    for operation in 0..3 {
        let result =
            update_connections_at_path(&blocked, &mut connections, |candidate| match operation {
                0 => candidate.push(endpoint(2222)),
                1 => candidate[0].name = "Edited".into(),
                _ => candidate.clear(),
            });
        assert!(result.is_err());
        assert_eq!(connections, original);
        assert_eq!(fs::read(&path).unwrap(), original_file);
    }
    update_connections_at_path(&path, &mut connections, |candidate| {
        candidate.push(endpoint(2222))
    })
    .unwrap();
    assert_eq!(load_connections_from_path(&path).unwrap(), connections);
}

#[test]
fn duplicate_ids_are_repaired_without_changing_legacy_keyring_ids() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("connections.json");
    let mut first = endpoint(22);
    first.id = "legacy-connection-id".into();
    let mut duplicate = first.clone();
    duplicate.name = "Second".into();
    duplicate.port = 2222;
    let third = endpoint(2200);
    let original = vec![first.clone(), duplicate, third.clone()];
    fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
    let repaired = load_connections_from_path(&path).unwrap();
    assert_eq!(repaired[0].id, first.id);
    assert_eq!(repaired[2].id, third.id);
    assert_eq!(
        repaired.iter().map(|c| &c.id).collect::<HashSet<_>>().len(),
        3
    );
    assert!(uuid::Uuid::parse_str(&repaired[1].id).is_ok());
    save_connections_to_path(&path, &repaired).unwrap();
    assert_eq!(load_connections_from_path(&path).unwrap(), repaired);
    assert!(save_connections_to_path(&path, &original).is_err());
    assert_eq!(load_connections_from_path(&path).unwrap(), repaired);
}

#[test]
fn imports_preserve_distinct_ports_for_every_conflict_strategy() {
    for strategy in [
        ImportConflictStrategy::SkipDuplicates,
        ImportConflictStrategy::Overwrite,
        ImportConflictStrategy::RenameWithSuffix,
    ] {
        let mut existing = vec![endpoint(22)];
        assert_eq!(
            merge_imported_connections(&mut existing, vec![endpoint(2222)], strategy),
            (1, 0, 0)
        );
        assert_eq!(existing.len(), 2);
        assert_eq!(existing[0].port, 22);
        assert_eq!(existing[1].port, 2222);
    }
}

#[test]
fn rdp_gateway_accepts_a_single_address() {
    let mut conn = Connection {
        protocol: Protocol::Rdp,
        ..endpoint(3389)
    };
    for address in [
        "gw.example.test",
        "gw.example.test:8443",
        "[2001:db8::1]:443",
    ] {
        conn.advanced_settings.rdp_gateway = address.into();
        conn.validate().unwrap();
    }
    conn.advanced_settings.rdp_gateway = "first.example.test,second.example.test".into();
    assert!(conn.validate().unwrap_err().contains("RD Gateway"));
}

#[test]
fn duplicate_import_ids_and_repeated_renames_remain_distinct() {
    let first = endpoint(22);
    let mut second = first.clone();
    second.port = 2222;
    let imported =
        import_connections_json(&export_connections_json(&[first.clone(), second]).unwrap())
            .unwrap();
    assert_ne!(imported[0].id, imported[1].id);
    let mut existing = vec![];
    assert_eq!(
        merge_imported_connections(&mut existing, imported, ImportConflictStrategy::Overwrite),
        (2, 0, 0)
    );
    for _ in 0..3 {
        merge_imported_connections(
            &mut existing,
            vec![first.clone()],
            ImportConflictStrategy::RenameWithSuffix,
        );
    }
    assert_eq!(
        existing.iter().map(|c| &c.id).collect::<HashSet<_>>().len(),
        5
    );
    assert!(existing.iter().any(|c| c.name == "Bastion (Imported 3)"));
}

#[test]
fn backup_schema_rejects_invalid_envelopes_and_accepts_older_backups() {
    let backup = export_connections_json(&[endpoint(22)]).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&backup).unwrap();
    assert_eq!(value["schema_version"], 1);
    value["schema_version"] = 2.into();
    assert!(import_connections_json(&value.to_string()).is_err());
    value.as_object_mut().unwrap().remove("schema_version");
    assert_eq!(
        import_connections_json(&value.to_string()).unwrap().len(),
        1
    );
    assert!(import_connections_json(r#"{"version":"1.5.1","connections":"invalid"}"#).is_err());
    assert!(import_connections_json(r#"{"host":"host with spaces"}"#).is_err());
}

#[test]
fn discovery_ranges_respect_netmask_and_point_to_point_endpoints() {
    let subnet: Ipv4Subnet = "192.168.3.100/23".parse().unwrap();
    assert_eq!(subnet.to_string(), "192.168.2.0/23");
    let hosts = subnet.hosts().unwrap();
    assert_eq!(hosts.len(), 510);
    assert_eq!(hosts.first().unwrap().to_string(), "192.168.2.1");
    assert_eq!(hosts.last().unwrap().to_string(), "192.168.3.254");
    for (cidr, expected) in [("10.0.0.0/30", 2), ("10.0.0.0/31", 2), ("10.0.0.7/32", 1)] {
        assert_eq!(
            cidr.parse::<Ipv4Subnet>().unwrap().hosts().unwrap().len(),
            expected
        );
    }
    for invalid in ["10.0.0.0/33", "192.168.1.1", "[::1]/64"] {
        assert!(invalid.parse::<Ipv4Subnet>().is_err());
    }
    assert!("10.0.0.0/8".parse::<Ipv4Subnet>().unwrap().hosts().is_err());
    assert!("0.0.0.0/0".parse::<Ipv4Subnet>().unwrap().hosts().is_err());
}

#[test]
fn malformed_unicode_mac_addresses_return_errors_instead_of_panicking() {
    assert!(parse_mac_address("€€€€").is_err());
}

#[test]
fn backups_preserve_unfinished_connections() {
    let draft = Connection::default();
    let restored =
        import_connections_json(&export_connections_json(std::slice::from_ref(&draft)).unwrap())
            .unwrap();
    assert_eq!(restored, vec![draft]);
    assert!(import_connections_json(r#"{"unrelated":"object"}"#).is_err());
}

#[test]
fn missing_ports_default_from_the_protocol() {
    let imported =
        import_connections_json(r#"[{"protocol":"ssh","host":"a"},{"protocol":"vnc","host":"b"}]"#)
            .unwrap();
    assert_eq!(imported[0].port, 22);
    assert_eq!(imported[1].port, 5900);
    let explicit: Connection =
        serde_json::from_str(r#"{"protocol":"ssh","host":"a","port":2222}"#).unwrap();
    assert_eq!(explicit.port, 2222);
}

#[test]
fn hosts_that_look_like_options_are_rejected() {
    let conn = Connection {
        host: "-SecurityTypes=None".into(),
        protocol: Protocol::Vnc,
        ..endpoint(5900)
    };
    assert!(conn.validate().is_err());
    assert!(import_connections_json(r#"[{"protocol":"vnc","host":"-via=x"}]"#).is_err());
    assert!(ver::launcher::launch_vnc(&conn, None).is_err());
}

#[test]
fn overwrite_of_different_endpoint_or_identity_rotates_credential_id() {
    let original = endpoint(22);
    let original_id = original.id.clone();
    let overwrite = |imported: Connection| {
        let mut existing = vec![original.clone()];
        let counts = merge_imported_connections(
            &mut existing,
            vec![imported],
            ImportConflictStrategy::Overwrite,
        );
        assert_eq!(counts, (0, 1, 0));
        existing.remove(0).id
    };

    // Matched by ID (as in a JSON backup) but pointing at another server.
    let mut moved = original.clone();
    moved.host = "other.example.test".into();
    assert_ne!(overwrite(moved), original_id);

    let mut new_user = original.clone();
    new_user.username = "new-user".into();
    assert_ne!(overwrite(new_user), original_id);

    let mut tunneled = original.clone();
    tunneled.protocol = Protocol::Vnc;
    let mut tunneled_elsewhere = tunneled.clone();
    tunneled_elsewhere.advanced_settings.ssh_tunnel_host = "gateway.example.test".into();
    let mut existing = vec![tunneled.clone()];
    merge_imported_connections(
        &mut existing,
        vec![tunneled_elsewhere],
        ImportConflictStrategy::Overwrite,
    );
    assert_ne!(existing[0].id, tunneled.id);

    let mut renamed_only = original.clone();
    renamed_only.group = "Elsewhere".into();
    renamed_only.host = "EXAMPLE.test".into();
    assert_eq!(overwrite(renamed_only), original_id);
}

#[test]
fn import_prefers_exact_id_and_skips_ambiguous_overwrites() {
    let first = Connection {
        username: "alice".into(),
        ..endpoint(3389)
    };
    let second = Connection {
        id: uuid::Uuid::new_v4().to_string(),
        username: "bob".into(),
        ..first.clone()
    };
    let mut updated = second.clone();
    updated.group = "Updated".into();
    let mut existing = vec![first.clone(), second.clone()];
    assert_eq!(
        merge_imported_connections(
            &mut existing,
            vec![updated.clone()],
            ImportConflictStrategy::Overwrite
        ),
        (0, 1, 0)
    );
    assert_eq!(existing[0].id, first.id);
    assert_eq!(existing[0].username, "alice");
    assert_eq!(existing[1].id, second.id);
    assert_eq!(existing[1].group, "Updated");

    updated.id = uuid::Uuid::new_v4().to_string();
    updated.group = "Ambiguous".into();
    assert_eq!(
        merge_imported_connections(
            &mut existing,
            vec![updated],
            ImportConflictStrategy::Overwrite
        ),
        (0, 0, 1)
    );
    assert_eq!(existing[0].id, first.id);
    assert_eq!(existing[1].id, second.id);
    assert_eq!(existing[1].group, "Updated");
}

#[test]
fn backup_accounts_survive_full_and_partial_restores_in_either_order() {
    let alice = Connection {
        username: "alice".into(),
        ..endpoint(22)
    };
    let bob = Connection {
        id: Connection::default().id,
        username: "bob".into(),
        ..alice.clone()
    };
    for order in [[alice.clone(), bob.clone()], [bob.clone(), alice.clone()]] {
        let backup = export_connections_json(&order).unwrap();
        for strategy in [
            ImportConflictStrategy::SkipDuplicates,
            ImportConflictStrategy::Overwrite,
        ] {
            let mut selected = vec![order[0].clone()];
            assert_eq!(
                merge_imported_connections(&mut selected, vec![order[1].clone()], strategy),
                (1, 0, 0)
            );
            assert_eq!(selected, order);
            for mut saved in [vec![], vec![alice.clone()]] {
                let restored = import_connections_json(&backup).unwrap();
                let originally_empty = saved.is_empty();
                let counts = merge_imported_connections(&mut saved, restored, strategy);
                let expected = match (originally_empty, strategy) {
                    (true, _) => (2, 0, 0),
                    (false, ImportConflictStrategy::SkipDuplicates) => (1, 0, 1),
                    _ => (1, 1, 0),
                };
                assert_eq!(counts, expected);
                assert_eq!(saved.len(), 2);
                assert!(saved.contains(&alice) && saved.contains(&bob));
                let again = import_connections_json(&backup).unwrap();
                let counts = merge_imported_connections(&mut saved, again, strategy);
                assert_eq!(counts.0, 0);
                assert!(saved.contains(&alice) && saved.contains(&bob));
            }
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn install_and_uninstall_respect_user_data_and_explicit_prefixes() {
    use std::{path::Path, process::Command};

    const DESKTOP: &str = "applications/io.github.dawiisss.ver.desktop";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path();
    let home = fixture.join("test home");
    let data = fixture.join("desktop data");
    let prefix = fixture.join("custom prefix");
    fs::copy(root.join("install.sh"), fixture.join("install.sh")).unwrap();
    std::os::unix::fs::symlink(root.join("data"), fixture.join("data")).unwrap();
    fs::write(fixture.join("ver"), b"fixture binary").unwrap();
    let run = |script: &Path, args: &[&str]| {
        let output = Command::new("bash")
            .arg(script)
            .args(args)
            .current_dir(fixture)
            .env("HOME", &home)
            .env("XDG_DATA_HOME", &data)
            .env("XDG_CONFIG_HOME", fixture.join("config"))
            .env_remove("PREFIX")
            .env_remove("INSTALL_MODE")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let install = fixture.join("install.sh");
    let uninstall = root.join("uninstall.sh");
    run(&install, &["--local", "--no-deps-check", "--user"]);
    let bin = home.join(".local/bin/ver");
    let icon = data.join("icons/hicolor/scalable/apps/io.github.dawiisss.ver.svg");
    assert_eq!(fs::read(&bin).unwrap(), b"fixture binary");
    assert!(data.join(DESKTOP).is_file() && icon.is_file());
    assert!(!data.join("bin/ver").exists() && !data.join("share").exists());

    // A custom prefix coexists with the user install and is removed independently.
    let custom = prefix.to_str().unwrap();
    run(
        &install,
        &["--local", "--no-deps-check", "--prefix", custom],
    );
    assert!(prefix.join("bin/ver").is_file() && prefix.join("share").join(DESKTOP).is_file());
    run(&uninstall, &["--prefix", custom]);
    assert!(!prefix.join("bin/ver").exists() && !prefix.join("share").join(DESKTOP).exists());
    assert!(bin.is_file() && data.join(DESKTOP).is_file());

    // Remove the old --user layout and the former automatic-install desktop entry as well.
    let legacy = [
        data.join("bin/ver"),
        data.join("share").join(DESKTOP),
        home.join(".local/share").join(DESKTOP),
    ];
    for file in &legacy {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"previous install").unwrap();
    }
    let unrelated = data.join("applications/other.desktop");
    fs::write(&unrelated, b"other app").unwrap();
    run(&uninstall, &["--user"]);
    assert!(!bin.exists() && !data.join(DESKTOP).exists() && !icon.exists());
    assert!(legacy.iter().all(|file| !file.exists()));
    assert!(unrelated.is_file());

    let user_data = home.join(".local/share/ver");
    fs::create_dir_all(&user_data).unwrap();
    fs::create_dir_all(fixture.join("relative/ver")).unwrap();
    let preview = Command::new("bash")
        .arg(&uninstall)
        .args(["--user", "--purge", "--dry-run"])
        .current_dir(fixture)
        .env("HOME", &home)
        .env("XDG_DATA_HOME", "relative")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_CACHE_HOME")
        .output()
        .unwrap();
    assert!(preview.status.success());
    let paths = String::from_utf8(preview.stdout).unwrap();
    assert!(paths.contains(user_data.to_str().unwrap()));
    assert!(!paths.contains("relative/ver"));
}
