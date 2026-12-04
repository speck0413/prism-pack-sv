#![allow(dead_code)]
//! Helpers shared by the integration tests.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Call a message in-process (the same function the C export and the sidecar use).
pub fn call(message: &str, request: Value) -> Value {
    let out = sv_pack::handle(message, &serde_json::to_vec(&request).unwrap());
    serde_json::from_slice(&out).unwrap_or_else(|e| {
        panic!(
            "reply to {message} is not JSON ({e}): {}",
            String::from_utf8_lossy(&out)
        )
    })
}

/// Digest a log file of the repository (`rel` is relative to the repository).
pub fn digest_log(rel: &str, exit_code: Option<i32>) -> Value {
    let mut req = json!({ "kind": "log", "paths": [repo().join(rel).to_string_lossy()] });
    if let Some(c) = exit_code {
        req["exit_code"] = json!(c);
    }
    call("digest", req)
}

pub fn finding_rules(reply: &Value) -> Vec<String> {
    reply["findings"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|f| f["rule"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

pub fn find<'a>(reply: &'a Value, rule: &str) -> &'a Value {
    reply["findings"]
        .as_array()
        .and_then(|a| a.iter().find(|f| f["rule"] == rule))
        .unwrap_or_else(|| panic!("no finding with rule `{rule}` in {reply}"))
}

pub fn summary_lines(reply: &Value) -> usize {
    reply["summary"].as_str().unwrap_or("").lines().count()
}

/// A scratch project folder.
pub struct Project {
    pub dir: tempfile::TempDir,
}

impl Project {
    pub fn new() -> Self {
        Project {
            dir: tempfile::tempdir().unwrap(),
        }
    }
    pub fn root(&self) -> &Path {
        self.dir.path()
    }
    pub fn write(&self, rel: &str, text: &str) {
        let p = self.root().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    pub fn copy_from_repo(&self, from: &str, to: &str) {
        let text = std::fs::read_to_string(repo().join(from)).unwrap();
        self.write(to, &text);
    }
    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root().join(rel)).unwrap_or_default()
    }
    /// Run a pack tool for a ticket that owns `owned` paths.
    pub fn run(&self, tool: &str, args: &[&str], owned: &str) -> Value {
        call(
            "run",
            json!({
                "tool": tool,
                "args": args,
                "cwd": self.root().to_string_lossy(),
                "env": { "PRISM_OWNED_PATHS": owned, "PRISM_TICKET_ID": "T01", "SV_PACK": repo().to_string_lossy() },
            }),
        )
    }
}

/// The block `clean_counter` with its spec, RTL and bench copied into a scratch project.
pub fn counter_project() -> Project {
    let p = Project::new();
    for f in ["uarch.md", "contract.toml", "vplan.toml"] {
        p.copy_from_repo(
            &format!("tests/fixtures/project/spec/clean_counter/{f}"),
            &format!("spec/clean_counter/{f}"),
        );
    }
    p.copy_from_repo(
        "tests/fixtures/rtl/clean_counter.sv",
        "rtl/clean_counter/clean_counter.sv",
    );
    p.write(
        "rtl/clean_counter/clean_counter.f",
        "rtl/clean_counter/clean_counter.sv\n",
    );
    p.copy_from_repo(
        "tests/fixtures/project/tb/clean_counter/clean_counter_tb.sv",
        "tb/clean_counter/clean_counter_tb.sv",
    );
    p
}

pub fn exit_code(reply: &Value) -> i64 {
    reply["exit_code"].as_i64().unwrap_or(-1)
}
