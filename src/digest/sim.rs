//! Simulator log patterns: UVM report lines, Xcelium, Questa, VCS and Verilator runtime
//! assertions, plus the UVM report summary. Counts every failure and keeps the first.

use super::finding;
use prism_pack_sdk::Finding;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::OnceLock;

#[derive(Default)]
pub struct SimScan {
    /// Whether any simulator line was recognised.
    pub seen: bool,
    pub findings: Vec<Finding>,
    pub uvm_error: usize,
    pub uvm_fatal: usize,
    /// `$error`, assertion and other non-UVM failures.
    pub other_errors: usize,
    /// Counts printed by the UVM report summary (`UVM_ERROR :    3`), when present.
    pub summary_error: Option<usize>,
    pub summary_fatal: Option<usize>,
    pub first_failure: Option<String>,
    pub pass_marker: bool,
}

impl SimScan {
    pub fn summary_line(&self) -> Option<String> {
        if !self.seen {
            return None;
        }
        let mut s = format!(
            "simulation: UVM_ERROR={} UVM_FATAL={} other errors ($error, assertions)={}",
            self.uvm_error.max(self.summary_error.unwrap_or(0)),
            self.uvm_fatal.max(self.summary_fatal.unwrap_or(0)),
            self.other_errors
        );
        if let Some(f) = &self.first_failure {
            s.push_str(&format!("; first failure: {f}"));
        }
        Some(s)
    }

