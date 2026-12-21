use conformance_tests::fakes::load_fixture;
use freehand_app::{cli, daemon, server};
use freehand_tui::{parse_slash_command, ScreenLog, SlashCommand, SCROLLBACK_LINES};
use tempfile::tempdir;

/// TC-05-001 (Covers REQ-05-001)
#[test]
fn tc_05_001_embedded_web_assets_and_theme_injection() {
    let fx = load_fixture("wire/web_static_bootstrap.json");
    let (mime, body) = server::embedded_web_asset("/", "dark").expect("index.html embedded");
    assert!(mime.starts_with("text/html"));
    let html = String::from_utf8(body).unwrap();
    assert!(html.contains(fx["theme_attr"].as_str().unwrap()));
}

/// TC-05-002 (Covers REQ-05-002)
#[test]
fn tc_05_002_desktop_background_json_contract() {
    let _fx = load_fixture("api/desktop_background_contract.json");
    let tmp = tempdir().unwrap();
    let info = daemon::ensure(tmp.path(), "desktop-smoke").unwrap();
    let json = serde_json::to_value(&info).unwrap();
    for key in ["url", "version", "reused", "stale"] {
        assert!(json.get(key).is_some(), "missing key {key}");
    }
}

/// TC-05-003 (Covers REQ-05-003)
#[test]
fn tc_05_003_tui_slash_commands_and_scrollback_cap() {
    let fx = load_fixture("api/tui_slash_commands.json");
    for cmd in fx["commands"].as_array().unwrap() {
        assert!(parse_slash_command(cmd.as_str().unwrap()).is_some());
    }
    assert_eq!(parse_slash_command("/branch"), Some(SlashCommand::Fork));
    assert_eq!(parse_slash_command("/clear"), Some(SlashCommand::New));
    assert_eq!(parse_slash_command("/exit"), Some(SlashCommand::Quit));

    let mut log = ScreenLog::new();
    for i in 0..(SCROLLBACK_LINES + 1000) {
        log.push(format!("line {i}"));
    }
    assert_eq!(log.len(), SCROLLBACK_LINES);
}

/// TC-05-004 (Covers REQ-05-004)
#[test]
fn tc_05_004_lean_build_subcommands_smoke() {
    let _fx = load_fixture("api/lean_build_smoke.json");
    for sub in ["web", "mcp", "acp", "doctor", "gc"] {
        let inv = cli::parse_args(&["freehand", sub]).unwrap();
        assert_eq!(inv.subcommand, sub);
    }
}
