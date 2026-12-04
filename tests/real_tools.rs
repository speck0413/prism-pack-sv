//! The pack's digests against live runs of the real tools, and the bundled default scripts
//! end to end. Each test is skipped (with a message) when its tool is not on this machine:
//! `scripts/fetch-tools.sh` fetches Verible and slang into tools/bin; Verilator is the user's.

mod common;
use common::*;
use serde_json::json;
use std::path::PathBuf;
use std::process::Command;

fn bundled(name: &str) -> Option<PathBuf> {
    let p = repo().join("tools/bin").join(name);
    if p.is_file() {
        Some(p)
    } else {
        eprintln!("skipped: tools/bin/{name} is missing (run scripts/fetch-tools.sh)");
        None
    }
}

fn on_path(name: &str) -> Option<PathBuf> {
    let found = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    });
    if found.is_none() {
        eprintln!("skipped: {name} is not installed");
    }
    found
}

/// Run a tool in the repository folder, write its output to a log in a scratch folder, digest it.
fn live(tool: &PathBuf, args: &[&str]) -> (serde_json::Value, i32) {
    let out = Command::new(tool)
        .args(args)
        .current_dir(repo())
        .output()
        .unwrap();
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("live.log");
    std::fs::write(&log, text).unwrap();
    let code = out.status.code().unwrap_or(-1);
    let reply = call(
        "digest",
        json!({ "kind": "log", "exit_code": code, "paths": [log.to_string_lossy()] }),
    );
    (reply, code)
}

#[test]
fn live_verible_lint_matches_the_recording() {
    let Some(v) = bundled("verible-verilog-lint") else {
        return;
    };
    let (r, code) = live(&v, &["tests/fixtures/rtl/incomplete_case.sv"]);
    assert_eq!(code, 1);
    assert_eq!(find(&r, "case-missing-default")["line"], 10);
    let (r, code) = live(&v, &["tests/fixtures/rtl/clean_counter.sv"]);
    assert_eq!((code, r["status"].as_str()), (0, Some("pass")), "{r}");
    let (r, _) = live(&v, &["tests/fixtures/rtl/syntax_error.sv"]);
    assert_eq!(r["status"], "fail");
}

#[test]
fn live_slang_catches_each_seeded_bug() {
    let Some(s) = bundled("slang") else { return };
    for (name, rule) in [
        ("width_trunc", "width-trunc"),
        ("latch", "inferred-latch"),
        ("implicit_net", "implicit-net"),
        ("incomplete_case", "case-default"),
    ] {
        let (r, code) = live(
            &s,
            &[
                "--top",
                name,
                "-Weverything",
                "-Werror",
                &format!("tests/fixtures/rtl/{name}.sv"),
            ],
        );
        assert_eq!(code, 1, "{name}: -Werror makes a warning fail the run");
        assert_eq!(r["status"], "fail");
        find(&r, rule);
    }
    let (r, code) = live(
        &s,
        &[
            "--top",
            "clean_counter",
            "-Weverything",
            "-Werror",
            "tests/fixtures/rtl/clean_counter.sv",
        ],
    );
    assert_eq!((code, r["status"].as_str()), (0, Some("pass")), "{r}");
}

#[test]
fn live_verilator_lint_matches_the_recording() {
    let Some(v) = on_path("verilator") else {
        return;
    };
    for (name, rule) in [
        ("width_trunc", "WIDTHTRUNC"),
        ("latch", "LATCH"),
        ("implicit_net", "IMPLICIT"),
        ("incomplete_case", "CASEINCOMPLETE"),
    ] {
        let (r, code) = live(
            &v,
            &[
                "--lint-only",
                "-Wall",
                "--top-module",
                name,
                &format!("tests/fixtures/rtl/{name}.sv"),
            ],
        );
        assert_eq!(code, 1, "{name}");
        find(&r, rule);
    }
    let (r, code) = live(
        &v,
        &[
            "--lint-only",
            "-Wall",
            "--top-module",
            "clean_counter",
            "tests/fixtures/rtl/clean_counter.sv",
        ],
    );
    assert_eq!((code, r["status"].as_str()), (0, Some("pass")), "{r}");
}

/// The bundled default scripts, run the way a flow runs them: after the ticket env.
fn default_script(project: &Project, script: &str, block: &str) -> (i32, String) {
    let env = project.run("ticket-env", &[], &format!("rtl/{block}/**"));
    let shell = format!(
        "{}\nsh \"$SV_PACK/defaults/{script}\"",
        env["stdout"].as_str().unwrap()
    );
    let out = Command::new("sh")
        .arg("-c")
        .arg(shell)
        .current_dir(project.root())
        .env("SV_PACK", repo())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
    )
}

fn rtl_project(block: &str, fixture: &str) -> Project {
    let p = Project::new();
    p.copy_from_repo(
        &format!("tests/fixtures/rtl/{fixture}.sv"),
        &format!("rtl/{block}/{block}.sv"),
    );
    p.write(
        &format!("rtl/{block}/{block}.f"),
        &format!("rtl/{block}/{block}.sv\n"),
    );
    p
}

#[test]
fn the_default_lint_and_elaboration_scripts_pass_clean_rtl_and_fail_seeded_bugs() {
    if bundled("slang").is_none() || bundled("verible-verilog-lint").is_none() {
        return;
    }
    let p = rtl_project("clean_counter", "clean_counter");
    assert_eq!(default_script(&p, "lint-verible.sh", "clean_counter").0, 0);
    let (code, out) = default_script(&p, "elab-slang.sh", "clean_counter");
    assert_eq!(code, 0, "{out}");
    assert!(
        p.root().join("build/sv/clean_counter/ast.json").is_file(),
        "elaboration writes the AST for the contract check"
    );

    for (fixture, lint_fails, elab_rule) in [
        ("incomplete_case", true, "case-default"),
        ("latch", false, "inferred-latch"),
        ("width_trunc", false, "width-trunc"),
        ("implicit_net", false, "implicit-net"),
    ] {
        let p = rtl_project(fixture, fixture);
        let (lint, _) = default_script(&p, "lint-verible.sh", fixture);
        assert_eq!(lint != 0, lint_fails, "{fixture}: lint");
        let (elab, out) = default_script(&p, "elab-slang.sh", fixture);
        assert_ne!(elab, 0, "{fixture}: slang with -Werror must fail: {out}");
        assert!(out.contains(elab_rule), "{fixture}: {out}");
        // and the digest of the script's log names the bug
        let log = p.root().join(format!("build/sv/{fixture}/elab.log"));
        let r = call(
            "digest",
            json!({ "kind": "log", "exit_code": elab, "paths": [log.to_string_lossy()] }),
        );
        find(&r, elab_rule);
    }
}

#[test]
fn the_default_scripts_refuse_to_run_without_their_variables() {
    let out = Command::new("sh")
        .arg(repo().join("defaults/elab-slang.sh"))
        .env_remove("SV_RTL_F")
        .output()
        .unwrap();
    assert!(!out.status.success());
}
