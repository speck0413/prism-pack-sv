//! `kind = "brief"`: the launch brief of a regression ticket.
//!
//! The brief is a markdown file written by `prism pack run sv launch-brief`. Its header holds
//! `key: value` lines (the smoke run's measurements and the size of the long run); a `## Gates`
//! section lists one `- <check>: <status>` per gate. The digest returns the estimate and the
//! numbers it rests on. With a number missing the estimate is `null` and the basis says what is
//! missing: an estimate is never invented.

use super::{finding, finish, Digested};
use crate::util::{read_text, Ctx};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Gate statuses the brief may use. Anything else counts as a failure, so a typo never reads
/// as a pass.
const STATUSES: [&str; 5] = ["passed", "failed", "advisory", "skipped", "not_applicable"];

/// `key: value` lines of the header (before the first `##`).
pub fn parse_header(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with("##") {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().trim_start_matches(['-', '*', ' ']).to_string();
            if !k.is_empty() && !k.contains(' ') {
                map.insert(k, v.trim().to_string());
            }
        }
    }
    map
}

/// `- check: status (detail)` lines of the `## Gates` section.
pub fn parse_gates(text: &str) -> Vec<(String, String, String)> {
    let mut in_gates = false;
    let mut gates = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("##") {
            in_gates = h.trim().eq_ignore_ascii_case("gates");
            continue;
        }
        if !in_gates {
            continue;
        }
        let Some(item) = line.trim().strip_prefix("- ") else {
            continue;
        };
        if let Some((name, rest)) = item.split_once(':') {
            let rest = rest.trim();
            let (status, detail) = match rest.split_once(['(', ' ']) {
                Some((s, d)) => (s.trim(), d.trim().trim_end_matches(')').to_string()),
                None => (rest, String::new()),
            };
            gates.push((name.trim().to_string(), status.to_ascii_lowercase(), detail));
        }
    }
    gates
}

/// The estimate: wall time and disk of the long run, from the smoke run's measurements.
pub fn estimate(h: &BTreeMap<String, String>) -> (Option<f64>, Option<f64>, String) {
    let num = |k: &str| {
        h.get(k)
            .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
    };
    let need = [
        "smoke_seconds",
        "smoke_cycles",
        "long_cycles",
        "tests",
        "seeds",
    ];
    let missing: Vec<&str> = need
        .iter()
        .copied()
        .filter(|k| num(k).is_none_or(|v| v <= 0.0))
        .collect();
    if !missing.is_empty() {
        return (
            None,
            None,
            format!(
                "no estimate: the brief does not give {} (the smoke run must report them)",
                missing.join(", ")
            ),
        );
    }
    let (ss, sc, lc, tests, seeds) = (
        num("smoke_seconds").unwrap_or(0.0),
        num("smoke_cycles").unwrap_or(0.0),
        num("long_cycles").unwrap_or(0.0),
        num("tests").unwrap_or(0.0),
        num("seeds").unwrap_or(0.0),
    );
    let jobs = num("parallel_jobs").filter(|j| *j >= 1.0).unwrap_or(1.0);
    let runs = tests * seeds;
    let hours = ss / sc * lc * runs / jobs / 3600.0;
    let disk = num("smoke_disk_mb").map(|d| d * (lc / sc) * runs / 1024.0);
    let mut basis = format!(
        "{ss} s for {sc} cycles in the smoke run, scaled to {lc} cycles x {tests} tests x {seeds} seeds = {runs} runs, over {jobs} parallel job(s); assumes the smoke test is typical and runs scale linearly with cycles"
    );
    if disk.is_none() {
        basis.push_str("; no disk estimate (smoke_disk_mb is missing)");
    } else {
        basis.push_str("; disk scales the same way from smoke_disk_mb");
    }
    (Some(hours), disk, basis)
}

pub fn digest(ctx: &Ctx, paths: &[String], exit_code: Option<i32>) -> Vec<u8> {
    let mut findings = Vec::new();
    let mut head = Vec::new();
    let mut est =
        json!({ "hours": Value::Null, "disk_gb": Value::Null, "basis": "no brief was read" });
    let Some(path) = paths.first() else {
        findings.push(finding(
            "",
            0,
            "no_brief",
            "error",
            "no brief path was given",
        ));
        return finish(
            Digested { findings, head },
            exit_code,
            json!({ "estimate": est }),
        );
    };
    match read_text(&ctx.path(path)) {
        None => findings.push(finding(
            path,
            0,
            "brief_unreadable",
            "error",
            "the launch brief is missing or unreadable",
        )),
        Some(text) => {
            let header = parse_header(&text);
            let (hours, disk, basis) = estimate(&header);
            head.push(match hours {
                Some(h) => format!(
                    "estimate: about {h:.1} hour(s) of machine time{}",
                    disk.map_or(String::new(), |d| format!(", about {d:.1} GB of disk"))
                ),
                None => "estimate: none".to_string(),
            });
            head.push(format!("basis: {basis}"));
            est = json!({ "hours": hours, "disk_gb": disk, "basis": basis });
            let gates = parse_gates(&text);
            if gates.is_empty() {
                findings.push(finding(
                    path,
                    0,
                    "no_gates",
                    "error",
                    "the brief lists no gates, so no one can see what was checked",
                ));
            }
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for (name, status, detail) in &gates {
                let known = STATUSES.iter().find(|s| **s == status.as_str());
                match known {
                    Some(s) => *counts.entry(s).or_default() += 1,
                    None => {
                        findings.push(finding(
                            path,
                            0,
                            "gate_status_unknown",
                            "error",
                            format!(
                                "gate `{name}` has the status `{status}`, which is not one of {}",
                                STATUSES.join(", ")
                            ),
                        ));
                        continue;
                    }
                }
                let msg = if detail.is_empty() {
                    format!("gate `{name}`: {status}")
                } else {
                    format!("gate `{name}`: {status} ({detail})")
                };
                match status.as_str() {
                    "failed" => findings.push(finding(path, 0, "gate_failed", "error", msg)),
                    "skipped" => findings.push(finding(path, 0, "gate_skipped", "warning", msg)),
                    "advisory" => findings.push(finding(path, 0, "gate_advisory", "info", msg)),
                    "not_applicable" => {
                        findings.push(finding(path, 0, "gate_not_applicable", "info", msg))
                    }
                    _ => {}
                }
            }
            let tally: Vec<String> = counts.iter().map(|(k, v)| format!("{v} {k}")).collect();
            head.push(format!("gates: {}", tally.join(", ")));
        }
    }
    finish(
        Digested { findings, head },
        exit_code,
        json!({ "estimate": est }),
    )
}
