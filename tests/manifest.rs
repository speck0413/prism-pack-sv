//! `describe` and the pack folder: every file the manifest names exists, every flow loads, every
//! tool a flow calls is known, every prompt follows the rules, and the copies stay in step.

mod common;
use common::*;
use serde_json::json;
use std::collections::BTreeSet;

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn toml_of(rel: &str) -> toml::Table {
    read(rel).parse().unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn flow_ids() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(repo().join("workflows"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn describe_returns_the_manifest() {
    let d = call("describe", json!({}));
    assert_eq!(d["id"], "sv");
    assert_eq!(d["version"], "0.1.0");
    assert_eq!(d["protocol_min"], 1);
    assert_eq!(d["protocol_max"], 1);
    assert!(d["summary"].as_str().unwrap().len() > 20);
    assert!(
        d.get("native").is_none() && d.get("timeout_secs").is_none(),
        "transport keys stay out"
    );
    assert_eq!(d["experts"].as_array().unwrap().len(), 11);
    assert_eq!(d["flows"].as_array().unwrap().len(), 9);
    assert_eq!(d["layers"]["Design"].as_array().unwrap().len(), 5);
    assert!(d["gate_lint"]["patterns"].as_array().unwrap().len() >= 10);
    assert!(d["questions"].as_array().unwrap().len() >= 12);
    assert!(d["evidence"]["sv-block.lint"]["files"].is_array());
    // the SDK's own types read it
    let typed: prism_pack_sdk::Describe = serde_json::from_value(d).unwrap();
    assert_eq!(typed.id, "sv");
}

#[test]
fn the_pack_toml_has_what_prism_discovery_reads() {
    let t = toml_of("pack.toml");
    assert_eq!(t["id"].as_str(), Some("sv"));
    assert_eq!(t["version"].as_str(), Some("0.1.0"));
    assert_eq!(t["native"].as_str(), Some("libsv_pack.so"));
    assert!(t["timeout_secs"].as_integer().unwrap() > 0);
    assert_eq!(
        env!("CARGO_PKG_VERSION"),
        "0.1.0",
        "Cargo.toml and pack.toml agree"
    );
}

#[test]
fn every_file_the_manifest_names_exists() {
    let d = call("describe", json!({}));
    for e in d["experts"].as_array().unwrap() {
        for a in e["agents"].as_array().unwrap() {
            assert!(
                repo().join("agents").join(a.as_str().unwrap()).is_file(),
                "agent {a}"
            );
        }
        for s in e["skills"].as_array().unwrap() {
            assert!(
                repo().join("skills").join(s.as_str().unwrap()).is_file(),
                "skill {s}"
            );
        }
        for (_, choices) in e
            .get("skill_choices")
            .and_then(|c| c.as_object())
            .into_iter()
            .flatten()
        {
            for (_, f) in choices.as_object().unwrap() {
                assert!(
                    repo().join("skills").join(f.as_str().unwrap()).is_file(),
                    "skill choice {f}"
                );
            }
        }
        assert!(["fast", "planning", "high_stakes"].contains(&e["tier"].as_str().unwrap()));
    }
    for f in d["flows"].as_array().unwrap() {
        assert!(repo()
            .join(f["folder"].as_str().unwrap())
            .join("workflow.toml")
            .is_file());
    }
    for k in ["fragments", "interview"] {
        for f in d["planner"][k].as_array().unwrap() {
            assert!(repo().join(f.as_str().unwrap()).is_file(), "{f}");
        }
    }
    assert_eq!(
        d["flows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["default"] == true)
            .count(),
        1
    );
}

#[test]
fn every_expert_in_a_flow_is_in_the_manifest_and_names_a_tier() {
    let d = call("describe", json!({}));
    let known: BTreeSet<String> = d["experts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect();
    for id in flow_ids() {
        let t = toml_of(&format!("workflows/{id}/workflow.toml"));
        let states = t["state_machines"]["implementation"]["states"]
            .as_array()
            .unwrap();
        for s in states {
            if let Some(x) = s.get("expert").and_then(|v| v.as_str()) {
                assert!(known.contains(x), "{id}: expert {x}");
            }
        }
    }
    // the tiers are the owner's: Haiku for one clock, Sonnet for several
    let tier = |id: &str| {
        d["experts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap()["tier"]
            .clone()
    };
    assert_eq!(tier("sv.rtl_author"), "fast");
    assert_eq!(tier("sv.rtl_author_mc"), "planning");
}

#[test]
fn every_flow_is_a_valid_machine() {
    assert_eq!(flow_ids().len(), 9);
    for id in flow_ids() {
        let t = toml_of(&format!("workflows/{id}/workflow.toml"));
        assert_eq!(t["id"].as_str(), Some(id.as_str()));
        for k in ["name", "description", "best_for"] {
            assert!(
                !t[k].as_str().unwrap().contains('\n'),
                "{id}.{k} is one line"
            );
        }
        let states = t["state_machines"]["implementation"]["states"]
            .as_array()
            .unwrap();
        let ids: BTreeSet<&str> = states.iter().map(|s| s["id"].as_str().unwrap()).collect();
        assert_eq!(ids.len(), states.len(), "{id}: state ids are unique");
        for s in states {
            if let Some(f) = s.get("on_fail").and_then(|v| v.as_str()) {
                assert!(ids.contains(f), "{id}: on_fail `{f}` is a state");
            }
            let kind = s.get("kind").and_then(|k| k.as_str()).unwrap_or("agent");
            if kind == "commands" {
                assert!(
                    s.get("on_fail").is_some(),
                    "{id}.{}: a commands step names its on_fail",
                    s["id"]
                );
                assert!(
                    s.get("timeout_secs").is_some(),
                    "{id}.{}: a timeout",
                    s["id"]
                );
            }
            if let Some(a) = s.get("agent_spec").and_then(|v| v.as_str()) {
                let name = a.rsplit('/').next().unwrap();
                assert!(repo().join("agents").join(name).is_file(), "{id}: {a}");
                assert_eq!(
                    read(&format!("agents/{name}")),
                    read(&format!("workflows/{id}/agents/{name}")),
                    "{id}/{name}: run scripts/sync-agents.sh"
                );
            }
        }
        // every {{name}} has a parameter with a default
        let text = read(&format!("workflows/{id}/workflow.toml"));
        let params: BTreeSet<&str> = t
            .get("parameters")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        for cap in text.split("{{").skip(1) {
            let name = cap.split("}}").next().unwrap().trim();
            assert!(
                params.contains(name),
                "{id}: {{{{{name}}}}} has no [[parameters]] entry"
            );
        }
        for p in t
            .get("parameters")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
        {
            assert!(
                p.get("default").is_some(),
                "{id}: parameter {} has a default",
                p["name"]
            );
        }
    }
}

#[test]
fn bugfix_is_the_only_failing_test_first_flow_and_regression_variants_pair() {
    let bug = read("workflows/sv-bugfix/workflow.toml");
    assert!(bug.contains("required_failing_commands"));
    let block = toml_of("workflows/sv-block/workflow.toml");
    let first = &block["state_machines"]["implementation"]["states"][0];
    assert_eq!(
        first["expert"].as_str(),
        Some("sv.verif_author"),
        "the bench comes first, by someone else"
    );
    assert!(
        first.get("required_failing_commands").is_some(),
        "the bench must fail on the stub"
    );
    let reg = read("workflows/sv-regression/workflow.toml");
    let man = read("workflows/sv-regression-manual/workflow.toml");
    assert!(reg.contains("long_run") && !reg.contains("results_in"));
    assert!(man.contains("results_in") && !man.contains("id = \"long_run\""));
}

#[test]
fn every_pack_tool_a_flow_calls_is_known() {
    let known: BTreeSet<&str> = sv_pack::tools::TOOLS.iter().map(|(n, _)| *n).collect();
    let mut seen = BTreeSet::new();
    let mut files: Vec<String> = flow_ids()
        .iter()
        .map(|i| format!("workflows/{i}/workflow.toml"))
        .collect();
    files.push("pack.toml".into());
    for f in files {
        for part in read(&f).split("prism pack run sv ").skip(1) {
            let tool: String = part
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            assert!(
                known.contains(tool.as_str()),
                "{f}: unknown pack tool `{tool}`"
            );
            seen.insert(tool);
        }
    }
    assert!(seen.len() >= 15, "{seen:?}");
}

#[test]
fn every_tool_answers_and_the_unbuilt_ones_fail_closed() {
    let p = Project::new();
    for (name, built) in sv_pack::tools::TOOLS {
        let r = p.run(name, &[], "rtl/b/**");
        if *name == "wave-slice" {
            assert_eq!(r["unsupported"], true, "wave-slice is honestly unsupported");
            continue;
        }
        assert!(r.get("exit_code").is_some(), "{name}: {r}");
        if !built {
            assert_eq!(exit_code(&r), 2, "{name} stays closed");
            assert!(r["stderr"].as_str().unwrap().contains("not built"));
        }
    }
    let r = p.run("no-such-tool", &[], "");
    assert_ne!(exit_code(&r), 0);
}

#[test]
fn agent_files_follow_the_prompt_rules() {
    let mut agents: Vec<_> = std::fs::read_dir(repo().join("agents"))
        .unwrap()
        .flatten()
        .collect();
    agents.sort_by_key(|e| e.file_name());
    assert_eq!(agents.len(), 18);
    for e in agents {
        let name = e.file_name().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(e.path()).unwrap();
        let lines = text.lines().count();
        assert!(lines <= 25, "{name}: {lines} lines (limit 25)");
        let last = text.trim_end().lines().last().unwrap();
        assert!(
            last.contains("{\"signal\""),
            "{name}: the signal contract is the last line"
        );
        assert!(text.contains("How your output is used:"), "{name}");
        assert!(
            text.lines().any(|l| l.starts_with("Never:")),
            "{name}: a Never section"
        );
        // single path: no "if the project uses X, else Y"
        let lower = text.to_lowercase();
        assert!(
            !lower.contains("if the project uses") && !lower.contains("depending on the"),
            "{name}: one path"
        );
        // no simulator, linter or vendor tool names: the user's commands live in the flow
        for tool in [
            "verible",
            "slang",
            "verilator",
            "yosys",
            "spyglass",
            "vcs",
            "xrun",
            "questa",
            "jaspergold",
        ] {
            assert!(!lower.contains(tool), "{name} names the tool `{tool}`");
        }
    }
}

#[test]
fn skills_and_prompts_have_no_tool_names_either_and_stay_short() {
    for dir in ["skills", "prompts"] {
        for e in std::fs::read_dir(repo().join(dir)).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(e.path()).unwrap();
            assert!(text.lines().count() <= 30, "{name}");
            if dir == "skills" {
                let lower = text.to_lowercase();
                for tool in ["verible", "slang", "yosys", "spyglass"] {
                    assert!(!lower.contains(tool), "{name} names `{tool}`");
                }
            }
        }
    }
}

#[test]
fn the_gate_lint_patterns_in_the_manifest_equal_the_ones_the_tool_enforces() {
    let d = call("describe", json!({}));
    let mut from_manifest: Vec<String> = d["gate_lint"]["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let mut from_tool: Vec<String> = sv_pack::tools::FORBIDDEN_PATTERNS
        .iter()
        .map(|s| s.to_string())
        .collect();
    from_manifest.sort();
    from_tool.sort();
    assert_eq!(from_manifest, from_tool);
}

#[test]
fn the_bundled_tool_pins_in_the_script_match_the_manifest_and_licences() {
    let script = read("scripts/fetch-tools.sh");
    let d = call("describe", json!({}));
    for t in d["bundled_tools"].as_array().unwrap() {
        let version = t["version"].as_str().unwrap();
        assert!(
            script.contains(version),
            "{version} is pinned in fetch-tools.sh"
        );
        assert!(
            read("THIRD_PARTY_LICENSES").contains(version),
            "{version} has a licence notice"
        );
    }
    for sha in script.lines().filter(|l| l.contains("_SHA256=")) {
        let v = sha.split('"').nth(1).unwrap();
        assert_eq!(v.len(), 64, "{sha}");
        assert!(v.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
