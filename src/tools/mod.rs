//! `run`: the pack tools the flows call as `prism pack run sv <tool> [args]`.
//!
//! A tool only reads and writes files. It never starts a simulator, a linter or any other
//! program. The reply is `{"exit_code", "stdout", "stderr"}`; PRISM prints the two streams and
//! exits with the code, so a gate command fails exactly when the tool says so.
//!
//! The project folder is the request's `cwd` (else `PWD`). The ticket comes from the request's
//! `env` (else the process's own): `PRISM_TICKET_ID` and `PRISM_OWNED_PATHS`.
//!
//! Tools that are not built yet answer with a non-zero exit and say so: a gate whose tool is
//! missing stays closed, it never passes.

mod astcheck;
mod guard;
mod mutants;
mod spec;

/// The inline suppressions the gates forbid (also listed in `pack.toml`).
pub use guard::FORBIDDEN as FORBIDDEN_PATTERNS;

use crate::util::{safe_name, tool_reply, Ctx};
use prism_pack_sdk::unsupported;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Every tool name the flows may call, and whether this version implements it.
pub const TOOLS: &[(&str, bool)] = &[
    ("ticket-env", true),
    ("skip", true),
    ("need", true),
    ("no-inline-waivers", true),
    ("waiver-audit", true),
    ("contract-lint", true),
    ("vplan-lint", true),
    ("vplan-check", true),
    ("gen-stub", true),
    ("contract-check", true),
    ("single-domain-check", true),
    ("crossings", true),
    ("hier", true),
    ("mutants", true),
    ("escape-note", true),
    ("launch-brief", true),
    ("wave-slice", false), // unsupported: see README
    ("connect-check", false),
    ("smoke-check", false),
    ("readback", false),
    ("cover-hit", false),
    ("sta-check", false),
    ("signoff-checklist", false),
    ("version", true),
    ("tools", true),
    ("block", true),
    ("evidence-list", true),
];

/// Tools whose gate stays closed in this version.
const NOT_BUILT: [&str; 6] = [
    "connect-check",
    "smoke-check",
    "readback",
    "cover-hit",
    "sta-check",
    "signoff-checklist",
];

pub fn handle(input: &[u8]) -> Vec<u8> {
    let req: Value = match serde_json::from_slice(if input.is_empty() { b"{}" } else { input }) {
        Ok(v) => v,
        Err(e) => return prism_pack_sdk::error_reply(&format!("the request is not JSON: {e}")),
    };
    let Some(tool) = req.get("tool").and_then(Value::as_str) else {
        return prism_pack_sdk::error_reply("run needs a `tool`");
    };
    let args: Vec<String> = req
        .get("args")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let ctx = Ctx::from_request(&req);
    match run_tool(&ctx, tool, &args) {
        Some(v) => prism_pack_sdk::reply(&v),
        None => unsupported(),
    }
}

/// `None` means "unsupported" (PRISM prints its own message).
pub fn run_tool(ctx: &Ctx, tool: &str, args: &[String]) -> Option<Value> {
    Some(match tool {
        "ticket-env" => ticket_env(ctx),
        "skip" => skip(ctx, args),
        "need" => need(ctx, args),
        "no-inline-waivers" => guard::no_inline_waivers(ctx),
        "waiver-audit" => guard::waiver_audit(ctx),
        "escape-note" => guard::escape_note(ctx, args),
        "contract-lint" => spec::contract_lint(ctx),
        "vplan-lint" => spec::vplan_lint(ctx),
        "vplan-check" => spec::vplan_check(ctx, args),
        "gen-stub" => spec::gen_stub(ctx, args),
        "contract-check" => astcheck::contract_check(ctx),
        "single-domain-check" => astcheck::single_domain(ctx),
        "crossings" => astcheck::crossings(ctx, args),
        "hier" => astcheck::hier(ctx, args),
        "mutants" => mutants::mutants(ctx, args),
        "launch-brief" => guard::launch_brief(ctx),
        "wave-slice" => return None,
        t if NOT_BUILT.contains(&t) => tool_reply(
            2,
            "",
            format!(
                "`{t}` is not built in sv pack 0.1.0, so this gate stays closed (a missing check never passes). See README, \"Not in v0\"."
            ),
        ),
        "version" => tool_reply(0, format!("sv pack {}\n", env!("CARGO_PKG_VERSION")), ""),
        "tools" => tool_reply(
            0,
            TOOLS
                .iter()
                .map(|(n, built)| format!("{n}{}\n", if *built { "" } else { " (not built)" }))
                .collect::<String>(),
            "",
        ),
        "block" => match block(ctx) {
            Ok(b) => tool_reply(0, format!("{b}\n"), ""),
            Err(e) => tool_reply(2, "", e),
        },
        "evidence-list" => evidence_list(ctx),
        other => tool_reply(
            2,
            "",
            format!("the sv pack has no tool `{other}`; `prism pack run sv tools` lists them"),
        ),
    })
}

