//! Checks that read the elaborated design (`$SV_BUILD/ast.json`, written by the default slang
//! elaboration with `--ast-json`): the port list against the contract, one clock and one reset,
//! clock-domain crossings, and the hierarchy.
//!
//! These checks are structural and per module: a crossing is a flop in one clock domain that
//! reads a variable assigned in a flop of another domain inside the same module. A signal that
//! travels through a port into another module is not followed in this version.

use super::spec::{check_contract, load_toml};
use super::{block, build_dir, verdict};
use crate::ast::{self, Module};
use crate::util::{read_text, tool_reply, Ctx};
use serde_json::Value;

fn load_ast(ctx: &Ctx, b: &str) -> Result<Vec<Module>, String> {
    let path = ctx
        .var("SV_AST_JSON")
        .map(|p| ctx.path(&p))
        .unwrap_or_else(|| build_dir(ctx, b).join("ast.json"));
    let text = read_text(&path).ok_or_else(|| {
        format!(
            "no elaborated design at {}. The elaboration step must write it (the bundled slang script passes --ast-json); with your own elaboration command add `--ast-json $SV_BUILD/ast.json` through slang, or set SV_AST_JSON.",
            path.display()
        )
    })?;
    ast::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn find<'a>(tops: &'a [Module], name: &str) -> Option<&'a Module> {
    tops.iter().flat_map(|t| t.all()).find(|m| m.name == name)
}

pub fn contract_check(ctx: &Ctx) -> Value {
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let contract = match load_toml(ctx, &format!("spec/{b}/contract.toml")) {
        Ok(c) => c,
        Err(e) => return verdict(ctx, "contract-check", &[e], String::new()),
    };
    let mut problems = check_contract(&contract, &b);
    if !problems.is_empty() {
        return verdict(ctx, "contract-check", &problems, String::new());
    }
    let tops = match load_ast(ctx, &b) {
        Ok(t) => t,
        Err(e) => return verdict(ctx, "contract-check", &[e], String::new()),
    };
    let Some(module) = find(&tops, &b) else {
        return verdict(
            ctx,
            "contract-check",
            &[format!("the elaborated design has no module `{b}`")],
            String::new(),
        );
    };
    let ports = contract
        .get("ports")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for p in &ports {
        let name = p.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let dir = p.get("dir").and_then(|v| v.as_str()).unwrap_or("");
        let width = p.get("width").and_then(|v| v.as_integer()).unwrap_or(0) as u32;
        match module.ports.iter().find(|m| m.name == name) {
            None => problems.push(format!("contract port `{name}` is not on module {b}")),
            Some(m) => {
                if m.dir != dir {
                    problems.push(format!(
                        "port `{name}`: the contract says {dir}, the RTL has {}",
                        m.dir
                    ));
                }
                match m.width {
                    Some(w) if w == width => {}
                    Some(w) => problems.push(format!("port `{name}`: the contract says {width} bit(s), the RTL has {w}")),
                    None => problems.push(format!(
                        "port `{name}`: the width of type `{}` cannot be read, so it cannot be compared with the contract",
                        m.type_text
                    )),
                }
            }
        }
    }
    for m in &module.ports {
        if !ports
            .iter()
            .any(|p| p.get("name").and_then(|v| v.as_str()) == Some(m.name.as_str()))
        {
            problems.push(format!(
                "module {b} has port `{}`, which the contract does not list",
                m.name
            ));
        }
    }
    verdict(
        ctx,
        "contract-check",
        &problems,
        format!(
            "module {b} has exactly the contract's {} port(s)",
            ports.len()
        ),
    )
}

pub fn single_domain(ctx: &Ctx) -> Value {
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let mut problems = Vec::new();
    if let Ok(c) = load_toml(ctx, &format!("spec/{b}/contract.toml")) {
        let n = c
            .get("clocks")
            .and_then(|v| v.as_array())
            .map_or(0, |a| a.len());
        let r = c
            .get("resets")
            .and_then(|v| v.as_array())
            .map_or(0, |a| a.len());
        if n > 1 || r > 1 {
            problems.push(format!(
                "the contract declares {n} clock(s) and {r} reset(s): the block belongs in sv-block-mc, where CDC and RDC are checked"
            ));
        }
    }
    let tops = match load_ast(ctx, &b) {
        Ok(t) => t,
        Err(e) => {
            problems.push(e);
            return verdict(ctx, "single-domain-check", &problems, String::new());
        }
    };
    let Some(module) = find(&tops, &b) else {
        problems.push(format!("the elaborated design has no module `{b}`"));
        return verdict(ctx, "single-domain-check", &problems, String::new());
    };
    for m in module.all() {
        let clocks = m.clocks();
        let resets = m.async_resets();
        if clocks.len() > 1 {
            problems.push(format!(
                "module {}: flops are clocked by {} different clocks ({})",
                m.name,
                clocks.len(),
                join(&clocks)
            ));
        }
        if resets.len() > 1 {
            problems.push(format!(
                "module {}: {} different asynchronous resets ({})",
                m.name,
                resets.len(),
                join(&resets)
            ));
        }
    }
    let clocks = module.clocks();
    let text = format!(
        "proven from the elaborated design: one clock ({}) and at most one asynchronous reset ({}); CDC does not apply",
        join(&clocks),
        join(&module.async_resets())
    );
    let reply = verdict(ctx, "single-domain-check", &problems, text.clone());
    if problems.is_empty() {
        // Not a pass of a CDC tool: the evidence says "not applicable", with the proof.
        super::write_evidence(ctx, "single-domain-check", "not_applicable", &text);
    }
    reply
}

