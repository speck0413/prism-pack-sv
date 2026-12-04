//! `kind = "evidence"`: one JSON file per check, `{"check", "status", "detail"}`, written by
//! `prism pack run sv skip|need` and by the pack tools. Status is `passed`, `failed`, `skipped`,
//! `not_applicable` or `missing_tool`. A skipped or missing check is a warning or an error and
//! is listed by name, so it never looks like a pass.

use super::{finding, finish, Digested};
use crate::util::{read_text, Ctx};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn digest(ctx: &Ctx, paths: &[String], exit_code: Option<i32>) -> Vec<u8> {
    let mut findings = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut items = Vec::new();
    if paths.is_empty() {
        findings.push(finding(
            "",
            0,
            "no_evidence",
            "error",
            "no evidence file was named",
        ));
    }
    for p in paths {
        let Some(text) = read_text(&ctx.path(p)) else {
            findings.push(finding(
                p,
                0,
                "evidence_missing",
                "error",
                "the evidence file is missing",
            ));
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            findings.push(finding(
                p,
                0,
                "evidence_invalid",
                "error",
                "the evidence file is not JSON",
            ));
            continue;
        };
        let check = v
            .get("check")
            .and_then(Value::as_str)
            .unwrap_or(p.as_str())
            .to_string();
        let status = v
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let detail = v
            .get("detail")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let msg = if detail.is_empty() {
            format!("{check}: {status}")
        } else {
            format!("{check}: {status} ({detail})")
        };
        match status.as_str() {
            "passed" => {}
            "not_applicable" => findings.push(finding(p, 0, "not_applicable", "info", msg)),
            "skipped" => findings.push(finding(p, 0, "skipped", "warning", msg)),
            "failed" => findings.push(finding(p, 0, "failed", "error", msg)),
            "missing_tool" => findings.push(finding(p, 0, "missing_tool", "error", msg)),
            other => findings.push(finding(
                p,
                0,
                "evidence_status_unknown",
                "error",
                format!("{check}: the status `{other}` is not one PRISM knows"),
            )),
        }
        *counts
            .entry(if status.is_empty() {
                "unknown".into()
            } else {
                status.clone()
            })
            .or_default() += 1;
        items.push(json!({ "check": check, "status": status, "detail": detail }));
    }
    let tally: Vec<String> = counts.iter().map(|(k, v)| format!("{v} {k}")).collect();
    let head = vec![format!(
        "evidence: {} file(s): {}",
        paths.len(),
        tally.join(", ")
    )];
    finish(
        Digested { findings, head },
        exit_code,
        json!({ "evidence": items }),
    )
}
