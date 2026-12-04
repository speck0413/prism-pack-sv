//! The spec files of a block: `contract.toml`, `vplan.toml`, `uarch.md`, and the stub that is
//! generated from the contract.
//!
//! * contract.toml: `block`, `[[clocks]]`, `[[resets]]`, `[[ports]]`, `[[handshakes]]`,
//!   `[[synchronisers]]`, `[budget]`.
//! * vplan.toml: `[[items]]` with `id`, `requirement`, `method`, `name`, `stage`.
//! * uarch.md: numbered requirements, one per line, starting `R1`, `R2`, ...

use super::{block, verdict};
use crate::util::{is_hdl, list_files, read_text, tool_reply, Ctx};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub const METHODS: [&str; 6] = ["assert", "cover", "directed", "random", "formal", "review"];
pub const STAGES: [&str; 2] = ["block", "regression"];
const SYNC_KINDS: [&str; 5] = ["two_flop", "gray", "handshake", "async_fifo", "reset_sync"];

pub fn load_toml(ctx: &Ctx, rel: &str) -> Result<toml::Table, String> {
    let text =
        read_text(&ctx.path(rel)).ok_or_else(|| format!("{rel} is missing or unreadable"))?;
    text.parse::<toml::Table>()
        .map_err(|e| format!("{rel} is not valid TOML: {e}"))
}

fn ident_ok(s: &str) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn tables<'a>(t: &'a toml::Table, key: &str) -> Vec<&'a toml::Table> {
    t.get(key)
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_table()).collect())
        .unwrap_or_default()
}

fn s<'a>(t: &'a toml::Table, key: &str) -> Option<&'a str> {
    t.get(key)
        .and_then(|v| v.as_str())
        .filter(|v| !v.trim().is_empty())
}

