//! The real tools on the seeded-bug designs, and the bundled default scripts end to end. A gate's
//! verdict is the command's exit code, so these tests check exit codes only. Each test is skipped
//! (with a message) when its tool is not on this machine: `scripts/fetch-tools.sh` fetches
//! Verible and slang into tools/bin; Verilator is the user's.

mod common;
use common::*;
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

/// Run a tool in the repository folder and return its exit code.
fn exit_of(tool: &PathBuf, args: &[&str]) -> i32 {
    Command::new(tool)
        .args(args)
        .current_dir(repo())
        .output()
        .unwrap()
        .status
        .code()
        .unwrap_or(-1)
}

const SEEDED: [&str; 4] = ["width_trunc", "latch", "implicit_net", "incomplete_case"];

#[test]
fn live_verible_lint_fails_an_incomplete_case_and_passes_clean_rtl() {
    let Some(v) = bundled("verible-verilog-lint") else {
        return;
    };
    assert_ne!(exit_of(&v, &["tests/fixtures/rtl/incomplete_case.sv"]), 0);
    assert_ne!(exit_of(&v, &["tests/fixtures/rtl/syntax_error.sv"]), 0);
    assert_eq!(exit_of(&v, &["tests/fixtures/rtl/clean_counter.sv"]), 0);
}

#[test]
fn live_slang_with_werror_fails_each_seeded_bug() {
    let Some(s) = bundled("slang") else { return };
    let slang = |name: &str| {
        exit_of(
            &s,
            &[
                "--top",
                name,
                "-Weverything",
                "-Werror",
                &format!("tests/fixtures/rtl/{name}.sv"),
            ],
        )
    };
    for name in SEEDED {
        assert_ne!(
            slang(name),
            0,
            "{name}: -Werror makes a warning fail the run"
        );
    }
    assert_eq!(slang("clean_counter"), 0);
}

#[test]
fn live_verilator_lint_fails_each_seeded_bug() {
    let Some(v) = on_path("verilator") else {
        return;
    };
    let lint = |name: &str| {
        exit_of(
            &v,
            &[
                "--lint-only",
                "-Wall",
                "--top-module",
                name,
                &format!("tests/fixtures/rtl/{name}.sv"),
            ],
        )
    };
    for name in SEEDED {
        assert_ne!(lint(name), 0, "{name}");
    }
    assert_eq!(lint("clean_counter"), 0);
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

    for (fixture, lint_fails) in [
        ("incomplete_case", true),
        ("latch", false),
        ("width_trunc", false),
        ("implicit_net", false),
    ] {
        let p = rtl_project(fixture, fixture);
        let (lint, _) = default_script(&p, "lint-verible.sh", fixture);
        assert_eq!(lint != 0, lint_fails, "{fixture}: lint");
        let (elab, out) = default_script(&p, "elab-slang.sh", fixture);
        assert_ne!(elab, 0, "{fixture}: slang with -Werror must fail: {out}");
        assert!(
            p.root()
                .join(format!("build/sv/{fixture}/elab.log"))
                .is_file(),
            "{fixture}: the full log is on disk for the agent to grep"
        );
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
