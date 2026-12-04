//! Checks that guard the gates themselves: no inline suppressions, an auditable waiver file,
//! escape notes for fixed bugs, and the launch brief.

use super::{block, verdict, write_evidence, EVIDENCE_DIR};
use crate::util::{is_hdl, list_files, read_text, tool_reply, Ctx};
use serde_json::Value;
use std::path::Path;

/// Inline suppressions the gates forbid (case-insensitive). The same list is in `pack.toml`
/// under `[gate_lint]`, and a test keeps the two equal.
pub const FORBIDDEN: [&str; 13] = [
    "lint_off",
    "lint_on",
    "verilog_lint: waive",
    "verilog_lint:waive",
    "spyglass disable",
    "spyglass_off",
    "spyglass_on",
    "svlint off",
    "svlint on",
    "synopsys lint",
    "pragma lint",
    "ascent lint",
    "verilator coverage_off",
];

/// Scan the files of one ticket (or the whole design) for an inline suppression.
pub fn no_inline_waivers(ctx: &Ctx) -> Value {
    let roots: Vec<String> = match block(ctx) {
        Ok(b) if b != "top" => vec![format!("rtl/{b}"), format!("tb/{b}"), format!("formal/{b}")],
        _ => vec!["rtl".into(), "tb".into(), "formal".into(), "verif".into()],
    };
    let mut problems = Vec::new();
    let mut scanned = 0usize;
    for r in &roots {
        for f in list_files(&ctx.root.join(r), 20_000) {
            if !is_hdl(&f) && f.extension().and_then(|e| e.to_str()) != Some("sva") {
                continue;
            }
            let Some(text) = read_text(&f) else { continue };
            scanned += 1;
            for (i, line) in text.lines().enumerate() {
                let lower = line.to_ascii_lowercase();
                if let Some(p) = FORBIDDEN.iter().find(|p| lower.contains(*p)) {
                    problems.push(format!(
                        "{}:{}: inline suppression `{p}`; fix the finding, or ask a person to add a waiver to waivers/",
                        rel(ctx, &f),
                        i + 1
                    ));
                }
            }
        }
    }
    verdict(
        ctx,
        "no-inline-waivers",
        &problems,
        format!("{scanned} file(s) scanned, no inline suppression"),
    )
}

fn rel(ctx: &Ctx, p: &Path) -> String {
    p.strip_prefix(&ctx.root)
        .unwrap_or(p)
        .to_string_lossy()
        .into_owned()
}