/// Problems with a parsed contract (empty when it is complete).
pub fn check_contract(c: &toml::Table, dir_block: &str) -> Vec<String> {
    let mut p = Vec::new();
    match s(c, "block") {
        None => p.push("`block` is missing".into()),
        Some(b) if b != dir_block => p.push(format!(
            "`block` is `{b}` but the folder is spec/{dir_block}"
        )),
        Some(b) if !ident_ok(b) => p.push(format!("`block` `{b}` is not a module name")),
        _ => {}
    }
    let clocks = tables(c, "clocks");
    let resets = tables(c, "resets");
    let ports = tables(c, "ports");
    let clock_names: BTreeSet<&str> = clocks.iter().filter_map(|t| s(t, "name")).collect();
    let reset_names: BTreeSet<&str> = resets.iter().filter_map(|t| s(t, "name")).collect();
    if clocks.is_empty() {
        p.push("no [[clocks]]: every block names at least one clock".into());
    }
    for k in &clocks {
        if s(k, "name").is_none() {
            p.push("a [[clocks]] entry has no `name`".into());
        }
    }
    let no_reset = c.get("no_reset").and_then(|v| v.as_bool()).unwrap_or(false);
    if resets.is_empty() && !no_reset {
        p.push("no [[resets]] (write `no_reset = true` if the block has none, and say why in uarch.md)".into());
    }
    for r in &resets {
        let n = s(r, "name").unwrap_or("?");
        if !matches!(s(r, "polarity"), Some("low" | "high")) {
            p.push(format!("reset `{n}`: `polarity` must be `low` or `high`"));
        }
        if !matches!(s(r, "kind"), Some("async" | "sync")) {
            p.push(format!("reset `{n}`: `kind` must be `async` or `sync`"));
        }
    }
    if ports.is_empty() {
        p.push("no [[ports]]".into());
    }
    let mut seen = BTreeSet::new();
    for port in &ports {
        let Some(name) = s(port, "name") else {
            p.push("a [[ports]] entry has no `name`".into());
            continue;
        };
        if !ident_ok(name) {
            p.push(format!("port `{name}` is not an identifier"));
        }
        if !seen.insert(name) {
            p.push(format!("port `{name}` is listed twice"));
        }
        let dir = s(port, "dir").unwrap_or("");
        if !matches!(dir, "in" | "out" | "inout") {
            p.push(format!("port `{name}`: `dir` must be in, out or inout"));
        }
        match port.get("width").and_then(|v| v.as_integer()) {
            Some(w) if (1..=4096).contains(&w) => {}
            _ => p.push(format!(
                "port `{name}`: `width` must be an integer from 1 to 4096"
            )),
        }
        let is_ctl = clock_names.contains(name) || reset_names.contains(name);
        match s(port, "clock") {
            None if !is_ctl => p.push(format!(
                "port `{name}`: no `clock` domain (a clock name, `async` or `static`)"
            )),
            Some(d) if !matches!(d, "async" | "static") && !clock_names.contains(d) => p.push(
                format!("port `{name}`: clock domain `{d}` is not in [[clocks]]"),
            ),
            _ => {}
        }
        let clocked = s(port, "clock").is_some_and(|d| clock_names.contains(d));
        let has_rv = port.get("reset_value").is_some_and(|v| match v {
            toml::Value::String(t) => !t.trim().is_empty(),
            toml::Value::Integer(_) | toml::Value::Boolean(_) => true,
            _ => false,
        });
        if dir == "out" && clocked && !no_reset && !has_rv {
            p.push(format!("output `{name}` has no `reset_value`"));
        }
    }
    for cn in &clock_names {
        match ports.iter().find(|t| s(t, "name") == Some(cn)) {
            Some(t) if s(t, "dir") == Some("in") => {}
            _ => p.push(format!("clock `{cn}` is not an input port of the block")),
        }
    }
    for rn in &reset_names {
        match ports.iter().find(|t| s(t, "name") == Some(rn)) {
            Some(t) if s(t, "dir") == Some("in") => {}
            _ => p.push(format!("reset `{rn}` is not an input port of the block")),
        }
    }
    for h in tables(c, "handshakes") {
        if s(h, "protocol").is_none() {
            p.push("a [[handshakes]] entry has no `protocol`".into());
        }
        for sig in h
            .get("signals")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            if !seen.contains(sig) {
                p.push(format!("handshake signal `{sig}` is not a port"));
            }
        }
    }
    for sy in tables(c, "synchronisers") {
        let sig = s(sy, "signal").unwrap_or("?");
        if !matches!(s(sy, "kind"), Some(k) if SYNC_KINDS.contains(&k)) {
            p.push(format!(
                "synchroniser `{sig}`: `kind` must be one of {}",
                SYNC_KINDS.join(", ")
            ));
        }
        for end in ["from", "to"] {
            if !matches!(s(sy, end), Some(k) if clock_names.contains(k)) {
                p.push(format!(
                    "synchroniser `{sig}`: `{end}` must name a clock in [[clocks]]"
                ));
            }
        }
    }
    let budget = c.get("budget").and_then(|v| v.as_table());
    match budget {
        None => p.push("no [budget]: give `freq_mhz` and `area_kge`".into()),
        Some(b) => {
            let pos = |k: &str| {
                b.get(k)
                    .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
                    .is_some_and(|f| f > 0.0)
            };
            if !pos("freq_mhz") {
                p.push("[budget] `freq_mhz` must be a positive number".into());
            }
            if !pos("area_kge") && !pos("area_um2") {
                p.push("[budget] needs `area_kge` or `area_um2`".into());
            }
        }
    }
    p
}

pub fn contract_lint(ctx: &Ctx) -> Value {
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let rel = format!("spec/{b}/contract.toml");
    match load_toml(ctx, &rel) {
        Err(e) => verdict(ctx, "contract-lint", &[e], String::new()),
        Ok(c) => {
            let problems = check_contract(&c, &b);
            let n = tables(&c, "ports").len();
            verdict(
                ctx,
                "contract-lint",
                &problems,
                format!("{rel} is complete ({n} ports)"),
            )
        }
    }
}

// --- the plan ------------------------------------------------------------------------------

fn requirement_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^\s*(?:[-*]\s*)?(?:\*\*)?(R\d+)(?:\*\*)?(?:[:.)\s]|$)").expect("fixed pattern")
    })
}

/// Requirement ids (`R1`, `R2`...) numbered in uarch.md.
pub fn requirements(uarch: &str) -> BTreeSet<String> {
    uarch
        .lines()
        .filter_map(|l| requirement_re().captures(l).map(|c| c[1].to_string()))
        .collect()
}

/// The plan items of a block: (id, requirement, method, name, stage).
pub struct Item {
    pub id: String,
    pub requirement: String,
    pub method: String,
    pub name: String,
    pub stage: String,
}

