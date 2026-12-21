use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

const DEFAULT_API_BASE: &str = "http://localhost:30008/v1";
const DEFAULT_MODEL: &str = "RadixArk/Qwen4-35B-A3B-NVFP4";

fn api_base() -> String {
    std::env::var("LOCAL_LLM_API_BASE").unwrap_or_else(|_| DEFAULT_API_BASE.to_string())
}

fn model_id() -> String {
    std::env::var("LOCAL_LLM_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string())
}

fn freehand_bin() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().unwrap().parent().unwrap();
    let bin = workspace_root.join("target/debug/freehand-app");
    assert!(
        bin.exists(),
        "compiled freehand-app binary not found at {} (run `cargo build -p freehand-app` first)",
        bin.display()
    );
    bin
}

struct RunOutcome {
    events: Vec<Value>,
    result: Value,
    session_id: String,
    summary: String,
    tool_calls: Vec<String>,
}

fn run_freehand(fh_home: &Path, workdir: &Path, prompt: &str, resume: bool) -> RunOutcome {
    let base = api_base();
    let model = model_id();
    let mut args = Vec::new();
    if resume {
        args.push("-c");
    }
    args.extend([
        "-p",
        prompt,
        "--json",
        "--provider",
        "openai-chat",
        "--api-base",
        &base,
        "--model",
        &model,
    ]);

    let out = Command::new(freehand_bin())
        .current_dir(workdir)
        .env("FREEHAND_HOME", fh_home)
        .args(&args)
        .output()
        .expect("spawn freehand-app");

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert_eq!(
        out.status.code(),
        Some(0),
        "freehand-app failed (code {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );

    let events: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("bad NDJSON line '{l}': {e}")))
        .collect();

    assert!(
        events.iter().any(|e| e["type"] == "session"),
        "missing session event in {events:?}"
    );
    assert!(
        events.iter().any(|e| e["type"] == "model_call"),
        "missing model_call event in {events:?}"
    );

    let tool_calls: Vec<String> = events
        .iter()
        .filter(|e| e["type"] == "tool_call")
        .filter_map(|e| e["command"].as_str().map(str::to_string))
        .collect();

    let result = events
        .iter()
        .find(|e| e["type"] == "result")
        .expect("missing result event")
        .clone();
    assert_eq!(result["status"], "done");

    let session_id = result["session"]
        .as_str()
        .expect("session id in result")
        .to_string();
    let summary = result["summary"].as_str().unwrap_or("").to_string();

    RunOutcome {
        events,
        result,
        session_id,
        summary,
        tool_calls,
    }
}

/// Case 1: Prompt with reading an existing file and extracting exact values.
#[test]
#[ignore = "requires live local LLM at http://localhost:30008/v1"]
fn live_01_read_file() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(workdir.join("data")).unwrap();
    std::fs::write(
        workdir.join("data/inventory.txt"),
        "SECRET_CODE=TOKEN-9482-ALPHA\napple: 12\nbanana: 7\ncherry: 23\n",
    )
    .unwrap();

    let outcome = run_freehand(
        &fh_home,
        &workdir,
        "Read the file data/inventory.txt in the current directory using bash. Reply with the exact SECRET_CODE value and the sum of the three item prices (apple + banana + cherry).",
        false,
    );

    println!("[live_01_read_file] tool_calls: {:?}", outcome.tool_calls);
    println!("[live_01_read_file] summary: {}", outcome.summary);
    println!("[live_01_read_file] usage: {}", outcome.result["usage"]);

    assert!(
        !outcome.tool_calls.is_empty(),
        "expected at least one bash tool call"
    );
    assert!(
        outcome.summary.contains("TOKEN-9482-ALPHA"),
        "expected summary to contain TOKEN-9482-ALPHA, got: {}",
        outcome.summary
    );
    assert!(
        outcome.summary.contains("42"),
        "expected summary to contain sum 42, got: {}",
        outcome.summary
    );
    assert!(fh_home
        .join("sessions")
        .join(&outcome.session_id)
        .join("transcript.json")
        .is_file());
}

/// Case 2: Prompt to write multiple files with exact required contents.
#[test]
#[ignore = "requires live local LLM at http://localhost:30008/v1"]
fn live_02_write_files() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(&workdir).unwrap();

    let outcome = run_freehand(
        &fh_home,
        &workdir,
        "Use bash to create two files in the current directory:\n1. config/app.env containing exactly two lines:\nAPP_NAME=freehand-rust\nAPP_PORT=8080\n2. notes/summary.txt containing the text:\nHello from Qwen4\nConfirm both files are created and reply concisely.",
        false,
    );

    println!("[live_02_write_files] tool_calls: {:?}", outcome.tool_calls);
    println!("[live_02_write_files] summary: {}", outcome.summary);
    println!("[live_02_write_files] usage: {}", outcome.result["usage"]);

    assert!(!outcome.tool_calls.is_empty());
    let env_text = std::fs::read_to_string(workdir.join("config/app.env"))
        .expect("config/app.env should exist");
    let summary_text = std::fs::read_to_string(workdir.join("notes/summary.txt"))
        .expect("notes/summary.txt should exist");

    assert!(
        env_text.contains("APP_NAME=freehand-rust") && env_text.contains("APP_PORT=8080"),
        "unexpected config/app.env content: {env_text:?}"
    );
    assert!(
        summary_text.contains("Hello from Qwen4"),
        "unexpected notes/summary.txt content: {summary_text:?}"
    );
}