/// Every waiver must say which rule and file, why, and who approved it.
pub fn waiver_audit(ctx: &Ctx) -> Value {
    let files: Vec<_> = list_files(&ctx.root.join("waivers"), 2000)
        .into_iter()
        .filter(|f| f.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    let mut problems = Vec::new();
    let mut count = 0usize;
    for f in &files {
        let name = rel(ctx, f);
        let Some(table) = read_text(f).and_then(|t| t.parse::<toml::Table>().ok()) else {
            problems.push(format!("{name} is not valid TOML"));
            continue;
        };
        for (key, needs) in [
            ("waiver", &["rule", "file", "reason", "approved_by"][..]),
            (
                "approved",
                &["module", "signal", "from", "to", "reason", "by"][..],
            ),
        ] {
            for (i, entry) in table
                .get(key)
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .enumerate()
            {
                count += 1;
                for n in needs {
                    let ok = entry
                        .get(*n)
                        .and_then(|v| v.as_str())
                        .is_some_and(|v| !v.trim().is_empty());
                    if !ok {
                        problems.push(format!("{name}: [[{key}]] #{} has no `{n}`", i + 1));
                    }
                }
            }
        }
    }
    verdict(
        ctx,
        "waiver-audit",
        &problems,
        format!(
            "{count} waiver(s) in {} file(s), each with a reason and an approver",
            files.len()
        ),
    )
}

/// `--check`: spec/<block>/escapes.md has an entry for the fix, naming the check that should
/// have caught the bug and a plan item that now exists.
pub fn escape_note(ctx: &Ctx, args: &[String]) -> Value {
    if !args.iter().any(|a| a == "--check") {
        return tool_reply(2, "", "usage: prism pack run sv escape-note --check");
    }
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let rel = format!("spec/{b}/escapes.md");
    let Some(text) = read_text(&ctx.path(&rel)) else {
        return verdict(
            ctx,
            "escape-note",
            &[format!("{rel} is missing")],
            String::new(),
        );
    };
    let plan_items: std::collections::BTreeSet<String> =
        super::spec::load_toml(ctx, &format!("spec/{b}/vplan.toml"))
            .map(|p| super::spec::items(&p).into_iter().map(|i| i.id).collect())
            .unwrap_or_default();
    let mut problems = Vec::new();
    let entries: Vec<&str> = text.split("\n## ").skip(1).collect();
    let entries: Vec<&str> = if text.starts_with("## ") {
        std::iter::once(text.trim_start_matches("## "))
            .chain(entries)
            .collect()
    } else {
        entries
    };
    if entries.is_empty() {
        problems.push(format!("{rel} has no entry (`## E1: title`)"));
    }
    for e in &entries {
        let title = e.lines().next().unwrap_or("?").trim();
        let field = |k: &str| {
            e.lines()
                .find_map(|l| l.trim().strip_prefix(k).map(|v| v.trim().to_string()))
                .filter(|v| !v.is_empty())
        };
        if field("caught-by:").is_none() {
            problems.push(format!(
                "{title}: no `caught-by:` (the cheaper check that should have caught it)"
            ));
        }
        match field("plan-item:") {
            None => problems.push(format!(
                "{title}: no `plan-item:` (the item added to vplan.toml)"
            )),
            Some(id) if !plan_items.contains(&id) => {
                problems.push(format!("{title}: plan item `{id}` is not in vplan.toml"))
            }
            _ => {}
        }
    }
    verdict(
        ctx,
        "escape-note",
        &problems,
        format!(
            "{} escape note(s), each names its cheaper check and a plan item",
            entries.len()
        ),
    )
}

/// Write `.prism/sv/launch-brief.md` from the evidence of the earlier checks and the smoke
/// run's measurements (`.prism/sv/smoke.toml`, written by the smoke command or `smoke-check`).
pub fn launch_brief(ctx: &Ctx) -> Value {
    let mut out = String::from("# Launch brief\n\n");
    let smoke =
        read_text(&ctx.path(".prism/sv/smoke.toml")).and_then(|t| t.parse::<toml::Table>().ok());
    for k in [
        "smoke_seconds",
        "smoke_cycles",
        "long_cycles",
        "tests",
        "seeds",
        "parallel_jobs",
        "smoke_disk_mb",
    ] {
        if let Some(v) = smoke.as_ref().and_then(|t| t.get(k)) {
            out.push_str(&format!("{k}: {}\n", v.to_string().trim_matches('"')));
        }
    }
    let setup =
        read_text(&ctx.path(".prism/sv/setup.toml")).and_then(|t| t.parse::<toml::Table>().ok());
    if let Some(cmd) = setup
        .as_ref()
        .and_then(|t| t.get("sv_sim_long"))
        .and_then(|v| v.as_str())
    {
        out.push_str(&format!("long_run_command: {cmd}\n"));
    }
    out.push_str("\n## Gates\n\n");
    let mut n = 0usize;
    for f in list_files(&ctx.root.join(EVIDENCE_DIR), 500) {
        let Some(v) = read_text(&f).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
            continue;
        };
        let check = v["check"].as_str().unwrap_or("?");
        let status = match v["status"].as_str().unwrap_or("") {
            "missing_tool" => "failed",
            s @ ("passed" | "failed" | "skipped" | "not_applicable" | "advisory") => s,
            _ => "failed",
        };
        let detail = v["detail"].as_str().unwrap_or("");
        if detail.is_empty() {
            out.push_str(&format!("- {check}: {status}\n"));
        } else {
            out.push_str(&format!(
                "- {check}: {status} ({})\n",
                detail.replace(['(', ')', '\n'], " ")
            ));
        }
        n += 1;
    }
    out.push_str(&format!("\n## Estimate\n\n{}\n", estimate(smoke.as_ref())));
    let path = ctx.root.join(".prism/sv/launch-brief.md");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(&path, out) {
        return tool_reply(
            1,
            "",
            format!("cannot write .prism/sv/launch-brief.md: {e}"),
        );
    }
    write_evidence(
        ctx,
        "launch-brief",
        "passed",
        &format!("{n} gate(s) listed"),
    );
    tool_reply(
        0,
        format!("wrote .prism/sv/launch-brief.md ({n} gate(s))\n"),
        "",
    )
}

/// Machine time and disk of the long run, scaled from the smoke run's measurements. With a
/// number missing it says which: an estimate is never invented.
pub fn estimate(smoke: Option<&toml::Table>) -> String {
    let num = |k: &str| -> Option<f64> {
        match smoke?.get(k)? {
            toml::Value::Integer(i) => Some(*i as f64),
            toml::Value::Float(f) => Some(*f),
            toml::Value::String(s) => s.split_whitespace().next()?.parse().ok(),
            _ => None,
        }
        .filter(|v| *v > 0.0)
    };
    let need = [
        "smoke_seconds",
        "smoke_cycles",
        "long_cycles",
        "tests",
        "seeds",
    ];
    let missing: Vec<&str> = need.into_iter().filter(|k| num(k).is_none()).collect();
    if !missing.is_empty() {
        return format!(
            "none: .prism/sv/smoke.toml does not give {} (the smoke run must report them)",
            missing.join(", ")
        );
    }
    let v = |k: &str| num(k).unwrap_or(0.0);
    let (ss, sc, lc) = (v("smoke_seconds"), v("smoke_cycles"), v("long_cycles"));
    let (tests, seeds) = (v("tests"), v("seeds"));
    let jobs = num("parallel_jobs").filter(|j| *j >= 1.0).unwrap_or(1.0);
    let runs = tests * seeds;
    let hours = ss / sc * lc * runs / jobs / 3600.0;
    let disk = match num("smoke_disk_mb") {
        Some(d) => format!("about {:.1} GB of disk", d * (lc / sc) * runs / 1024.0),
        None => "no disk estimate (smoke_disk_mb is missing)".to_string(),
    };
    format!(
        "about {hours:.1} hour(s) of machine time; {disk}. Basis: {ss} s for {sc} cycles in the smoke run, scaled to {lc} cycles x {tests} tests x {seeds} seeds = {runs} runs over {jobs} parallel job(s); assumes the smoke test is typical and run time scales with cycles."
    )
}