// ---------------------------------------------------------------------------------------------
// The block of a ticket
// ---------------------------------------------------------------------------------------------

/// Split `PRISM_OWNED_PATHS`: newline, comma, colon, semicolon or space separated.
fn owned_paths(ctx: &Ctx) -> Vec<String> {
    ctx.var("PRISM_OWNED_PATHS")
        .unwrap_or_default()
        .split(['\n', ',', ':', ';', ' ', '\t'])
        .map(|s| s.trim().trim_start_matches("./").to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The block a ticket owns, from `SV_BLOCK`, else from its owned paths (`rtl/<block>/**` and
/// the like), else the project's `top` from `.prism/sv/setup.toml`.
pub fn block(ctx: &Ctx) -> Result<String, String> {
    if let Some(b) = ctx.var("SV_BLOCK") {
        return if safe_name(&b) {
            Ok(b)
        } else {
            Err(format!("SV_BLOCK `{b}` is not a usable block name"))
        };
    }
    let mut found: Vec<String> = Vec::new();
    for p in owned_paths(ctx) {
        let parts: Vec<&str> = p.split('/').collect();
        if parts.len() >= 2 && matches!(parts[0], "rtl" | "tb" | "formal" | "spec") {
            let name = parts[1];
            if safe_name(name) && !found.iter().any(|f| f == name) {
                found.push(name.to_string());
            }
        }
    }
    // A ticket that owns several folders: prefer the one that is not `top`, so a block ticket
    // that also owns rtl/top/** for a wrapper still means its own block.
    if let Some(b) = found.iter().find(|b| *b != "top").or(found.first()) {
        return Ok(b.clone());
    }
    if let Some(text) = crate::util::read_text(&ctx.path(".prism/sv/setup.toml")) {
        if let Ok(t) = text.parse::<toml::Table>() {
            if let Some(top) = t
                .get("top")
                .and_then(|v| v.as_str())
                .filter(|t| safe_name(t))
            {
                return Ok(top.to_string());
            }
        }
    }
    Err(format!(
        "cannot tell which block this ticket owns: PRISM_OWNED_PATHS is `{}` and SV_BLOCK is not set. A block ticket owns rtl/<block>/**; a regression or sign-off ticket needs `top` in .prism/sv/setup.toml.",
        ctx.var("PRISM_OWNED_PATHS").unwrap_or_default()
    ))
}

/// `$SV_BUILD`, absolute.
pub fn build_dir(ctx: &Ctx, block: &str) -> PathBuf {
    match ctx.var("SV_BUILD") {
        Some(b) => ctx.path(&b),
        None => ctx.root.join("build/sv").join(block),
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn ticket_env(ctx: &Ctx) -> Value {
    let block = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let build = build_dir(ctx, &block);
    let _ = std::fs::create_dir_all(&build);
    let root = ctx.root.to_string_lossy().into_owned();
    let top = ctx.var("SV_TOP").unwrap_or_else(|| block.clone());
    let rtl_dir = format!("{root}/rtl/{block}");
    let vars: Vec<(&str, String)> = vec![
        ("SV_ROOT", root.clone()),
        ("SV_BLOCK", block.clone()),
        ("SV_TOP", top),
        (
            "SV_RTL_F",
            ctx.var("SV_RTL_F")
                .unwrap_or(format!("{rtl_dir}/{block}.f")),
        ),
        ("SV_STUB_F", format!("{rtl_dir}/{block}_stub.f")),
        ("SV_TB_F", format!("{root}/tb/{block}/{block}_tb.f")),
        ("SV_BUILD", build.to_string_lossy().into_owned()),
        (
            "SV_PACK",
            ctx.var("SV_PACK").unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }),
        ),
    ];
    let mut out = String::new();
    for (k, v) in &vars {
        // A caller-set SV_RTL_F wins (a seeded-bug copy of the RTL), the others are the ticket's.
        out.push_str(&format!("export {k}={}\n", shell_quote(v)));
    }
    out.push_str("export PATH=\"$SV_PACK/tools/bin:$PATH\"\n");
    tool_reply(0, out, "")
}

// ---------------------------------------------------------------------------------------------
// Evidence
// ---------------------------------------------------------------------------------------------

pub const EVIDENCE_DIR: &str = ".prism/sv/evidence";

/// Record the outcome of a check as `.prism/sv/evidence/<check>.json`.
pub fn write_evidence(ctx: &Ctx, check: &str, status: &str, detail: &str) {
    if !safe_name(check) {
        return;
    }
    let dir = ctx.root.join(EVIDENCE_DIR);
    if std::fs::create_dir_all(&dir).is_ok() {
        let body = json!({ "check": check, "status": status, "detail": detail });
        let _ = std::fs::write(
            dir.join(format!("{check}.json")),
            serde_json::to_vec_pretty(&body).unwrap_or_default(),
        );
    }
}

/// Reply of a checking tool: exit 0 and "passed", or exit 1 and "failed", evidence either way.
pub fn verdict(ctx: &Ctx, check: &str, problems: &[String], ok_text: String) -> Value {
    if problems.is_empty() {
        write_evidence(ctx, check, "passed", &ok_text);
        tool_reply(0, format!("{check}: {ok_text}\n"), "")
    } else {
        let first = problems.first().cloned().unwrap_or_default();
        write_evidence(
            ctx,
            check,
            "failed",
            &format!("{} problem(s); first: {first}", problems.len()),
        );
        let mut err = format!("{check}: {} problem(s)\n", problems.len());
        for p in problems.iter().take(30) {
            err.push_str(&format!("  - {p}\n"));
        }
        if problems.len() > 30 {
            err.push_str(&format!("  ... and {} more\n", problems.len() - 30));
        }
        tool_reply(1, "", err)
    }
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn skip(ctx: &Ctx, args: &[String]) -> Value {
    let Some(check) = args.first().filter(|c| safe_name(c)) else {
        return tool_reply(
            2,
            "",
            "usage: prism pack run sv skip <check> --reason \"...\"",
        );
    };
    let reason = flag_value(args, "--reason").unwrap_or("no reason given");
    write_evidence(ctx, check, "skipped", reason);
    tool_reply(0, format!("SKIPPED {check}: {reason}. The skip is listed in the launch brief and the sign-off checklist.\n"), "")
}

fn need(ctx: &Ctx, args: &[String]) -> Value {
    let Some(check) = args.first().filter(|c| safe_name(c)) else {
        return tool_reply(2, "", "usage: prism pack run sv need <check>");
    };
    let hint = match check.as_str() {
        "simulator" => "no simulator command is configured. Answer the sv setup question \"Command to compile and run a block's quick tests\" (and, for regressions, the smoke command).",
        "long-simulation" => "PRISM was told to run the long simulation but no command is configured. Answer the setup question \"Who runs the long simulation?\" with a command and a time limit, or choose to run it yourself.",
        "synthesis-and-sta" => "no synthesis-and-timing command is configured. Answer the sv setup question about synthesis with real constraints; sign-off waits for it.",
        other => return {
            write_evidence(ctx, other, "missing_tool", "a required tool is not configured");
            tool_reply(3, "", format!("`{other}` is required and is not configured. Run the sv setup interview again."))
        },
    };
    write_evidence(ctx, check, "missing_tool", hint);
    tool_reply(3, "", format!("MISSING TOOL `{check}`: {hint}\n"))
}

fn evidence_list(ctx: &Ctx) -> Value {
    let files = crate::util::list_files(&ctx.root.join(EVIDENCE_DIR), 500);
    let mut out = String::new();
    for f in files {
        if let Some(v) =
            crate::util::read_text(&f).and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            out.push_str(&format!(
                "{}: {} {}\n",
                v["check"].as_str().unwrap_or("?"),
                v["status"].as_str().unwrap_or("?"),
                v["detail"].as_str().unwrap_or("")
            ));
        }
    }
    tool_reply(0, out, "")
}
