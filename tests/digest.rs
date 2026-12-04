//! Digest tests on recorded tool output (tests/recorded: real Verilator 5.032, Verible and slang
//! runs, Verilator and Icarus simulations) and on hand-written samples (tests/handwritten).

mod common;
use common::*;
use serde_json::json;

fn expect_fail(reply: &serde_json::Value) {
    assert_eq!(reply["status"], "fail", "{reply}");
}

#[test]
fn verilator_seeded_bugs_are_found_with_file_line_and_rule() {
    for (name, rule, line) in [
        ("width_trunc", "WIDTHTRUNC", 9),
        ("latch", "LATCH", 7),
        ("implicit_net", "IMPLICIT", 13),
        ("incomplete_case", "CASEINCOMPLETE", 10),
    ] {
        let r = digest_log(&format!("tests/recorded/verilator-{name}.log"), Some(1));
        expect_fail(&r);
        let f = find(&r, rule);
        assert_eq!(
            f["severity"], "error",
            "{name}: a hardware bug class is an error"
        );
        assert_eq!(f["line"], line, "{name}");
        assert!(
            f["file"].as_str().unwrap().ends_with(&format!("{name}.sv")),
            "{name}: {f}"
        );
        assert!(!f["message"].as_str().unwrap().is_empty());
    }
}

#[test]
fn verilator_clean_run_passes_and_a_style_warning_alone_does_not_fail_it() {
    let r = digest_log("tests/recorded/verilator-clean_counter.log", Some(0));
    assert_eq!(r["status"], "pass", "{r}");
    assert!(r["findings"].as_array().unwrap().is_empty());
    // implicit_net also has a DECLFILENAME style warning: it stays a warning
    let r = digest_log("tests/recorded/verilator-implicit_net.log", Some(1));
    assert_eq!(find(&r, "DECLFILENAME")["severity"], "warning");
}

#[test]
fn verilator_errors_without_a_position_are_kept() {
    let r = digest_log("tests/recorded/verilator-syntax_error.log", Some(1));
    expect_fail(&r);
    assert!(finding_rules(&r).contains(&"ERROR".to_string()), "{r}");
    let r = digest_log("tests/recorded/verilator-undeclared.log", Some(1));
    let f = find(&r, "ERROR");
    assert_eq!(f["line"], 6);
    assert!(f["message"].as_str().unwrap().contains("missing_sig"));
}

#[test]
fn verible_lint_findings_carry_the_rule_name() {
    let r = digest_log("tests/recorded/verible-incomplete_case.log", Some(1));
    let f = find(&r, "case-missing-default");
    assert_eq!(f["line"], 10);
    assert_eq!(
        f["severity"], "error",
        "a missing default is a hardware bug class"
    );
    assert!(f["file"].as_str().unwrap().ends_with("incomplete_case.sv"));
    assert!(
        !f["message"].as_str().unwrap().contains("[Style"),
        "the section tag is cut from the message"
    );
    for clean in ["clean_counter", "latch", "width_trunc"] {
        let r = digest_log(&format!("tests/recorded/verible-{clean}.log"), Some(0));
        assert_eq!(r["status"], "pass", "{clean}: {r}");
    }
}

#[test]
fn verible_syntax_errors_fail() {
    for log in ["verible-syntax_error", "verible-syntax-syntax_error"] {
        let r = digest_log(&format!("tests/recorded/{log}.log"), Some(1));
        expect_fail(&r);
        assert_eq!(find(&r, "syntax-error")["line"], 8);
    }
}

