//! `kind = "log"`: Verible, slang, Verilator, yosys, SymbiYosys and simulator logs.
//!
//! Every line is offered to each parser; the formats do not overlap. The `tool` field of the
//! request is only a label for the summary.

use super::{finding, finish, sim, Digested};
use crate::util::{read_text, Ctx};
use prism_pack_sdk::Finding;
use regex::Regex;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a fixed pattern"))
}

/// Rules that are always an error whatever severity the tool gave them: each is a real
/// hardware bug class (making these stricter is allowed; the reverse never is).
pub fn serious(rule: &str) -> bool {
    let r = rule.to_ascii_lowercase();
    [
        "latch",
        "width",
        "trunc",
        "implicit",
        "incomplete",
        "case-default",
        "case-missing",
        "caseincomplete",
        "multidriven",
        "multiple-driver",
        "undriven",
        "comb-loop",
        "combdly",
        "unoptflat",
        "blkseq",
        "blocking",
        "syntax",
    ]
    .iter()
    .any(|k| r.contains(k))
}

fn upgrade(severity: &str, rule: &str) -> &'static str {
    if severity == "error" || serious(rule) {
        "error"
    } else if severity == "warning" {
        "warning"
    } else {
        "info"
    }
}

/// Parse one line of tool output (not a simulator line). Returns the tool label and finding.
fn parse_line(line: &str) -> Option<(&'static str, Finding)> {
    static SLANG: OnceLock<Regex> = OnceLock::new();
    static VERIBLE: OnceLock<Regex> = OnceLock::new();
    static VERIBLE_SYN: OnceLock<Regex> = OnceLock::new();
    static VERILATOR: OnceLock<Regex> = OnceLock::new();
    static YOSYS_SRC: OnceLock<Regex> = OnceLock::new();
    static YOSYS: OnceLock<Regex> = OnceLock::new();
    static SBY_ASSERT: OnceLock<Regex> = OnceLock::new();
    static SBY_DONE: OnceLock<Regex> = OnceLock::new();
    static SBY_COVER: OnceLock<Regex> = OnceLock::new();
    static SRCREF: OnceLock<Regex> = OnceLock::new();
    static SIMLIKE: OnceLock<Regex> = OnceLock::new();

    // slang: file:line:col: error|warning: message [-Wname]
    if let Some(c) = re(
        &SLANG,
        r"^(?P<f>[^\s:][^:]*):(?P<l>\d+):\d+: (?P<s>error|warning|fatal error): (?P<m>.*?)(?: \[(?P<r>-W[\w-]+)\])?\s*$",
    )
    .captures(line)
    {
        let rule = c.name("r").map_or("slang-error", |m| m.as_str());
        let sev = if &c["s"] == "warning" { "warning" } else { "error" };
        return Some((
            "slang",
            finding(
                &c["f"],
                c["l"].parse().unwrap_or(0),
                rule.trim_start_matches("-W"),
                upgrade(sev, rule),
                &c["m"],
            ),
        ));
    }
    // Verible syntax: file:line:col[-col]: syntax error at token "x"
    if let Some(c) = re(
        &VERIBLE_SYN,
        r#"^(?P<f>[^\s:][^:]*):(?P<l>\d+):\d+(?:-\d+)?: (?P<m>(?:syntax error|lexical error|preprocessing error).*)$"#,
    )
    .captures(line)
    {
        return Some((
            "verible",
            finding(&c["f"], c["l"].parse().unwrap_or(0), "syntax-error", "error", &c["m"]),
        ));
    }
    // Verible lint: file:line:col[-col]: message [Style: section] [rule]
    if let Some(c) = re(
        &VERIBLE,
        r"^(?P<f>[^\s:][^:]*):(?P<l>\d+):\d+(?:-\d+)?: (?P<m>.*?)(?: \[Style: [^\]]*\])? \[(?P<r>[a-z0-9-]+)\]\s*$",
    )
    .captures(line)
    {
        let rule = &c["r"];
        return Some((
            "verible",
            finding(&c["f"], c["l"].parse().unwrap_or(0), rule, upgrade("warning", rule), &c["m"]),
        ));
    }
    // Verilator: %Warning-NAME: file:line:col: message   /   %Error: message
    if let Some(c) = re(
        &VERILATOR,
        r"^%(?P<s>Warning|Error)(?:-(?P<r>[A-Z0-9_]+))?: (?:(?P<f>[^\s:][^:]*):(?P<l>\d+):(?:\d+:)? )?(?P<m>.*)$",
    )
    .captures(line)
    {
        let sev = if &c["s"] == "Error" { "error" } else { "warning" };
        let msg = c["m"].trim();
        if msg.starts_with("Exiting due to") {
            return None; // the tool's own tally; the exit code already says it
        }
        if msg.starts_with("Assertion failed") || msg.starts_with("Verilog $") {
            return None; // a run-time failure: the simulator parser reads it
        }
        let rule = c.name("r").map_or("ERROR", |m| m.as_str());
        let file = c.name("f").map_or("", |m| m.as_str());
        let line_no = c.name("l").and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
        return Some((
            "verilator",
            finding(file, line_no, rule, upgrade(sev, rule), msg),
        ));
    }
    // SymbiYosys
    if line.starts_with("SBY ") {
        if let Some(c) = re(
            &SBY_ASSERT,
            r"Assert failed in (?P<m>[\w.$\\/]+): (?P<f>[^\s:]+):(?P<l>\d+)[\d.\-]*(?: \((?P<n>[^)]*)\))?",
        )
        .captures(line)
        {
            let name = c.name("n").map_or("", |m| m.as_str());
            return Some((
                "sby",
                finding(
                    &c["f"],
                    c["l"].parse().unwrap_or(0),
                    "sby-assert-failed",
                    "error",
                    format!("assertion {name} failed in {}", &c["m"]),
                ),
            ));
        }
        if let Some(c) = re(
            &SBY_COVER,
            r"Unreached cover statement at (?P<f>[^\s:]+):(?P<l>\d+)[\d.\-]*(?: \((?P<n>[^)]*)\))?",
        )
        .captures(line)
        {
            let name = c.name("n").map_or("", |m| m.as_str());
            return Some((
                "sby",
                finding(
                    &c["f"],
                    c["l"].parse().unwrap_or(0),
                    "sby-cover-unreached",
                    "error",
                    format!("cover {name} was not reached"),
                ),
            ));
        }
        if let Some(c) = re(&SBY_DONE, r"DONE \((?P<r>[A-Z]+), rc=(?P<rc>\d+)\)").captures(line) {
            // PASS is not a finding. Anything else, including UNKNOWN and TIMEOUT, is an error.
            if &c["r"] != "PASS" {
                return Some((
                    "sby",
                    finding(
                        "",
                        0,
                        &format!("sby-{}", c["r"].to_ascii_lowercase()),
                        "error",
                        format!("SymbiYosys finished with {} (rc={})", &c["r"], &c["rc"]),
                    ),
                ));
            }
        }
        return None;
    }
    // yosys with a source prefix: file.sv:12.1-14.4: Warning: message
    if let Some(c) = re(
        &YOSYS_SRC,
        r"^(?P<f>[^\s:][^:]*):(?P<l>\d+)[\d.\-]*: (?P<s>Warning|ERROR): (?P<m>.*)$",
    )
    .captures(line)
    {
        let (rule, sev) = yosys_rule(&c["s"], &c["m"]);
        return Some((
            "yosys",
            finding(&c["f"], c["l"].parse().unwrap_or(0), rule, sev, &c["m"]),
        ));
    }
    // yosys: Warning: message / ERROR: message
    if let Some(c) = re(&YOSYS, r"^(?P<s>Warning|ERROR): (?P<m>.*)$").captures(line) {
        // `ERROR: file.sv:5: message` is a simulator's own failure line, not yosys.
        if re(&SIMLIKE, r"^\S+\.s?vh?:\d+:").is_match(&c["m"]) {
            return None;
        }
        let (rule, sev) = yosys_rule(&c["s"], &c["m"]);
        // Latch and process messages carry the source position: `$proc$file.sv:7$1`.
        let (file, l) = re(&SRCREF, r"([\w./-]+\.(?:sv|v|svh)):(\d+)")
            .captures(&c["m"])
            .map_or((String::new(), 0), |s| {
                (s[1].to_string(), s[2].parse().unwrap_or(0))
            });
        return Some(("yosys", finding(&file, l, rule, sev, &c["m"])));
    }
    None
}

