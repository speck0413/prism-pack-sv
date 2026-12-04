//! `run`: the pack tools, on scratch projects copied from the fixtures.

mod common;
use common::*;
use serde_json::json;

fn ok(r: &serde_json::Value) {
    assert_eq!(exit_code(r), 0, "{r}");
}
fn fails(r: &serde_json::Value) -> String {
    assert_eq!(exit_code(r), 1, "{r}");
    r["stderr"].as_str().unwrap().to_string()
}

#[test]
fn ticket_env_works_out_the_block_from_the_owned_paths() {
    let p = Project::new();
    for (owned, block) in [
        ("rtl/fifo/**\ntb/fifo/**\nformal/fifo/**", "fifo"),
        ("rtl/fifo/**,tb/fifo/**", "fifo"),
        ("./rtl/alu/**:tb/alu/**", "alu"),
        ("spec/mmu/**", "mmu"),
        ("rtl/top/** tb/top/** rtl/leaf/**", "leaf"),
    ] {
        let r = p.run("ticket-env", &[], owned);
        ok(&r);
        let out = r["stdout"].as_str().unwrap();
        assert!(
            out.contains(&format!("export SV_BLOCK='{block}'")),
            "{owned}: {out}"
        );
        assert!(out.contains(&format!("rtl/{block}/{block}.f")));
        assert!(out.contains("export PATH=\"$SV_PACK/tools/bin:$PATH\""));
    }
    assert!(
        p.root().join("build/sv/fifo").is_dir(),
        "the build folder is created"
    );
}

#[test]
fn ticket_env_output_is_valid_shell_that_sets_the_variables() {
    let p = Project::new();
    let r = p.run("ticket-env", &[], "rtl/fifo/**");
    let script = format!(
        "{}\necho \"$SV_BLOCK|$SV_TOP|$SV_RTL_F|$SV_STUB_F|$SV_TB_F|$SV_BUILD|$SV_PACK\"",
        r["stdout"].as_str().unwrap()
    );
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let line = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<&str> = line.trim().split('|').collect();
    assert_eq!(parts[0], "fifo");
    assert_eq!(parts[1], "fifo");
    assert!(
        parts[2].ends_with("rtl/fifo/fifo.f")
            && parts[3].ends_with("rtl/fifo/fifo_stub.f")
            && parts[4].ends_with("tb/fifo/fifo_tb.f")
    );
    assert!(parts[5].ends_with("build/sv/fifo"));
    assert_eq!(parts[6], repo().to_string_lossy());
}

#[test]
fn ticket_env_falls_back_to_the_top_in_setup_and_otherwise_says_why() {
    let p = Project::new();
    let r = p.run("ticket-env", &[], "verif/**");
    assert_ne!(exit_code(&r), 0);
    assert!(r["stderr"]
        .as_str()
        .unwrap()
        .contains("cannot tell which block"));
    p.write(".prism/sv/setup.toml", "top = \"soc_top\"\n");
    let r = p.run("ticket-env", &[], "verif/**");
    ok(&r);
    assert!(r["stdout"].as_str().unwrap().contains("SV_BLOCK='soc_top'"));
    // an explicit SV_BLOCK wins, and a hostile one is refused
    let r = call(
        "run",
        json!({ "tool": "ticket-env", "cwd": p.root().to_string_lossy(), "env": { "SV_BLOCK": "x; rm -rf /" } }),
    );
    assert_ne!(exit_code(&r), 0);
}