pub fn items(plan: &toml::Table) -> Vec<Item> {
    tables(plan, "items")
        .iter()
        .map(|t| Item {
            id: s(t, "id").unwrap_or("").to_string(),
            requirement: s(t, "requirement").unwrap_or("").to_string(),
            method: s(t, "method").unwrap_or("").to_string(),
            name: s(t, "name").unwrap_or("").to_string(),
            stage: s(t, "stage").unwrap_or("").to_string(),
        })
        .collect()
}

pub fn vplan_lint(ctx: &Ctx) -> Value {
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let plan = match load_toml(ctx, &format!("spec/{b}/vplan.toml")) {
        Ok(p) => p,
        Err(e) => return verdict(ctx, "vplan-lint", &[e], String::new()),
    };
    let Some(uarch) = read_text(&ctx.path(&format!("spec/{b}/uarch.md"))) else {
        return verdict(
            ctx,
            "vplan-lint",
            &[format!("spec/{b}/uarch.md is missing")],
            String::new(),
        );
    };
    let reqs = requirements(&uarch);
    let its = items(&plan);
    let mut p = Vec::new();
    if reqs.is_empty() {
        p.push("uarch.md has no numbered requirements (lines starting R1, R2, ...)".to_string());
    }
    if its.is_empty() {
        p.push("vplan.toml has no [[items]]".to_string());
    }
    let mut ids = BTreeSet::new();
    let mut covered = BTreeSet::new();
    for it in &its {
        if it.id.is_empty() || !ids.insert(it.id.clone()) {
            p.push(format!("plan item id `{}` is empty or repeated", it.id));
        }
        if !reqs.contains(&it.requirement) {
            p.push(format!(
                "item {}: requirement `{}` is not in uarch.md",
                it.id, it.requirement
            ));
        } else {
            covered.insert(it.requirement.clone());
        }
        if !METHODS.contains(&it.method.as_str()) {
            p.push(format!(
                "item {}: `method` must be one of {}",
                it.id,
                METHODS.join(", ")
            ));
        }
        if it.method != "review" && !ident_ok(&it.name) {
            p.push(format!(
                "item {}: `name` must be the identifier of the assertion, cover point or test",
                it.id
            ));
        }
        if !STAGES.contains(&it.stage.as_str()) {
            p.push(format!(
                "item {}: `stage` must be block or regression",
                it.id
            ));
        }
    }
    for r in reqs.difference(&covered) {
        p.push(format!(
            "requirement {r} has no plan item: it would never be verified"
        ));
    }
    verdict(
        ctx,
        "vplan-lint",
        &p,
        format!("{} requirement(s), {} plan item(s)", reqs.len(), its.len()),
    )
}

/// `--stage bench|block|regression`: every named assertion, cover point or test of the plan
/// exists, as a whole word, in the bench files.
pub fn vplan_check(ctx: &Ctx, args: &[String]) -> Value {
    let stage = super::flag_value(args, "--stage").unwrap_or("block");
    if !matches!(stage, "bench" | "block" | "regression") {
        return tool_reply(
            2,
            "",
            "usage: prism pack run sv vplan-check --stage bench|block|regression",
        );
    }
    let blocks: Vec<String> = if stage == "regression" {
        let mut v: Vec<String> = std::fs::read_dir(ctx.root.join("spec"))
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().join("vplan.toml").is_file())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    } else {
        match block(ctx) {
            Ok(b) => vec![b],
            Err(e) => return tool_reply(2, "", e),
        }
    };
    if blocks.is_empty() {
        return verdict(
            ctx,
            "vplan-check",
            &["no spec/<block>/vplan.toml was found".to_string()],
            String::new(),
        );
    }
    let mut p = Vec::new();
    let mut checked = 0usize;
    for b in &blocks {
        let plan = match load_toml(ctx, &format!("spec/{b}/vplan.toml")) {
            Ok(t) => t,
            Err(e) => {
                p.push(e);
                continue;
            }
        };
        let mut corpus = String::new();
        let roots: Vec<String> = if stage == "regression" {
            vec!["tb".into(), "formal".into(), "verif".into()]
        } else {
            vec![format!("tb/{b}"), format!("formal/{b}")]
        };
        for r in roots {
            for f in list_files(&ctx.root.join(r), 5000) {
                if is_hdl(&f)
                    || matches!(
                        f.extension().and_then(|e| e.to_str()),
                        Some("py" | "sva" | "tcl" | "sby" | "list" | "toml")
                    )
                {
                    if let Some(t) = read_text(&f) {
                        corpus.push_str(&t);
                        corpus.push('\n');
                    }
                }
            }
        }
        for it in items(&plan) {
            let wanted = match stage {
                "regression" => true,
                _ => it.stage == "block",
            };
            if !wanted || it.method == "review" {
                continue;
            }
            checked += 1;
            if !has_word(&corpus, &it.name) {
                p.push(format!(
                    "{b}: plan item {} ({}) names `{}`, which is not in the bench",
                    it.id, it.method, it.name
                ));
            }
        }
    }
    verdict(
        ctx,
        "vplan-check",
        &p,
        format!("{checked} named item(s) found in the bench (stage {stage})"),
    )
}