fn join(set: &std::collections::BTreeSet<String>) -> String {
    if set.is_empty() {
        "none".into()
    } else {
        set.iter().cloned().collect::<Vec<_>>().join(", ")
    }
}

/// `crossings [--require-approved]`: list every crossing; with the flag, fail until each one is
/// declared as a synchroniser in the contract or approved by a person in
/// `waivers/crossings.toml`.
pub fn crossings(ctx: &Ctx, args: &[String]) -> Value {
    let b = match block(ctx) {
        Ok(b) => b,
        Err(e) => return tool_reply(2, "", e),
    };
    let strict = args.iter().any(|a| a == "--require-approved");
    let tops = match load_ast(ctx, &b) {
        Ok(t) => t,
        Err(e) => return verdict(ctx, "crossings", &[e], String::new()),
    };
    let Some(module) = find(&tops, &b) else {
        return verdict(
            ctx,
            "crossings",
            &[format!("the elaborated design has no module `{b}`")],
            String::new(),
        );
    };
    let contract = load_toml(ctx, &format!("spec/{b}/contract.toml")).ok();
    let list = |t: Option<&toml::Table>, key: &str| -> Vec<toml::Table> {
        t.and_then(|t| t.get(key))
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_table().cloned()).collect())
            .unwrap_or_default()
    };
    let declared = list(contract.as_ref(), "synchronisers");
    let waivers = load_toml(ctx, "waivers/crossings.toml").ok();
    let approved = list(waivers.as_ref(), "approved");
    let field =
        |t: &toml::Table, k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    let mut total = 0usize;
    for m in module.all() {
        for c in ast::crossings(m) {
            total += 1;
            let is_declared = declared.iter().any(|d| {
                field(d, "signal") == c.signal
                    && field(d, "from") == c.from
                    && field(d, "to") == c.to
            });
            let is_approved = approved.iter().any(|a| {
                field(a, "module") == c.module
                    && field(a, "signal") == c.signal
                    && field(a, "from") == c.from
                    && field(a, "to") == c.to
                    && !field(a, "by").is_empty()
                    && !field(a, "reason").is_empty()
            });
            let state = if is_declared {
                "declared"
            } else if is_approved {
                "approved"
            } else {
                "UNAPPROVED"
            };
            lines.push(format!(
                "{}: {} {} -> {} (into {}): {state}",
                c.module, c.signal, c.from, c.to, c.into
            ));
            if state == "UNAPPROVED" {
                problems.push(format!(
                    "crossing {} from {} to {} in {} (into {}) is neither a declared synchroniser nor approved in waivers/crossings.toml",
                    c.signal, c.from, c.to, c.module, c.into
                ));
            }
        }
    }
    let build = build_dir(ctx, &b);
    let _ = std::fs::create_dir_all(&build);
    let _ = std::fs::write(
        build.join("crossings.txt"),
        format!("{}\n", lines.join("\n")),
    );
    if !strict {
        return tool_reply(
            0,
            format!("{total} crossing(s)\n{}\n", lines.join("\n")),
            "",
        );
    }
    verdict(
        ctx,
        "crossings",
        &problems,
        format!("{total} crossing(s), each declared or approved"),
    )
}

/// `hier [json]`: instances with their ports.
pub fn hier(ctx: &Ctx, args: &[String]) -> Value {
    let b = block(ctx).unwrap_or_default();
    let path = args
        .first()
        .map(|p| ctx.path(p))
        .unwrap_or_else(|| build_dir(ctx, &b).join("ast.json"));
    let Some(text) = read_text(&path) else {
        return tool_reply(
            1,
            "",
            format!(
                "no elaborated design at {}; elaborate first",
                path.display()
            ),
        );
    };
    let tops = match ast::parse(&text) {
        Ok(t) => t,
        Err(e) => return tool_reply(1, "", e),
    };
    fn walk(m: &Module, depth: usize, out: &mut String) {
        let pad = "  ".repeat(depth);
        out.push_str(&format!(
            "{pad}{} : {}\n",
            if m.instance.is_empty() {
                &m.name
            } else {
                &m.instance
            },
            m.name
        ));
        for p in &m.ports {
            let w = p.width.map_or(p.type_text.clone(), |w| format!("[{}]", w));
            out.push_str(&format!("{pad}  {} {} {w}\n", p.dir, p.name));
        }
        for c in &m.children {
            walk(c, depth + 1, out);
        }
    }
    let mut out = String::new();
    for t in &tops {
        walk(t, 0, &mut out);
    }
    tool_reply(0, out, "")
}