/// Case 3: Prompt to write an executable shell script and verify it runs cleanly.
#[test]
#[ignore = "requires live local LLM at http://localhost:30008/v1"]
fn live_03_write_shell_script() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(&workdir).unwrap();

    let outcome = run_freehand(
        &fh_home,
        &workdir,
        "Use bash to write an executable shell script at scripts/greet.sh with a bash shebang (#!/usr/bin/env bash or #!/bin/bash) that takes the first positional argument $1 and prints GREETING:$1 (for example, running ./scripts/greet.sh World prints GREETING:World). Run chmod +x scripts/greet.sh and leave the script in place.",
        false,
    );

    println!(
        "[live_03_write_shell_script] tool_calls: {:?}",
        outcome.tool_calls
    );
    println!("[live_03_write_shell_script] summary: {}", outcome.summary);
    println!(
        "[live_03_write_shell_script] usage: {}",
        outcome.result["usage"]
    );

    let script_path = workdir.join("scripts/greet.sh");
    assert!(script_path.is_file(), "scripts/greet.sh should exist");

    let script_src = std::fs::read_to_string(&script_path).unwrap();
    assert!(
        script_src.starts_with("#!"),
        "script should start with shebang, got:\n{script_src}"
    );
    let mode = std::fs::metadata(&script_path)
        .unwrap()
        .permissions()
        .mode();
    assert!(
        mode & 0o111 != 0,
        "scripts/greet.sh should be executable (mode={mode:#o})"
    );

    let exec_out = Command::new(&script_path)
        .arg("RustTest")
        .current_dir(&workdir)
        .output()
        .expect("execute scripts/greet.sh");
    assert_eq!(exec_out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&exec_out.stdout).trim(),
        "GREETING:RustTest"
    );
}

/// Case 4: Prompt to execute bash commands to analyze a file and write command output.
#[test]
#[ignore = "requires live local LLM at http://localhost:30008/v1"]
fn live_04_execute_command() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(&workdir).unwrap();
    std::fs::write(workdir.join("numbers.txt"), "10\n25\n30\n15\n20\n").unwrap();

    let outcome = run_freehand(
        &fh_home,
        &workdir,
        "Execute bash commands to count the number of lines and compute the sum of all integers in numbers.txt. Write the exact result to cmd_result.txt in the format `COUNT=<count> SUM=<sum>` (for example `COUNT=5 SUM=100`). Reply with the exact result.",
        false,
    );

    println!(
        "[live_04_execute_command] tool_calls: {:?}",
        outcome.tool_calls
    );
    println!("[live_04_execute_command] summary: {}", outcome.summary);
    println!(
        "[live_04_execute_command] usage: {}",
        outcome.result["usage"]
    );

    assert!(!outcome.tool_calls.is_empty());
    let result_text = std::fs::read_to_string(workdir.join("cmd_result.txt"))
        .expect("cmd_result.txt should exist");
    assert!(
        result_text.contains("COUNT=5") && result_text.contains("SUM=100"),
        "unexpected cmd_result.txt content: {result_text:?}"
    );
    assert!(
        outcome.summary.contains("100"),
        "expected summary to mention 100, got: {}",
        outcome.summary
    );
}

/// Case 5: Multi-step workflow (read file -> write shell script -> execute script -> write output -> resume session with -c).
#[test]
#[ignore = "requires live local LLM at http://localhost:30008/v1"]
fn live_05_read_script_execute_and_resume() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(workdir.join("logs")).unwrap();
    std::fs::write(
        workdir.join("logs/events.csv"),
        "service,status\nauth,ok\napi,error\ndb,ok\napi,error\nworker,error\n",
    )
    .unwrap();

    let outcome1 = run_freehand(
        &fh_home,
        &workdir,
        "Read logs/events.csv, then write an executable shell script analyze.sh that counts how many lines end with `,error` in logs/events.csv and writes `ERRORS=<count>` into report.txt. Run chmod +x analyze.sh, execute ./analyze.sh, and confirm report.txt.",
        false,
    );

    println!("[live_05 turn 1] tool_calls: {:?}", outcome1.tool_calls);
    println!("[live_05 turn 1] summary: {}", outcome1.summary);

    let script_path = workdir.join("analyze.sh");
    assert!(script_path.is_file(), "analyze.sh should exist");
    let mode = std::fs::metadata(&script_path)
        .unwrap()
        .permissions()
        .mode();
    assert!(mode & 0o111 != 0, "analyze.sh should be executable");

    let report_text =
        std::fs::read_to_string(workdir.join("report.txt")).expect("report.txt should exist");
    assert!(
        report_text.trim().contains("ERRORS=3"),
        "expected report.txt to contain ERRORS=3, got: {report_text:?}"
    );

    // Resume the exact same session with -c
    let outcome2 = run_freehand(
        &fh_home,
        &workdir,
        "Run a bash command to print report.txt and reply with its exact contents.",
        true,
    );

    println!(
        "[live_05 turn 2 (resumed)] tool_calls: {:?}",
        outcome2.tool_calls
    );
    println!("[live_05 turn 2 (resumed)] summary: {}", outcome2.summary);
    println!(
        "[live_05 turn 2 (resumed)] usage: {}",
        outcome2.result["usage"]
    );

    assert_eq!(
        outcome1.session_id, outcome2.session_id,
        "resumed run should reuse the same session id"
    );
    assert!(
        outcome2.summary.contains("ERRORS=3"),
        "expected resumed summary to contain ERRORS=3, got: {}",
        outcome2.summary
    );
    assert!(
        outcome2.events.iter().any(|e| e["type"] == "tool_output"),
        "expected tool_output event in resumed run"
    );
}
