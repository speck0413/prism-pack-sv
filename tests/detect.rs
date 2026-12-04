//! `detect`: the RTL score of folders built to look like each case of the detection spec.

mod common;
use common::*;
use serde_json::json;

fn detect(p: &Project) -> serde_json::Value {
    call("detect", json!({ "root": p.root().to_string_lossy() }))
}

fn score(p: &Project) -> u64 {
    detect(p).get("score").and_then(|s| s.as_u64()).unwrap()
}

fn many(p: &Project, dir: &str, ext: &str, n: usize) {
    for i in 0..n {
        p.write(&format!("{dir}/f{i}.{ext}"), "module m; endmodule\n");
    }
}

fn asic_project() -> Project {
    let p = Project::new();
    many(&p, "rtl", "sv", 5);
    p.write("tb/fifo_tb.sv", "module t; endmodule\n");
    p.write("rtl/fifo.f", "rtl/f0.sv\n+incdir+rtl\n");
    p.write("syn/top.sdc", "create_clock\n");
    p.write("Makefile", "sim:\n\tvcs -sverilog -f rtl/fifo.f\n");
    p
}

#[test]
fn a_pure_asic_project_scores_high_with_reasons_and_globs() {
    let p = asic_project();
    let r = detect(&p);
    assert_eq!(r["score"], 100, "{r}");
    let reasons: Vec<String> = r["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    for id in ["R1", "R4", "R5a", "R5b", "R7"] {
        assert!(
            reasons.iter().any(|x| x.starts_with(id)),
            "{id} in {reasons:?}"
        );
    }
    let globs: Vec<&str> = r["globs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        globs.contains(&"rtl/**") && globs.contains(&"tb/**"),
        "{globs:?}"
    );
}

#[test]
fn cocotb_and_verilator_projects_are_recognised() {
    let p = Project::new();
    many(&p, "hdl", "v", 4);
    p.write("tb/test_x.py", "import cocotb\n");
    p.write("Makefile", "TOPLEVEL_LANG = verilog\n");
    p.write("requirements.txt", "cocotb\n");
    let r = detect(&p);
    assert!(r["score"].as_u64().unwrap() >= 60, "{r}");
    assert!(r["reasons"].to_string().contains("R9"));

    let p = Project::new();
    many(&p, "rtl", "sv", 3);
    p.write("sim/main.cpp", "int main(){}\n");
    p.write("Makefile", "all:\n\tverilator --cc rtl/f0.sv\n");
    assert!(score(&p) >= 60);
}

#[test]
fn vhdl_only_is_low_and_says_what_the_pack_targets() {
    let p = Project::new();
    many(&p, "src", "vhd", 6);
    let r = detect(&p);
    assert_eq!(r["subkind"], "vhdl");
    assert!(r["score"].as_u64().unwrap() < 60, "{r}");
}

#[test]
fn fpga_files_set_the_subkind_and_a_note() {
    let p = asic_project();
    p.write("top.xdc", "set_property\n");
    let r = detect(&p);
    assert_eq!(r["subkind"], "fpga");
    assert!(r["note"].as_str().unwrap().contains("ASIC"));
}

#[test]
fn software_projects_and_empty_folders_score_nothing() {
    let p = Project::new();
    assert_eq!(score(&p), 0, "empty");
    p.write("README.md", "docs\n");
    p.write("docs/spec.md", "docs\n");
    assert_eq!(score(&p), 0, "docs only");

    // a web app with two stray .v files stays below the pack's threshold
    let p = Project::new();
    p.write(
        "package.json",
        "{\"dependencies\":{\"react\":\"1\",\"vite\":\"1\"}}\n",
    );
    p.write("index.html", "<html></html>\n");
    for i in 0..4 {
        p.write(&format!("src/c{i}.tsx"), "export {}\n");
    }
    p.write("docs/a.v", "x\n");
    p.write("docs/b.v", "x\n");
    assert!(score(&p) < 20, "{}", score(&p));
}

#[test]
fn a_coq_project_does_not_count_as_verilog() {
    let p = Project::new();
    many(&p, "theories", "v", 10);
    p.write("_CoqProject", "-R theories T\n");
    assert!(score(&p) < 20, "{}", score(&p));
}

#[test]
fn vendored_ip_is_not_counted() {
    let p = Project::new();
    p.write("package.json", "{\"dependencies\":{\"react\":\"1\"}}\n");
    many(&p, "third_party/ip", "sv", 20);
    assert_eq!(score(&p), 0);
}

#[test]
fn the_score_is_deterministic_and_bounded() {
    let p = asic_project();
    let first = detect(&p);
    for _ in 0..3 {
        assert_eq!(detect(&p), first);
    }
    assert!(first["score"].as_u64().unwrap() <= 100);
}

#[test]
fn detect_needs_a_folder() {
    let r = call("detect", json!({}));
    assert!(r["error"].as_str().unwrap().contains("root"));
    let r = call("detect", json!({ "root": "/nonexistent/folder" }));
    assert!(r["error"].is_string());
}

#[test]
fn this_repositorys_own_fixtures_look_like_rtl() {
    let r = call(
        "detect",
        json!({ "root": repo().join("tests/fixtures").to_string_lossy() }),
    );
    assert!(r["score"].as_u64().unwrap() >= 40, "{r}");
}