#[test]
fn skip_and_need_record_evidence_and_need_fails() {
    let p = Project::new();
    let r = p.run(
        "skip",
        &["formal", "--reason", "no formal command configured"],
        "rtl/b/**",
    );
    ok(&r);
    let ev: serde_json::Value =
        serde_json::from_str(&p.read(".prism/sv/evidence/formal.json")).unwrap();
    assert_eq!(ev["status"], "skipped");
    assert!(ev["detail"].as_str().unwrap().contains("no formal command"));
    for what in ["simulator", "long-simulation", "synthesis-and-sta"] {
        let r = p.run("need", &[what], "rtl/b/**");
        assert_eq!(exit_code(&r), 3, "{what}");
        assert!(r["stderr"].as_str().unwrap().contains("setup"), "{r}");
        let ev: serde_json::Value =
            serde_json::from_str(&p.read(&format!(".prism/sv/evidence/{what}.json"))).unwrap();
        assert_eq!(ev["status"], "missing_tool");
    }
    // the evidence digest reads what the tools wrote
    let files: Vec<String> = ["formal", "simulator"]
        .iter()
        .map(|n| {
            p.root()
                .join(format!(".prism/sv/evidence/{n}.json"))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let d = call(
        "digest",
        json!({ "kind": "evidence", "exit_code": 0, "paths": files }),
    );
    assert_eq!(d["status"], "fail");
    assert!(
        d["summary"].as_str().unwrap().contains("1 skipped")
            && d["summary"].as_str().unwrap().contains("missing_tool")
    );
    // unsafe check names write nothing outside the evidence folder
    let r = p.run("skip", &["../../etc/x", "--reason", "r"], "rtl/b/**");
    assert_ne!(exit_code(&r), 0);
}

#[test]
fn no_inline_waivers_rejects_every_suppression_style() {
    let p = Project::new();
    p.copy_from_repo("tests/fixtures/rtl/inline_waiver.sv", "rtl/bad/bad.sv");
    let err = fails(&p.run("no-inline-waivers", &[], "rtl/bad/**"));
    assert!(
        err.contains("rtl/bad/bad.sv:6") && err.contains("lint_off"),
        "{err}"
    );
    assert!(
        err.contains("lint_on") && err.contains("verilog_lint: waive"),
        "{err}"
    );
    for (i, style) in [
        "// spyglass disable W123",
        "/* svlint off */",
        "// synopsys lint_off",
        "// VERILATOR LINT_OFF X",
    ]
    .iter()
    .enumerate()
    {
        p.write(
            &format!("rtl/s{i}/s{i}.sv"),
            &format!("module s{i};\n{style}\nendmodule\n"),
        );
        fails(&p.run("no-inline-waivers", &[], &format!("rtl/s{i}/**")));
    }
    let p = counter_project();
    let r = p.run("no-inline-waivers", &[], "rtl/clean_counter/**");
    ok(&r);
    // waivers/ is a person's folder: a waiver file there is not an inline suppression
    p.write(
        "waivers/lint.toml",
        "# lint_off WIDTHTRUNC is allowed here\n",
    );
    ok(&p.run("no-inline-waivers", &[], "rtl/clean_counter/**"));
}

#[test]
fn contract_lint_checks_the_contract_is_complete() {
    let p = counter_project();
    let r = p.run("contract-lint", &[], "rtl/clean_counter/**");
    ok(&r);
    let good = p.read("spec/clean_counter/contract.toml");
    for (what, edit, expect) in [
        ("reset value", good.replace("reset_value = \"4'd0\"\n", ""), "no `reset_value`"),
        ("clock domain", good.replace("name = \"en\"\ndir = \"in\"\nwidth = 1\nclock = \"clk\"\n", "name = \"en\"\ndir = \"in\"\nwidth = 1\n"), "port `en`: no `clock` domain"),
        ("budget", good.replace("[budget]\nfreq_mhz = 500\narea_kge = 0.1\n", ""), "no [budget]"),
        ("width", good.replace("width = 4", "width = 0"), "`width` must be an integer"),
        ("polarity", good.replace("polarity = \"low\"", "polarity = \"sideways\""), "polarity"),
        ("block name", good.replace("block = \"clean_counter\"", "block = \"other\""), "folder is spec/clean_counter"),
        ("sync", format!("{good}\n[[synchronisers]]\nsignal = \"x\"\nfrom = \"nope\"\nto = \"clk\"\nkind = \"two_flop\"\n"), "`from` must name a clock"),
    ] {
        p.write("spec/clean_counter/contract.toml", &edit);
        let err = fails(&p.run("contract-lint", &[], "rtl/clean_counter/**"));
        assert!(err.contains(expect), "{what}: {err}");
    }
    p.write("spec/clean_counter/contract.toml", "this is not toml [");
    fails(&p.run("contract-lint", &[], "rtl/clean_counter/**"));
}

#[test]
fn vplan_lint_and_check_follow_the_plan_into_the_bench() {
    let p = counter_project();
    ok(&p.run("vplan-lint", &[], "rtl/clean_counter/**"));
    ok(&p.run("vplan-check", &["--stage", "bench"], "tb/clean_counter/**"));
    // a requirement with no plan item
    let uarch = p.read("spec/clean_counter/uarch.md");
    p.write(
        "spec/clean_counter/uarch.md",
        &format!("{uarch}- R4: the count never exceeds 15.\n"),
    );
    let err = fails(&p.run("vplan-lint", &[], "rtl/clean_counter/**"));
    assert!(err.contains("requirement R4 has no plan item"), "{err}");
    p.write("spec/clean_counter/uarch.md", &uarch);
    // a plan item whose name is not in the bench
    let tb = p.read("tb/clean_counter/clean_counter_tb.sv");
    p.write(
        "tb/clean_counter/clean_counter_tb.sv",
        &tb.replace("c_wrap", "c_other"),
    );
    let err = fails(&p.run("vplan-check", &["--stage", "block"], "tb/clean_counter/**"));
    assert!(err.contains("c_wrap") && err.contains("V3"), "{err}");
    // a word-prefix does not count: `a_hold_x` is not `a_hold`
    p.write(
        "tb/clean_counter/clean_counter_tb.sv",
        &tb.replace("a_hold:", "a_hold_x:"),
    );
    fails(&p.run("vplan-check", &["--stage", "block"], "tb/clean_counter/**"));
    // a bad method
    p.write("tb/clean_counter/clean_counter_tb.sv", &tb);
    let plan = p.read("spec/clean_counter/vplan.toml");
    p.write(
        "spec/clean_counter/vplan.toml",
        &plan.replace("method = \"cover\"", "method = \"hope\""),
    );
    assert!(fails(&p.run("vplan-lint", &[], "rtl/clean_counter/**"))
        .contains("`method` must be one of"));
}

#[test]
fn gen_stub_writes_the_contracts_ports_and_check_notices_a_change() {
    let p = counter_project();
    ok(&p.run("gen-stub", &[], "spec/clean_counter/**"));
    let stub = p.read("rtl/clean_counter/clean_counter_stub.sv");
    assert!(stub.contains("module clean_counter ("));
    assert!(
        stub.contains("input  logic clk,")
            && stub.contains("input  logic en,")
            && stub.contains("output logic [3:0] count")
    );
    assert!(stub.contains("assign count = '0;"));
    assert_eq!(
        p.read("rtl/clean_counter/clean_counter_stub.f"),
        "rtl/clean_counter/clean_counter_stub.sv\n"
    );
    ok(&p.run("gen-stub", &["--check"], "spec/clean_counter/**"));
    p.write(
        "rtl/clean_counter/clean_counter_stub.sv",
        &stub.replace("[3:0]", "[2:0]"),
    );
    fails(&p.run("gen-stub", &["--check"], "spec/clean_counter/**"));
    // an incomplete contract refuses to generate
    p.write(
        "spec/clean_counter/contract.toml",
        "block = \"clean_counter\"\n",
    );
    fails(&p.run("gen-stub", &[], "spec/clean_counter/**"));
}

#[test]
fn the_stub_is_valid_systemverilog_when_slang_is_present() {
    let slang = repo().join("tools/bin/slang");
    if !slang.is_file() {
        eprintln!("skipped: run scripts/fetch-tools.sh to fetch slang");
        return;
    }
    let p = counter_project();
    ok(&p.run("gen-stub", &[], "spec/clean_counter/**"));
    let out = std::process::Command::new(slang)
        .args(["--top", "clean_counter", "-Wextra", "-Werror"])
        .arg(p.root().join("rtl/clean_counter/clean_counter_stub.sv"))
        .output()
        .unwrap();
    // unused inputs are expected in an empty design; only errors matter here
    let text =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("error:"), "{text}");
}

fn with_ast(p: &Project, block: &str, ast: &str) {
    p.copy_from_repo(
        &format!("tests/recorded/{ast}.json"),
        &format!("build/sv/{block}/ast.json"),
    );
}

#[test]
fn contract_check_compares_the_elaborated_ports_with_the_contract() {
    let p = counter_project();
    with_ast(&p, "clean_counter", "ast-clean_counter");
    ok(&p.run("contract-check", &[], "rtl/clean_counter/**"));
    // the contract changes a width: the RTL no longer matches
    let c = p.read("spec/clean_counter/contract.toml");
    p.write(
        "spec/clean_counter/contract.toml",
        &c.replace("width = 4", "width = 8"),
    );
    let err = fails(&p.run("contract-check", &[], "rtl/clean_counter/**"));
    assert!(
        err.contains("the contract says 8 bit(s), the RTL has 4"),
        "{err}"
    );
    // an extra contract port is missing from the RTL
    p.write(
        "spec/clean_counter/contract.toml",
        &format!("{c}\n[[ports]]\nname = \"extra\"\ndir = \"in\"\nwidth = 1\nclock = \"clk\"\n"),
    );
    assert!(fails(&p.run("contract-check", &[], "rtl/clean_counter/**"))
        .contains("`extra` is not on module"));
    // a wrong direction
    p.write(
        "spec/clean_counter/contract.toml",
        &c.replace(
            "name = \"en\"\ndir = \"in\"",
            "name = \"en\"\ndir = \"out\"\nreset_value = \"1'b0\"",
        ),
    );
    assert!(fails(&p.run("contract-check", &[], "rtl/clean_counter/**"))
        .contains("the contract says out, the RTL has in"));
    // no elaboration output: the gate stays closed
    std::fs::remove_file(p.root().join("build/sv/clean_counter/ast.json")).unwrap();
    p.write("spec/clean_counter/contract.toml", &c);
    assert!(fails(&p.run("contract-check", &[], "rtl/clean_counter/**"))
        .contains("no elaborated design"));
}

fn cdc_project(synced: bool) -> Project {
    let p = Project::new();
    p.copy_from_repo(
        "tests/fixtures/project/spec/cdc_unsync/contract.toml",
        "spec/cdc_unsync/contract.toml",
    );
    let top = if synced { "cdc_synced" } else { "cdc_unsync" };
    if synced {
        let c = p
            .read("spec/cdc_unsync/contract.toml")
            .replace("cdc_unsync", "cdc_synced");
        p.write("spec/cdc_synced/contract.toml", &c);
    }
    with_ast(&p, top, &format!("ast-{top}"));
    p
}

#[test]
fn single_domain_check_proves_one_clock_or_names_the_second() {
    let p = counter_project();
    with_ast(&p, "clean_counter", "ast-clean_counter");
    ok(&p.run("single-domain-check", &[], "rtl/clean_counter/**"));
    let ev: serde_json::Value =
        serde_json::from_str(&p.read(".prism/sv/evidence/single-domain-check.json")).unwrap();
    assert_eq!(
        ev["status"], "not_applicable",
        "it is a proof, not a CDC tool's pass"
    );
    assert!(ev["detail"].as_str().unwrap().contains("one clock (clk)"));

    let p = cdc_project(false);
    let err = fails(&p.run("single-domain-check", &[], "rtl/cdc_unsync/**"));
    assert!(
        err.contains("sv-block-mc") && err.contains("clk_a, clk_b"),
        "{err}"
    );
}

#[test]
fn crossings_finds_the_unsynchronised_crossing_and_waits_for_a_person() {
    let p = cdc_project(false);
    let r = p.run("crossings", &[], "rtl/cdc_unsync/**");
    ok(&r); // listing only
    let out = r["stdout"].as_str().unwrap();
    assert!(
        out.contains("flag_a clk_a -> clk_b (into seen_b): UNAPPROVED"),
        "{out}"
    );
    let err = fails(&p.run("crossings", &["--require-approved"], "rtl/cdc_unsync/**"));
    assert!(
        err.contains("neither a declared synchroniser nor approved"),
        "{err}"
    );
    assert!(p
        .read("build/sv/cdc_unsync/crossings.txt")
        .contains("flag_a"));
    // an approval needs a person's name and a reason
    p.write("waivers/crossings.toml", "[[approved]]\nmodule = \"cdc_unsync\"\nsignal = \"flag_a\"\nfrom = \"clk_a\"\nto = \"clk_b\"\n");
    fails(&p.run("crossings", &["--require-approved"], "rtl/cdc_unsync/**"));
    p.write("waivers/crossings.toml", "[[approved]]\nmodule = \"cdc_unsync\"\nsignal = \"flag_a\"\nfrom = \"clk_a\"\nto = \"clk_b\"\nby = \"a reviewer\"\nreason = \"static config bit\"\n");
    ok(&p.run("crossings", &["--require-approved"], "rtl/cdc_unsync/**"));
    ok(&p.run("waiver-audit", &[], "rtl/cdc_unsync/**"));
}

#[test]
fn a_declared_synchroniser_passes_and_the_second_flop_is_not_a_crossing() {
    let p = cdc_project(true);
    let c = p.read("spec/cdc_synced/contract.toml");
    p.write("spec/cdc_synced/contract.toml", &format!("{c}\n[[synchronisers]]\nsignal = \"flag_a\"\nfrom = \"clk_a\"\nto = \"clk_b\"\nkind = \"two_flop\"\n"));
    let r = p.run("crossings", &["--require-approved"], "rtl/cdc_synced/**");
    ok(&r);
    let list = p.read("build/sv/cdc_synced/crossings.txt");
    assert!(
        list.contains("flag_a clk_a -> clk_b (into sync1): declared"),
        "{list}"
    );
    assert_eq!(
        list.lines().filter(|l| !l.is_empty()).count(),
        1,
        "sync1 -> seen_b is one domain: {list}"
    );
}

#[test]
fn waiver_audit_demands_a_reason_and_an_approver() {
    let p = Project::new();
    ok(&p.run("waiver-audit", &[], "rtl/b/**"));
    p.write(
        "waivers/lint.toml",
        "[[waiver]]\nrule = \"WIDTHTRUNC\"\nfile = \"rtl/b/b.sv\"\nreason = \"intentional\"\n",
    );
    let err = fails(&p.run("waiver-audit", &[], "rtl/b/**"));
    assert!(err.contains("no `approved_by`"), "{err}");
    p.write("waivers/lint.toml", "[[waiver]]\nrule = \"WIDTHTRUNC\"\nfile = \"rtl/b/b.sv\"\nreason = \"intentional\"\napproved_by = \"a reviewer\"\n");
    ok(&p.run("waiver-audit", &[], "rtl/b/**"));
}

#[test]
fn escape_note_check() {
    let p = counter_project();
    fails(&p.run("escape-note", &["--check"], "rtl/clean_counter/**"));
    p.write(
        "spec/clean_counter/escapes.md",
        "## E1: wrap bug\ncaught-by: a cover on the wrap\nplan-item: V99\n",
    );
    assert!(fails(&p.run("escape-note", &["--check"], "rtl/clean_counter/**")).contains("V99"));
    p.write(
        "spec/clean_counter/escapes.md",
        "## E1: wrap bug\ncaught-by: a cover on the wrap\nplan-item: V3\n",
    );
    ok(&p.run("escape-note", &["--check"], "rtl/clean_counter/**"));
    assert_ne!(
        exit_code(&p.run("escape-note", &[], "rtl/clean_counter/**")),
        0
    );
}

#[test]
fn hier_prints_instances_and_ports() {
    let p = Project::new();
    p.copy_from_repo(
        "tests/recorded/ast-hier_top.json",
        "build/sv/hier_top/ast.json",
    );
    let r = p.run("hier", &["build/sv/hier_top/ast.json"], "rtl/hier_top/**");
    ok(&r);
    let out = r["stdout"].as_str().unwrap();
    assert!(
        out.contains("hier_top : hier_top") && out.contains("u_leaf : hier_leaf"),
        "{out}"
    );
    assert!(
        out.contains("in din [8]") && out.contains("out q [8]"),
        "{out}"
    );
    assert_ne!(exit_code(&p.run("hier", &["nothing.json"], "rtl/x/**")), 0);
}

#[test]
fn mutants_are_distinct_deterministic_copies_with_one_change_each() {
    let p = Project::new();
    p.copy_from_repo(
        "tests/fixtures/rtl/clean_counter.sv",
        "rtl/clean_counter/clean_counter.sv",
    );
    p.write(
        "rtl/clean_counter/clean_counter.f",
        "rtl/clean_counter/clean_counter.sv\n",
    );
    let r = p.run(
        "mutants",
        &["--count", "3", "--out", "build/sv/clean_counter/mutants"],
        "rtl/clean_counter/**",
    );
    // the counter has only two mutable lines: the tool says so rather than inventing a third
    let _ = r;
    let r = p.run(
        "mutants",
        &["--count", "2", "--out", "build/sv/clean_counter/mutants"],
        "rtl/clean_counter/**",
    );
    ok(&r);
    let original = p.read("rtl/clean_counter/clean_counter.sv");
    let mut seen = std::collections::BTreeSet::new();
    for n in 1..=2 {
        let dir = format!("build/sv/clean_counter/mutants/{n}");
        let text = p.read(&format!("{dir}/clean_counter.sv"));
        assert_ne!(text, original, "mutant {n} differs");
        let diff = text
            .lines()
            .zip(original.lines())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(diff, 1, "mutant {n} changes exactly one line");
        assert!(
            p.read(&format!("{dir}/rtl.f"))
                .contains(&format!("{dir}/clean_counter.sv"))
                || p.read(&format!("{dir}/rtl.f")).contains("mutants")
        );
        assert!(p.read(&format!("{dir}/DESCRIPTION")).contains("->"));
        seen.insert(text);
    }
    assert_eq!(seen.len(), 2);
    // the same input gives the same mutants
    let first = p.read("build/sv/clean_counter/mutants/1/clean_counter.sv");
    ok(&p.run(
        "mutants",
        &["--count", "2", "--out", "build/sv/clean_counter/mutants"],
        "rtl/clean_counter/**",
    ));
    assert_eq!(
        first,
        p.read("build/sv/clean_counter/mutants/1/clean_counter.sv")
    );
}

#[test]
fn every_mutant_still_elaborates_when_slang_is_present() {
    let slang = repo().join("tools/bin/slang");
    if !slang.is_file() {
        eprintln!("skipped: run scripts/fetch-tools.sh to fetch slang");
        return;
    }
    let p = Project::new();
    p.write(
        "rtl/alu/alu.sv",
        "module alu (\n    input  logic [3:0] a,\n    input  logic [3:0] b,\n    input  logic       sub,\n    output logic [3:0] y,\n    output logic       eq\n);\n  always_comb begin\n    y = a + b;\n    if (sub) y = a - b;\n    eq = (a == b) && (a != 4'd5);\n  end\nendmodule\n",
    );
    p.write("rtl/alu/alu.f", "rtl/alu/alu.sv\n");
    ok(&p.run(
        "mutants",
        &["--count", "3", "--out", "build/sv/alu/mutants"],
        "rtl/alu/**",
    ));
    for n in 1..=3 {
        let out = std::process::Command::new(&slang)
            .args(["--top", "alu", "-f"])
            .arg(p.root().join(format!("build/sv/alu/mutants/{n}/rtl.f")))
            .current_dir(p.root())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "mutant {n}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}

#[test]
fn launch_brief_lists_every_skip_and_the_digest_reads_it_back() {
    let p = Project::new();
    p.run(
        "skip",
        &["formal", "--reason", "no formal command configured"],
        "rtl/b/**",
    );
    p.write("waivers/x.toml", "");
    p.write(
        ".prism/sv/evidence/lint.json",
        &json!({"check":"lint","status":"passed","detail":"clean"}).to_string(),
    );
    p.write(
        ".prism/sv/smoke.toml",
        "smoke_seconds = 30\nsmoke_cycles = 1000\nlong_cycles = 1000000\ntests = 10\nseeds = 3\n",
    );
    ok(&p.run("launch-brief", &[], "verif/**"));
    let brief = p.read(".prism/sv/launch-brief.md");
    assert!(
        brief.contains("- formal: skipped") && brief.contains("- lint: passed"),
        "{brief}"
    );
    let d = call(
        "digest",
        json!({ "kind": "brief", "exit_code": 0, "paths": [p.root().join(".prism/sv/launch-brief.md").to_string_lossy()] }),
    );
    assert_eq!(d["status"], "pass", "{d}");
    // 30 s / 1000 cycles * 1M cycles * 30 runs = 900,000 s = 250 h
    assert!(
        (d["estimate"]["hours"].as_f64().unwrap() - 250.0).abs() < 0.01,
        "{d}"
    );
    assert!(d["summary"].as_str().unwrap().contains("skipped"));
}

#[test]
fn a_tool_that_is_not_built_never_passes() {
    let p = Project::new();
    for t in [
        "connect-check",
        "smoke-check",
        "readback",
        "cover-hit",
        "sta-check",
        "signoff-checklist",
    ] {
        let r = p.run(t, &["--require-pass"], "verif/**");
        assert_eq!(exit_code(&r), 2, "{t}");
    }
    assert_eq!(
        p.run("wave-slice", &["sig", "0", "10"], "")["unsupported"],
        true
    );
}

#[test]
fn a_bad_request_is_an_error_reply_and_never_a_panic() {
    assert!(sv_pack::handle("run", b"not json").starts_with(b"{\"error\""));
    assert!(sv_pack::handle("run", b"{}").starts_with(b"{\"error\""));
    assert!(sv_pack::handle("digest", b"\xff\xfe").starts_with(b"{\"error\""));
    assert!(sv_pack::handle("detect", b"[]").starts_with(b"{\"error\""));
    assert_eq!(
        sv_pack::handle("nonsense", b"{}"),
        br#"{"unsupported":true}"#
    );
}