#[test]
fn slang_warnings_and_errors() {
    for (name, rule, line) in [
        ("width_trunc", "width-trunc", 9),
        ("latch", "inferred-latch", 8),
        ("implicit_net", "implicit-net", 13),
        ("incomplete_case", "case-default", 10),
    ] {
        // slang exits 0 when warnings are not errors: the digest still fails a serious one
        let r = digest_log(&format!("tests/recorded/slang-{name}.log"), Some(0));
        expect_fail(&r);
        let f = find(&r, rule);
        assert_eq!(f["line"], line, "{name}");
        assert_eq!(f["severity"], "error", "{name}");
    }
    let r = digest_log("tests/recorded/slang-undeclared.log", Some(1));
    let f = find(&r, "slang-error");
    assert_eq!(f["line"], 6);
    assert!(f["message"]
        .as_str()
        .unwrap()
        .contains("undeclared identifier"));
    let r = digest_log("tests/recorded/slang-clean_counter.log", Some(0));
    assert_eq!(r["status"], "pass");
}

#[test]
fn a_non_zero_exit_always_fails_even_with_a_clean_log() {
    let r = digest_log("tests/recorded/slang-clean_counter.log", Some(3));
    expect_fail(&r);
    assert_eq!(find(&r, "exit_code")["severity"], "error");
    assert!(r["summary"].as_str().unwrap().contains("exit code 3"));
}

#[test]
fn a_missing_exit_code_a_missing_log_and_no_log_all_fail() {
    expect_fail(&digest_log("tests/recorded/slang-clean_counter.log", None));
    let r = call(
        "digest",
        json!({ "kind": "log", "exit_code": 0, "paths": ["/nonexistent/log.txt"] }),
    );
    expect_fail(&r);
    assert!(finding_rules(&r).contains(&"log_unreadable".to_string()));
    let r = call(
        "digest",
        json!({ "kind": "log", "exit_code": 0, "paths": [] }),
    );
    expect_fail(&r);
}

#[test]
fn a_digest_never_loosens_a_gate() {
    // exit 0 with a serious finding fails; no input gives a pass without an exit code of 0
    for log in [
        "tests/recorded/verilator-latch.log",
        "tests/recorded/slang-latch.log",
    ] {
        expect_fail(&digest_log(log, Some(0)));
    }
    for code in [1, 2, 127, 134, -1] {
        expect_fail(&digest_log(
            "tests/recorded/slang-clean_counter.log",
            Some(code),
        ));
    }
}

#[test]
fn yosys_patterns() {
    let r = digest_log("tests/handwritten/yosys-latch.log", Some(1));
    for rule in [
        "yosys-latch",
        "yosys-comb-loop",
        "yosys-implicit-net",
        "yosys-undriven",
        "yosys-error",
    ] {
        assert_eq!(find(&r, rule)["severity"], "error", "{rule}");
    }
    assert_eq!(find(&r, "yosys-warning")["severity"], "warning");
    let latch = find(&r, "yosys-latch");
    assert_eq!(
        latch["line"], 7,
        "the position is read from the process name"
    );
    assert!(latch["file"].as_str().unwrap().ends_with("latch.sv"));
    assert!(
        r["summary"].as_str().unwrap().contains("Number of cells"),
        "stat is in the summary"
    );
}

#[test]
fn symbiyosys_patterns() {
    let r = digest_log("tests/handwritten/sby-fail.log", Some(2));
    let f = find(&r, "sby-assert-failed");
    assert_eq!(
        (f["file"].as_str().unwrap(), f["line"].as_i64().unwrap()),
        ("fifo.sv", 42)
    );
    assert!(f["message"].as_str().unwrap().contains("a_no_overflow"));
    assert_eq!(find(&r, "sby-cover-unreached")["line"], 50);
    assert_eq!(find(&r, "sby-fail")["severity"], "error");
    // UNKNOWN (a timeout) is not a pass either
    let r = digest_log("tests/handwritten/sby-unknown.log", Some(4));
    assert_eq!(find(&r, "sby-unknown")["severity"], "error");
    let r = digest_log("tests/handwritten/sby-pass.log", Some(0));
    assert_eq!(r["status"], "pass", "{r}");
}

