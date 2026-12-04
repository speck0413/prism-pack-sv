//! `digest`: tool output and evidence turned into findings plus a short summary.
//!
//! Rules that hold for every kind:
//! * A digest can only make a gate stricter. A non-zero exit code always fails, a missing exit
//!   code counts as a failure, and a finding of severity `error` fails even when the exit code
//!   was zero. Nothing here ever turns a failure into a pass.
//! * The summary has at most [`MAX_SUMMARY_LINES`] lines.
//! * A check that was skipped or is not applicable never looks like a pass.

pub mod brief;
pub mod evidence;
pub mod log;
pub mod sim;

use prism_pack_sdk::Finding;
use serde_json::{json, Value};

/// Longest summary PRISM puts in an agent's prompt.
pub const MAX_SUMMARY_LINES: usize = 40;
/// Findings kept in the reply; more are counted in the summary.
pub const MAX_FINDINGS: usize = 200;

pub(crate) fn finding(
    file: &str,
    line: u32,
    rule: &str,
    severity: &str,
    message: impl Into<String>,
) -> Finding {
    Finding {
        file: file.to_string(),
        line,
        rule: rule.to_string(),
        severity: severity.to_string(),
        message: message.into(),
    }
}

/// The reply of one digest.
pub(crate) struct Digested {
    pub findings: Vec<Finding>,
    /// Lines that come before the finding list (counts, tool names, the estimate).
    pub head: Vec<String>,
}

/// Add the exit-code rule, decide the status and cap the summary.
pub(crate) fn finish(mut d: Digested, exit_code: Option<i32>, extra: Value) -> Vec<u8> {
    match exit_code {
        Some(0) => {}
        Some(n) => d.findings.push(finding(
            "",
            0,
            "exit_code",
            "error",
            format!("the command exited with code {n}; a non-zero exit always fails"),
        )),
        None => d.findings.push(finding(
            "",
            0,
            "exit_code",
            "error",
            "no exit code was reported; the step counts as failed",
        )),
    }
    let errors = d.findings.iter().filter(|f| f.severity == "error").count();
    let warnings = d
        .findings
        .iter()
        .filter(|f| f.severity == "warning")
        .count();
    let status = if errors > 0 { "fail" } else { "pass" };

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "{}: {errors} error(s), {warnings} warning(s), exit code {}",
        status.to_uppercase(),
        exit_code.map_or("unknown".to_string(), |c| c.to_string())
    ));
    lines.extend(d.head.iter().cloned());
    // Errors first, then warnings, then the rest, each in file order.
    let mut order: Vec<&Finding> = d.findings.iter().collect();
    order.sort_by_key(|f| match f.severity.as_str() {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    });
    let room = MAX_SUMMARY_LINES.saturating_sub(lines.len());
    let shown = if order.len() > room {
        room.saturating_sub(1)
    } else {
        order.len()
    };
    for f in order.iter().take(shown) {
        lines.push(render(f));
    }
    if order.len() > shown {
        lines.push(format!("... and {} more finding(s)", order.len() - shown));
    }
    lines.truncate(MAX_SUMMARY_LINES);

    let total = d.findings.len();
    d.findings.truncate(MAX_FINDINGS);
    let mut reply = json!({
        "findings": d.findings,
        "summary": lines.join("\n"),
        "status": status,
        "errors": errors,
        "warnings": warnings,
        "total_findings": total,
    });
    if let (Some(obj), Some(extra)) = (reply.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            obj.insert(k.clone(), v.clone());
        }
    }
    serde_json::to_vec(&reply).unwrap_or_else(|e| prism_pack_sdk::error_reply(&e.to_string()))
}

fn render(f: &Finding) -> String {
    let place = match (f.file.is_empty(), f.line) {
        (true, _) => String::new(),
        (false, 0) => format!("{}: ", f.file),
        (false, l) => format!("{}:{l}: ", f.file),
    };
    let rule = if f.rule.is_empty() {
        String::new()
    } else {
        format!(" [{}]", f.rule)
    };
    let mut msg = f.message.replace('\n', " ");
    if msg.chars().count() > 200 {
        msg = msg.chars().take(197).collect::<String>() + "...";
    }
    format!("{} {place}{msg}{rule}", f.severity)
}

/// The `digest` message.
pub fn handle(input: &[u8]) -> Vec<u8> {
    let req: Value = match serde_json::from_slice(if input.is_empty() { b"{}" } else { input }) {
        Ok(v) => v,
        Err(e) => return prism_pack_sdk::error_reply(&format!("the request is not JSON: {e}")),
    };
    let kind = req.get("kind").and_then(Value::as_str).unwrap_or("log");
    let exit_code = req
        .get("exit_code")
        .and_then(Value::as_i64)
        .map(|n| n as i32);
    let paths: Vec<String> = req
        .get("paths")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let ctx = crate::util::Ctx::from_request(&req);
    let tool_hint = req.get("tool").and_then(Value::as_str);
    match kind {
        "log" => log::digest(&ctx, &paths, exit_code, tool_hint),
        "brief" => brief::digest(&ctx, &paths, exit_code),
        "evidence" => evidence::digest(&ctx, &paths, exit_code),
        _ => prism_pack_sdk::unsupported(),
    }
}