pub fn has_word(text: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let b = text.as_bytes();
    let w = word.as_bytes();
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut from = 0;
    while let Some(pos) = text[from..].find(word) {
        let i = from + pos;
        let before_ok = i == 0 || !is_word(b[i - 1]);
        let after_ok = i + w.len() >= b.len() || !is_word(b[i + w.len()]);
        if before_ok && after_ok {
            return true;
        }
        from = i + 1;
    }
    false
}

// --- the stub ------------------------------------------------------------------------------

/// The empty stub of a block: its ports exactly as the contract lists them, outputs tied to 0.
pub fn stub_text(c: &toml::Table, block: &str) -> String {
    let ports = tables(c, "ports");
    let mut lines = Vec::new();
    for port in &ports {
        let name = s(port, "name").unwrap_or("?");
        let w = port.get("width").and_then(|v| v.as_integer()).unwrap_or(1);
        let range = if w > 1 {
            format!("[{}:0] ", w - 1)
        } else {
            String::new()
        };
        let kind = match s(port, "dir") {
            Some("out") => "output logic",
            Some("inout") => "inout  wire ",
            _ => "input  logic",
        };
        lines.push(format!("    {kind} {range}{name}"));
    }
    let mut body = String::new();
    for port in &ports {
        if s(port, "dir") == Some("out") {
            body.push_str(&format!(
                "  assign {} = '0;\n",
                s(port, "name").unwrap_or("?")
            ));
        }
    }
    format!(
        "// Generated by `prism pack run sv gen-stub` from spec/{block}/contract.toml. Do not edit.\n// The empty design: the bench must fail against it.\nmodule {block} (\n{}\n);\n{body}endmodule\n",
        lines.join(",\n")
    )
}

pub fn gen_stub(ctx: &Ctx, args: &[String]) -> Value {
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let check_only = args.iter().any(|a| a == "--check");
    let c = match load_toml(ctx, &format!("spec/{b}/contract.toml")) {
        Ok(c) => c,
        Err(e) => return tool_reply(1, "", e),
    };
    let problems = check_contract(&c, &b);
    if !problems.is_empty() {
        return verdict(ctx, "gen-stub", &problems, String::new());
    }
    let stub = stub_text(&c, &b);
    let stub_rel = format!("rtl/{b}/{b}_stub.sv");
    let list_rel = format!("rtl/{b}/{b}_stub.f");
    let list_text = format!("{stub_rel}\n");
    if check_only {
        let mut p = Vec::new();
        if read_text(&ctx.path(&stub_rel)).as_deref() != Some(stub.as_str()) {
            p.push(format!("{stub_rel} is missing or does not match the contract (run `prism pack run sv gen-stub`)"));
        }
        if read_text(&ctx.path(&list_rel)).as_deref() != Some(list_text.as_str()) {
            p.push(format!("{list_rel} is missing or wrong"));
        }
        return verdict(
            ctx,
            "gen-stub",
            &p,
            format!("{stub_rel} matches the contract"),
        );
    }
    let _ = std::fs::create_dir_all(ctx.root.join(format!("rtl/{b}")));
    for (rel, text) in [(&stub_rel, &stub), (&list_rel, &list_text)] {
        if let Err(e) = std::fs::write(ctx.path(rel), text) {
            return tool_reply(1, "", format!("cannot write {rel}: {e}"));
        }
    }
    tool_reply(0, format!("wrote {stub_rel} and {list_rel}\n"), "")
}