    pub fn as_json(&self) -> Value {
        json!({
            "uvm_error": self.uvm_error.max(self.summary_error.unwrap_or(0)),
            "uvm_fatal": self.uvm_fatal.max(self.summary_fatal.unwrap_or(0)),
            "other_errors": self.other_errors,
            "first_failure": self.first_failure,
        })
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a fixed pattern"))
}

/// Most individual failures turned into findings (the counts still include all of them).
const MAX_SIM_FINDINGS: usize = 30;

pub fn scan(lines: &[&str]) -> SimScan {
    static UVM: OnceLock<Regex> = OnceLock::new();
    static UVM_SUM: OnceLock<Regex> = OnceLock::new();
    static XCELIUM: OnceLock<Regex> = OnceLock::new();
    static QUESTA: OnceLock<Regex> = OnceLock::new();
    static QUESTA_LOC: OnceLock<Regex> = OnceLock::new();
    static VCS: OnceLock<Regex> = OnceLock::new();
    static VLTR: OnceLock<Regex> = OnceLock::new();
    static TIMEOUT: OnceLock<Regex> = OnceLock::new();
    static IVL: OnceLock<Regex> = OnceLock::new();
    let mut out = SimScan::default();

    let add = |out: &mut SimScan, f: Finding| {
        let first = format!(
            "{}{} {}",
            f.file,
            if f.line > 0 {
                format!(":{}", f.line)
            } else {
                String::new()
            },
            f.message
        );
        if out.first_failure.is_none() {
            out.first_failure = Some(first.trim().chars().take(160).collect());
        }
        if out.findings.len() < MAX_SIM_FINDINGS {
            out.findings.push(f);
        }
    };

    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        // UVM report summary: "UVM_ERROR :    3"
        if let Some(c) = re(&UVM_SUM, r"^UVM_(ERROR|FATAL)\s*:\s*(\d+)\s*$").captures(t) {
            out.seen = true;
            let n: usize = c[2].parse().unwrap_or(0);
            if &c[1] == "ERROR" {
                out.summary_error = Some(n);
            } else {
                out.summary_fatal = Some(n);
            }
            continue;
        }
        // UVM_ERROR file.sv(123) @ 1000: uvm_test_top.env [ID] message
        if let Some(c) = re(
            &UVM,
            r"^UVM_(?P<s>ERROR|FATAL)\s+(?:(?P<f>[^\s()]+)\((?P<l>\d+)\)\s+)?@\s*(?P<t>[\d.]+)\s*(?:\w+)?:\s*(?P<m>.*)$",
        )
        .captures(t)
        {
            out.seen = true;
            if &c["s"] == "ERROR" {
                out.uvm_error += 1;
            } else {
                out.uvm_fatal += 1;
            }
            let f = finding(
                c.name("f").map_or("", |m| m.as_str()),
                c.name("l").and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
                &format!("UVM_{}", &c["s"]),
                "error",
                format!("@{}: {}", &c["t"], c["m"].trim()),
            );
            add(&mut out, f);
            continue;
        }
        // Xcelium: xmsim: *E,ASRTST (file.sv,12): (time 100 NS) message
        if let Some(c) = re(
            &XCELIUM,
            r"\*(?P<s>[EF]),(?P<c>\w+)(?:\s+\((?P<f>[^,)]+),(?P<l>\d+)\))?:\s*(?P<m>.*)$",
        )
        .captures(t)
        {
            out.seen = true;
            out.other_errors += 1;
            let rule = if c["c"].starts_with("ASRT") {
                "ASSERT"
            } else {
                &c["c"]
            };
            let f = finding(
                c.name("f").map_or("", |m| m.as_str()),
                c.name("l")
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(0),
                rule,
                "error",
                c["m"].trim(),
            );
            add(&mut out, f);
            continue;
        }
        // Questa: ** Error: message   then   Time: 100 ns  Scope: tb.dut File: x.sv Line: 12
        if let Some(c) = re(
            &QUESTA,
            r"^\*\* (?P<s>Error|Fatal)(?:\s*\(\w[\w-]*\))?:\s*(?P<m>.*)$",
        )
        .captures(t)
        {
            out.seen = true;
            out.other_errors += 1;
            let (mut file, mut ln) = (String::new(), 0u32);
            for next in lines.iter().skip(i + 1).take(3) {
                if let Some(l) =
                    re(&QUESTA_LOC, r"File:\s*(?P<f>\S+)\s+Line:\s*(?P<l>\d+)").captures(next)
                {
                    file = l["f"].to_string();
                    ln = l["l"].parse().unwrap_or(0);
                    break;
                }
            }
            let rule = if c["m"].to_ascii_lowercase().contains("assert") {
                "ASSERT"
            } else {
                "ERROR"
            };
            let f = finding(&file, ln, rule, "error", c["m"].trim());
            add(&mut out, f);
            continue;
        }
        // VCS: Error: "file.sv", 12: tb.a: started at 100ns failed at 100ns
        if let Some(c) = re(
            &VCS,
            r#"^(?:Error|Fatal)[^:]*: "(?P<f>[^"]+)", (?P<l>\d+): (?P<m>.*)$"#,
        )
        .captures(t)
        {
            out.seen = true;
            out.other_errors += 1;
            let rule = if c["m"].contains("failed at") {
                "ASSERT"
            } else {
                "ERROR"
            };
            let f = finding(
                &c["f"],
                c["l"].parse().unwrap_or(0),
                rule,
                "error",
                c["m"].trim(),
            );
            add(&mut out, f);
            continue;
        }
        // Verilator runtime: %Error: file.sv:12: Assertion failed in tb.dut: message
        if let Some(c) = re(
            &VLTR,
            r"^(?:\[\d+\] )?%Error: (?P<f>[^\s:]+\.s?vh?):(?P<l>\d+):(?:\d+:)? (?P<m>(?:Assertion failed|\$error|\$fatal|Verilog \$stop).*)$",
        )
        .captures(t)
        {
            out.seen = true;
            out.other_errors += 1;
            let f = finding(&c["f"], c["l"].parse().unwrap_or(0), "ASSERT", "error", c["m"].trim());
            add(&mut out, f);
            continue;
        }
        // Icarus Verilog: ERROR: file.sv:12: message   (and FATAL:)
        if let Some(c) = re(
            &IVL,
            r"^(?P<s>ERROR|FATAL):\s+(?P<f>\S+?\.s?vh?):(?P<l>\d+):\s*(?P<m>.*)$",
        )
        .captures(t)
        {
            out.seen = true;
            out.other_errors += 1;
            let rule = if &c["s"] == "FATAL" { "FATAL" } else { "ERROR" };
            let f = finding(
                &c["f"],
                c["l"].parse().unwrap_or(0),
                rule,
                "error",
                c["m"].trim(),
            );
            add(&mut out, f);
            continue;
        }
        if re(&TIMEOUT, r"(?i)\b(simulation )?timeout\b.*\b(reached|exceeded|expired)\b|\bwatchdog\b.*\b(expired|fired)\b").is_match(t) {
            out.seen = true;
            out.other_errors += 1;
            let f = finding("", 0, "TIMEOUT", "error", t.trim());
            add(&mut out, f);
            continue;
        }
        if t.contains("TEST PASSED") || t.contains("TEST_PASSED") {
            out.pass_marker = true;
        }
    }
    // The report summary is authoritative when it is higher than the lines seen (lines may have
    // been cut from the log), so an error count there with no line still fails.
    let sum_err = out.summary_error.unwrap_or(0);
    let sum_fatal = out.summary_fatal.unwrap_or(0);
    if sum_err > out.uvm_error {
        out.findings.push(finding(
            "",
            0,
            "UVM_ERROR",
            "error",
            format!("the UVM report summary counts {sum_err} UVM_ERROR(s)"),
        ));
    }
    if sum_fatal > out.uvm_fatal {
        out.findings.push(finding(
            "",
            0,
            "UVM_FATAL",
            "error",
            format!("the UVM report summary counts {sum_fatal} UVM_FATAL(s)"),
        ));
    }
    out
}