#[test]
fn simulator_logs_count_failures_and_name_the_first() {
    let r = digest_log("tests/handwritten/uvm-fail.log", Some(1));
    assert_eq!(r["sim"]["uvm_error"], 3);
    assert_eq!(r["sim"]["uvm_fatal"], 1);
    assert!(r["sim"]["first_failure"]
        .as_str()
        .unwrap()
        .contains("fifo_scoreboard.sv:104"));
    assert!(r["summary"]
        .as_str()
        .unwrap()
        .contains("UVM_ERROR=3 UVM_FATAL=1"));
    // the report summary alone is enough to fail an exit-0 run
    let r = digest_log("tests/handwritten/uvm-summary-only.log", Some(0));
    expect_fail(&r);
    assert_eq!(r["sim"]["uvm_error"], 2);
    let r = digest_log("tests/handwritten/uvm-pass.log", Some(0));
    assert_eq!(r["status"], "pass", "{r}");
    assert_eq!(r["sim"]["uvm_error"], 0);

    let r = digest_log("tests/handwritten/simulators.log", Some(1));
    let rules = finding_rules(&r);
    for want in ["ASSERT", "TBERR", "TIMEOUT"] {
        assert!(rules.contains(&want.to_string()), "{want} in {rules:?}");
    }
    // Questa's file and line come from the next line
    let questa = r["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["line"] == 61)
        .unwrap();
    assert!(questa["file"].as_str().unwrap().ends_with("fifo_sva.sv"));
}

#[test]
fn recorded_simulations_of_a_failing_bench() {
    let r = digest_log("tests/recorded/verilator-sim-tb_fail.log", Some(134));
    expect_fail(&r);
    let f = find(&r, "ASSERT");
    assert_eq!(f["line"], 14);
    assert!(f["message"].as_str().unwrap().contains("a_never_three"));
    let r = digest_log("tests/recorded/iverilog-sim-tb_iverilog.log", Some(1));
    assert_eq!(find(&r, "ERROR")["line"], 5);
    assert_eq!(find(&r, "FATAL")["line"], 7);
    assert_eq!(r["sim"]["other_errors"], 2);
    let r = digest_log("tests/recorded/verilator-sim-tb_pass.log", Some(0));
    assert_eq!(r["status"], "pass", "{r}");
}

#[test]
fn the_summary_is_at_most_forty_lines_however_many_findings() {
    let dir = tempfile::tempdir().unwrap();
    let mut log = String::new();
    for i in 1..=500 {
        log.push_str(&format!(
            "src/big.sv:{i}:3-8: some rule fired [rule-{}]\n",
            i % 7
        ));
    }
    let p = dir.path().join("big.log");
    std::fs::write(&p, log).unwrap();
    let r = call(
        "digest",
        json!({ "kind": "log", "exit_code": 1, "paths": [p.to_string_lossy()] }),
    );
    assert!(summary_lines(&r) <= 40, "{} lines", summary_lines(&r));
    assert!(r["summary"].as_str().unwrap().contains("more finding"));
    assert_eq!(r["total_findings"], 501);
    assert!(r["findings"].as_array().unwrap().len() <= 200);
}

#[test]
fn briefs_estimate_only_from_what_they_state() {
    let dir = tempfile::tempdir().unwrap();
    let brief = |text: &str| {
        let p = dir.path().join("b.md");
        std::fs::write(&p, text).unwrap();
        call(
            "digest",
            json!({ "kind": "brief", "exit_code": 0, "paths": [p.to_string_lossy()] }),
        )
    };
    let full = "# Launch brief\nsmoke_seconds: 60\nsmoke_cycles: 10000\nlong_cycles: 10000000\ntests: 20\nseeds: 5\nparallel_jobs: 10\nsmoke_disk_mb: 50\n\n## Gates\n- lint: passed\n- cdc: not_applicable (one clock)\n- formal: skipped (no formal command configured)\n- sta: advisory\n";
    let r = brief(full);
    // 60 s / 10k cycles * 10M cycles = 60,000 s a run; x 100 runs / 10 jobs = 600,000 s = 166.7 h
    let hours = r["estimate"]["hours"].as_f64().unwrap();
    assert!((hours - 166.667).abs() < 0.01, "{hours}");
    let disk = r["estimate"]["disk_gb"].as_f64().unwrap();
    // 50 MB x 1000 (cycle ratio) x 100 runs, in GB
    assert!(
        (disk - 50.0 * 1000.0 * 100.0 / 1024.0).abs() < 0.01,
        "{disk}"
    );
    let basis = r["estimate"]["basis"].as_str().unwrap();
    assert!(
        basis.contains("60 s for 10000 cycles") && basis.contains("100 runs"),
        "{basis}"
    );
    assert_eq!(r["status"], "pass");
    assert_eq!(
        find(&r, "gate_skipped")["severity"],
        "warning",
        "a skip never looks like a pass"
    );
    assert!(r["summary"].as_str().unwrap().contains("1 skipped"));

    let r = brief("# Launch brief\nsmoke_seconds: 60\n\n## Gates\n- lint: passed\n");
    assert!(r["estimate"]["hours"].is_null(), "no number is invented");
    assert!(r["estimate"]["basis"]
        .as_str()
        .unwrap()
        .contains("does not give"));

    let r = brief("# Launch brief\n\n## Gates\n- lint: pasesd\n");
    expect_fail(&r);
    assert!(finding_rules(&r).contains(&"gate_status_unknown".to_string()));
    expect_fail(&brief("# Launch brief\nsmoke_seconds: 1\n"));
    expect_fail(&brief(
        "# Launch brief\n\n## Gates\n- lint: failed (3 findings)\n",
    ));
    // a missing file fails, and a non-zero exit fails a clean brief
    let r = call(
        "digest",
        json!({ "kind": "brief", "exit_code": 0, "paths": ["/nonexistent.md"] }),
    );
    expect_fail(&r);
    let p = dir.path().join("ok.md");
    std::fs::write(&p, "# b\n\n## Gates\n- lint: passed\n").unwrap();
    let r = call(
        "digest",
        json!({ "kind": "brief", "exit_code": 1, "paths": [p.to_string_lossy()] }),
    );
    expect_fail(&r);
}

#[test]
fn evidence_lists_skips_and_failures_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for (name, status) in [
        ("lint", "passed"),
        ("formal", "skipped"),
        ("cdc", "not_applicable"),
        ("synth", "missing_tool"),
        ("x", "weird"),
    ] {
        let p = dir.path().join(format!("{name}.json"));
        std::fs::write(
            &p,
            json!({ "check": name, "status": status, "detail": "d" }).to_string(),
        )
        .unwrap();
        paths.push(p.to_string_lossy().to_string());
    }
    let r = call(
        "digest",
        json!({ "kind": "evidence", "exit_code": 0, "paths": paths }),
    );
    expect_fail(&r); // a missing tool and an unknown status are errors
    assert_eq!(find(&r, "skipped")["severity"], "warning");
    assert_eq!(find(&r, "not_applicable")["severity"], "info");
    assert_eq!(find(&r, "missing_tool")["severity"], "error");
    assert!(r["summary"].as_str().unwrap().contains("1 skipped"));
    let ok = call(
        "digest",
        json!({ "kind": "evidence", "exit_code": 0, "paths": [&paths[0], &paths[1], &paths[2]] }),
    );
    assert_eq!(ok["status"], "pass", "{ok}");
    let missing = call(
        "digest",
        json!({ "kind": "evidence", "exit_code": 0, "paths": ["/nonexistent.json"] }),
    );
    expect_fail(&missing);
}

#[test]
fn an_unknown_digest_kind_is_unsupported() {
    let r = call("digest", json!({ "kind": "waves" }));
    assert_eq!(r["unsupported"], true);
}
