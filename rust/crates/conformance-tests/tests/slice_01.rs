use conformance_tests::fakes::load_fixture;
use freehand_core::{
    auth, calltrace, config, connections, imagefiles, modelmetadata, paths, pricing, safepath,
    session, shellenv, trust, workbench_state, AuthData, AuthKind, CoreError, ShellEnvPolicy,
    TokenRates, UsageCounts, UserConfig,
};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use tempfile::tempdir;

/// TC-01-001 (Covers REQ-01-001)
#[test]
fn tc_01_001_home_directory_resolution_and_0700_permissions() {
    let _fx = load_fixture("io/home_permissions.json");
    let tmp = tempdir().unwrap();
    let custom = tmp.path().join("custom-fh");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::set_permissions(&custom, std::fs::Permissions::from_mode(0o755)).unwrap();

    let resolved = paths::resolve_home(Some(custom.to_str().unwrap()), tmp.path()).unwrap();
    assert_eq!(resolved, custom);
    let mode = std::fs::metadata(&resolved).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

/// TC-01-002 (Covers REQ-01-002)
#[test]
fn tc_01_002_private_atomic_auth_and_host_id() {
    let fx = load_fixture("data/auth_valid.json");
    let tmp = tempdir().unwrap();
    let store = auth::AuthStore::open(tmp.path());
    let data: AuthData = serde_json::from_value(fx["auth"].clone()).unwrap();
    store.save(&data).unwrap();
    assert_eq!(store.load().unwrap(), data);
    assert!(store.has_login().unwrap());
    let hid = store.host_id().unwrap();
    assert!(hid.starts_with("urn:uuid:"));
    let auth_mode = std::fs::metadata(tmp.path().join("auth.json"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(auth_mode, 0o600);
}

/// TC-01-003 (Covers REQ-01-003)
#[test]
fn tc_01_003_config_parsing_and_invalid_compaction() {
    let valid = load_fixture("data/config_valid.json");
    let parsed = config::parse_user_config(&valid["config"].to_string()).unwrap();
    assert_eq!(parsed.provider.as_deref(), Some("openai-responses"));

    let invalid = load_fixture("data/config_invalid_compaction.json");
    for case in invalid["cases"].as_array().unwrap() {
        let raw = case["raw"].as_str().unwrap();
        assert!(matches!(
            config::parse_user_config(raw),
            Err(CoreError::Settings(_))
        ));
    }
}

/// TC-01-004 (Covers REQ-01-004)
#[test]
fn tc_01_004_key_stays_with_its_service_and_precedence() {
    let _fx = load_fixture("data/credential_precedence.json");
    let mut env = BTreeMap::new();
    env.insert("OPENAI_API_KEY".into(), "<FAKE_ENV_KEY>".into());
    let mut saved = BTreeMap::new();
    saved.insert("OPENAI_API_KEY".into(), "<FAKE_SAVED_KEY>".into());

    let (tok, kind) = auth::resolve_credential(
        "openai-responses",
        "https://api.openai.com/v1",
        None,
        &env,
        &saved,
    )
    .unwrap();
    assert_eq!(tok.as_deref(), Some("<FAKE_ENV_KEY>"));
    assert_eq!(kind, AuthKind::ApiKey);

    let (tok_proxy, kind_proxy) = auth::resolve_credential(
        "openai-responses",
        "https://proxy.example.invalid/v1",
        None,
        &env,
        &saved,
    )
    .unwrap();
    assert_eq!(tok_proxy, None);
    assert_eq!(kind_proxy, AuthKind::None);

    let mut bad_env = BTreeMap::new();
    bad_env.insert("OPENAI_API_KEY".into(), "sk-\u{00e9}".into());
    assert_eq!(
        auth::resolve_credential(
            "openai-responses",
            "https://api.openai.com/v1",
            None,
            &bad_env,
            &saved
        ),
        Err(CoreError::InvalidKey)
    );
}

/// TC-01-005 (Covers REQ-01-005)
#[test]
fn tc_01_005_connection_profiles_and_redacted_overview() {
    let fx = load_fixture("data/connections_profiles.json");
    assert_eq!(
        connections::assign_key_env("work-gw"),
        "FREEHAND_CONNECTION_WORK_GW_API_KEY"
    );
    assert!(connections::validate_profile_id("work-gw").is_ok());
    assert!(connections::validate_profile_id("bad id!").is_err());

    let cfg: UserConfig = serde_json::from_value(fx).unwrap();
    let mut saved = BTreeMap::new();
    saved.insert(
        "FREEHAND_CONNECTION_WORK_GW_API_KEY".into(),
        "<FAKE_SECRET_KEY>".into(),
    );
    let ov = connections::overview(&cfg, &saved).to_string();
    assert!(!ov.contains("<FAKE_SECRET_KEY>"));
}

/// TC-01-006 (Covers REQ-01-006)
#[test]
fn tc_01_006_folder_trust_boundaries() {
    let _fx = load_fixture("io/trust_boundaries.json");
    let tmp = tempdir().unwrap();
    std::fs::write(tmp.path().join("AGENTS.md"), "# rules").unwrap();

    let untrusted = UserConfig::default();
    let ctx_untrusted = trust::load_project_context(tmp.path(), &untrusted).unwrap();
    assert!(ctx_untrusted.agents_md.is_none());

    let mut trusted = UserConfig::default();
    trusted
        .projects
        .insert(tmp.path().to_string_lossy().into(), "trusted".into());
    let ctx_trusted = trust::load_project_context(tmp.path(), &trusted).unwrap();
    assert_eq!(ctx_trusted.agents_md.as_deref(), Some("# rules"));
}

/// TC-01-007 (Covers REQ-01-007)
#[test]
fn tc_01_007_safepath_containment_and_symlink_rejection() {
    let _fx = load_fixture("io/safepath_cases.json");
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("work");
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("sym")).unwrap();

    assert!(safepath::check_within(&root, &root.join("sub/file.txt"), false).is_ok());
    assert_eq!(
        safepath::check_within(&root, &root.join("../outside/x"), false),
        Err(CoreError::OutsideRoot)
    );
    assert_eq!(
        safepath::check_within(&root, &root.join("sym/file.txt"), false),
        Err(CoreError::OutsideRoot)
    );
}

/// TC-01-008 (Covers REQ-01-008)
#[test]
fn tc_01_008_shellenv_policy_filtering() {
    let fx = load_fixture("io/shellenv_policy.json");
    let input: BTreeMap<String, String> = serde_json::from_value(fx["input_env"].clone()).unwrap();
    let policy = ShellEnvPolicy {
        inherit: Some("all".into()),
        ignore_default_excludes: Some(false),
        ..Default::default()
    };
    let out = shellenv::filter_env(&input, Some(&policy));
    assert!(out.contains_key("PATH"));
    assert!(!out.contains_key("OPENAI_API_KEY"));
    assert!(!out.contains_key("MY_SECRET"));
}

/// TC-01-009 (Covers REQ-01-009)
#[test]
fn tc_01_009_image_sniffing_and_structural_validation() {
    let _fx = load_fixture("data/image_validation.json");
    let valid_png: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x04, 0x00, 0x00, 0x00, 0xb5,
        0x1c, 0x0c, 0x02, 0x00, 0x00, 0x00, 0x0b, b'I', b'D', b'A', b'T', 0x78, 0xda, 0x63, 0x64,
        0x60, 0x00, 0x00, 0x00, 0x06, 0x00, 0x02, 0x30, 0x81, 0xd0, 0x2f, 0x00, 0x00, 0x00, 0x00,
        b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    assert_eq!(imagefiles::sniff_and_validate(valid_png), Ok("image/png"));
    assert!(imagefiles::sniff_and_validate(&valid_png[..16]).is_err());
    assert!(imagefiles::sniff_and_validate(b"hello world").is_err());
}

/// TC-01-010 (Covers REQ-01-010)
#[test]
fn tc_01_010_model_effort_fitting_and_icon_slugs() {
    let fx = load_fixture("data/model_efforts.json");
    for case in fx["cases"].as_array().unwrap() {
        let req = case["requested"].as_str().unwrap();
        let sup: Vec<&str> = case["supported"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let exp = case["expected"].as_str().unwrap();
        assert_eq!(modelmetadata::fit_effort(req, &sup).as_deref(), Some(exp));
    }
    assert!(modelmetadata::validate_icon_slug("openai-color").is_ok());
    assert!(modelmetadata::validate_icon_slug("../etc/passwd").is_err());
}

/// TC-01-011 (Covers REQ-01-011)
#[test]
fn tc_01_011_calltrace_deduplication_and_roundtrip() {
    let fx = load_fixture("data/calltrace_roundtrip.json");
    let tmp = tempdir().unwrap();
    let mut trace = calltrace::CallTrace::open(tmp.path()).unwrap();
    let reqs = fx["requests"].as_array().unwrap();
    let n1 = trace
        .record_request(
            1,
            &reqs[0]["frame"],
            "input",
            reqs[0]["items"].as_array().unwrap(),
        )
        .unwrap();
    let n2 = trace
        .record_request(
            2,
            &reqs[1]["frame"],
            "input",
            reqs[1]["items"].as_array().unwrap(),
        )
        .unwrap();
    assert_eq!(n1, 1);
    assert_eq!(n2, 2);
    let (_rebuilt, keep) = trace.rebuild_and_verify(2).unwrap();
    assert_eq!(keep, 1);
}

/// TC-01-012 (Covers REQ-01-012)
#[test]
fn tc_01_012_token_pricing_and_unknown_cost() {
    let _fx = load_fixture("data/pricing_cases.json");
    let rates = TokenRates {
        input: 1e-6,
        cached_input: 1e-7,
        cache_write: 1.25e-6,
        output: 5e-6,
    };
    let usage = UsageCounts {
        input_tokens: 10_000,
        cached_tokens: 4_000,
        cache_write_tokens: 1_000,
        output_tokens: 500,
    };
    let (cost, known) = pricing::compute_cost(Some(&rates), &usage);
    assert!(known);
    assert!((cost - 0.00915).abs() < 1e-9);

    let (cost2, known2) = pricing::compute_cost(None, &usage);
    assert!(!known2);
    assert_eq!(cost2, 0.0);
}

/// TC-01-013 (Covers REQ-01-013)
#[test]
fn tc_01_013_workbench_state_patch_and_sequence_guards() {
    let _fx = load_fixture("data/workbench_state_patch.json");
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("workbench.sqlite3");
    let mut db = workbench_state::WorkbenchStateDb::open(&db_path).unwrap();
    assert!(db
        .patch("c1", 1, &serde_json::json!({"theme": "dark"}))
        .unwrap());
    assert!(!db
        .patch("c1", 1, &serde_json::json!({"theme": "light"}))
        .unwrap());
    assert!(matches!(
        db.patch("c1", 2, &serde_json::json!({"disallowed_key": "x"})),
        Err(CoreError::DisallowedKey(_))
    ));
}

/// TC-01-014 (Covers REQ-01-014)
#[test]
fn tc_01_014_session_meta_recovery_from_corrupt_state() {
    let _fx = load_fixture("data/session_meta_recovery.json");
    let tmp = tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join(".state")).unwrap();
    std::fs::create_dir_all(tmp.path().join("log/outputs")).unwrap();
    std::fs::write(tmp.path().join(".state/meta.json"), "not-json").unwrap();
    std::fs::write(tmp.path().join("log/outputs/t003_c2.txt"), "$ echo ok\n").unwrap();
    std::fs::write(
        tmp.path().join("transcript.json"),
        r#"{"items":[{"role":"user","content":"hi"}]}"#,
    )
    .unwrap();

    let meta = session::recover_meta(tmp.path()).unwrap();
    assert_eq!(meta.turn, 3);
    assert!(!meta.cost_known);
}