fn yosys_rule(kind: &str, message: &str) -> (&'static str, &'static str) {
    let m = message.to_ascii_lowercase();
    if m.contains("latch inferred") {
        ("yosys-latch", "error")
    } else if m.contains("logic loop") || m.contains("combinational loop") {
        ("yosys-comb-loop", "error")
    } else if m.contains("implicitly declared") {
        ("yosys-implicit-net", "error")
    } else if m.contains("no driver") || m.contains("undriven") {
        ("yosys-undriven", "error")
    } else if m.contains("multiple conflicting drivers") || m.contains("multidriven") {
        ("yosys-multidriven", "error")
    } else if kind == "ERROR" {
        ("yosys-error", "error")
    } else {
        ("yosys-warning", "warning")
    }
}

/// `Number of cells: 12` style lines of yosys `stat`, kept for the summary.
fn stat_line(line: &str) -> Option<String> {
    let t = line.trim();
    let lower = t.to_ascii_lowercase();
    if (lower.starts_with("number of cells") || lower.starts_with("number of wires"))
        || (lower.ends_with("cells")
            && t.split_whitespace()
                .next()
                .is_some_and(|n| n.parse::<u64>().is_ok()))
    {
        Some(t.to_string())
    } else {
        None
    }
}

pub fn digest(
    ctx: &Ctx,
    paths: &[String],
    exit_code: Option<i32>,
    tool_hint: Option<&str>,
) -> Vec<u8> {
    let mut findings: Vec<Finding> = Vec::new();
    let mut tools: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut stats: Vec<String> = Vec::new();
    let mut lines_read = 0usize;
    let mut text = String::new();

    if paths.is_empty() {
        findings.push(finding(
            "",
            0,
            "no_log",
            "error",
            "no log path was given, so nothing could be checked",
        ));
    }
    for p in paths {
        match read_text(&ctx.path(p)) {
            Some(t) => {
                text.push_str(&t);
                text.push('\n');
            }
            None => findings.push(finding(
                p,
                0,
                "log_unreadable",
                "error",
                "the log file is missing or unreadable, so the step counts as failed",
            )),
        }
    }
    let lines: Vec<&str> = text.lines().collect();
    for line in &lines {
        lines_read += 1;
        if let Some((tool, f)) = parse_line(line) {
            *tools.entry(tool).or_default() += 1;
            findings.push(f);
        } else if let Some(s) = stat_line(line) {
            if stats.len() < 4 {
                stats.push(s);
            }
        }
    }
    let sim_result = sim::scan(&lines);
    findings.extend(sim_result.findings.iter().cloned());
    // The Verilator runtime and a simulator line can be read by both parsers: keep one.
    let mut seen = std::collections::BTreeSet::new();
    findings.retain(|f| {
        f.rule == "exit_code" || seen.insert((f.file.clone(), f.line, f.message.clone()))
    });

    let mut head = Vec::new();
    let mut names: Vec<String> = tools.keys().map(|s| s.to_string()).collect();
    if sim_result.seen {
        names.push("simulator".into());
    }
    if let Some(h) = tool_hint {
        if !names.iter().any(|n| n == h) {
            names.insert(0, h.to_string());
        }
    }
    head.push(format!(
        "tool: {}; {lines_read} log line(s)",
        if names.is_empty() {
            "unrecognised".into()
        } else {
            names.join(", ")
        }
    ));
    if let Some(s) = sim_result.summary_line() {
        head.push(s);
    }
    for s in stats {
        head.push(format!("stat: {s}"));
    }
    // Rule counts, so a long list of one rule reads as one line.
    let mut by_rule: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &findings {
        if !f.rule.is_empty() && f.rule != "exit_code" {
            *by_rule.entry(f.rule.as_str()).or_default() += 1;
        }
    }
    if by_rule.len() > 1 {
        let mut rules: Vec<(&str, usize)> = by_rule.into_iter().collect();
        rules.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let text: Vec<String> = rules
            .iter()
            .take(8)
            .map(|(r, n)| format!("{r} x{n}"))
            .collect();
        head.push(format!("rules: {}", text.join(", ")));
    }
    let extra = json!({
        "tools": tools.keys().collect::<Vec<_>>(),
        "sim": sim_result.as_json(),
    });
    finish(Digested { findings, head }, exit_code, extra)
}
