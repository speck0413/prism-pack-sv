//! `mutants --count N --out DIR`: copies of the block's RTL, each with one small seeded bug,
//! so the flow can ask "does the bench catch it?". The choice is deterministic. A mutant may be
//! equivalent to the original (the bench then rightly cannot catch it); the flow elaborates each
//! one first, and a person is called in after three failed rounds.

use super::{block, verdict};
use crate::util::{read_text, safe_name, tool_reply, Ctx};
use serde_json::Value;
use std::path::PathBuf;

struct Site {
    file: usize,
    line: usize,
    col: usize,
    from: String,
    to: String,
}

/// Mutation operators: (text found, text put in its place). Spaces keep `<=` assignments and
/// `++` out of reach.
const SWAPS: [(&str, &str); 10] = [
    (" + ", " - "),
    (" - ", " + "),
    (" == ", " != "),
    (" != ", " == "),
    (" && ", " || "),
    (" || ", " && "),
    (" & ", " | "),
    (" | ", " & "),
    (" > ", " >= "),
    (" < ", " <= "),
];

fn code_part(line: &str) -> &str {
    line.split("//").next().unwrap_or("")
}

fn skippable(line: &str) -> bool {
    let t = line.trim_start();
    t.is_empty()
        || t.starts_with("//")
        || t.starts_with("/*")
        || t.starts_with('*')
        || [
            "input",
            "output",
            "inout",
            "parameter",
            "localparam",
            "module",
            "endmodule",
            "import",
            "`",
        ]
        .iter()
        .any(|k| t.starts_with(k))
}

fn sites(files: &[(PathBuf, String)]) -> Vec<Site> {
    let mut out = Vec::new();
    for (fi, (_, text)) in files.iter().enumerate() {
        for (li, line) in text.lines().enumerate() {
            if skippable(line) {
                continue;
            }
            let code = code_part(line);
            for (from, to) in SWAPS {
                // `<` and `>` swaps only inside a condition, never an assignment arrow.
                if (from == " < " || from == " > ")
                    && !(code.contains("if") || code.contains('?') || code.contains("while"))
                {
                    continue;
                }
                if let Some(col) = code.find(from) {
                    out.push(Site {
                        file: fi,
                        line: li,
                        col,
                        from: from.into(),
                        to: to.into(),
                    });
                }
            }
            // A sized decimal literal moves by one: 4'd3 -> 4'd4.
            if let Some(pos) = code.find("'d") {
                let digits: String = code[pos + 2..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                let width: String = code[..pos]
                    .chars()
                    .rev()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                if let (Ok(v), Ok(w)) = (digits.parse::<u64>(), width.parse::<u32>()) {
                    let max = if w >= 63 { u64::MAX } else { (1u64 << w) - 1 };
                    let nv = if v < max { v + 1 } else { v.saturating_sub(1) };
                    if nv != v {
                        let from = format!("'d{digits}");
                        out.push(Site {
                            file: fi,
                            line: li,
                            col: pos,
                            from: from.clone(),
                            to: format!("'d{nv}"),
                        });
                    }
                }
            }
        }
    }
    out
}

/// Read a filelist: file paths (relative to the project) and the option lines kept as they are.
fn read_filelist(ctx: &Ctx, list: &str) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let text = read_text(&ctx.path(list)).ok_or_else(|| format!("filelist {list} is missing"))?;
    let mut files = Vec::new();
    let mut options = Vec::new();
    for l in text.lines() {
        let t = l.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with('#') {
            continue;
        }
        if t.starts_with('+') || t.starts_with('-') {
            options.push(t.to_string());
        } else {
            files.push(ctx.path(t));
        }
    }
    if files.is_empty() {
        return Err(format!("filelist {list} names no source file"));
    }
    Ok((files, options))
}

pub fn mutants(ctx: &Ctx, args: &[String]) -> Value {
    let count: usize = super::flag_value(args, "--count")
        .and_then(|c| c.parse().ok())
        .unwrap_or(3)
        .clamp(1, 20);
    let Some(out) = super::flag_value(args, "--out") else {
        return tool_reply(
            2,
            "",
            "usage: prism pack run sv mutants --count N --out DIR",
        );
    };
    let b = block(ctx).unwrap_or_default();
    let list = ctx
        .var("SV_RTL_F")
        .unwrap_or_else(|| format!("rtl/{b}/{b}.f"));
    let (paths, options) = match read_filelist(ctx, &list) {
        Ok(x) => x,
        Err(e) => return verdict(ctx, "mutants", &[e], String::new()),
    };
    let mut files = Vec::new();
    for p in paths {
        match read_text(&p) {
            Some(t) => files.push((p, t)),
            None => {
                return verdict(
                    ctx,
                    "mutants",
                    &[format!("{} is missing", p.display())],
                    String::new(),
                )
            }
        }
    }
    let all = sites(&files);
    if all.is_empty() {
        return verdict(
            ctx,
            "mutants",
            &["the RTL has no line a bug can be seeded into (is it empty?)".to_string()],
            String::new(),
        );
    }
    // Evenly spaced sites, on different lines.
    let mut chosen: Vec<&Site> = Vec::new();
    for k in 0..all.len() {
        if chosen.len() == count {
            break;
        }
        let s = &all[(k * all.len() / count.max(1) + k / count.max(1)) % all.len()];
        if !chosen.iter().any(|c| c.file == s.file && c.line == s.line) {
            chosen.push(s);
        }
    }
    for s in &all {
        if chosen.len() == count {
            break;
        }
        if !chosen.iter().any(|c| c.file == s.file && c.line == s.line) {
            chosen.push(s);
        }
    }
    let out_dir = ctx.path(out);
    let mut problems = Vec::new();
    if chosen.len() < count {
        problems.push(format!(
            "only {} distinct place(s) to seed a bug, {count} were asked for",
            chosen.len()
        ));
    }
    for (n, site) in chosen.iter().enumerate() {
        let dir = out_dir.join((n + 1).to_string());
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() {
            problems.push(format!("cannot create {}", dir.display()));
            continue;
        }
        let mut list_text = String::new();
        let mut description = String::new();
        for (fi, (path, text)) in files.iter().enumerate() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !safe_name(
                name.trim_end_matches(".sv")
                    .trim_end_matches(".v")
                    .trim_end_matches(".svh"),
            ) && name.is_empty()
            {
                continue;
            }
            let body = if fi == site.file {
                let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
                let l = &mut lines[site.line];
                let at = site.col;
                l.replace_range(at..at + site.from.len(), &site.to);
                description = format!(
                    "{}:{}: `{}` -> `{}`",
                    path.strip_prefix(&ctx.root).unwrap_or(path).display(),
                    site.line + 1,
                    site.from.trim(),
                    site.to.trim()
                );
                lines.join("\n") + "\n"
            } else {
                text.clone()
            };
            let target = dir.join(&name);
            if std::fs::write(&target, body).is_err() {
                problems.push(format!("cannot write {}", target.display()));
            }
            list_text.push_str(&format!("{}\n", target.display()));
        }
        for o in &options {
            list_text.push_str(&format!("{o}\n"));
        }
        let _ = std::fs::write(dir.join("rtl.f"), list_text);
        let _ = std::fs::write(dir.join("DESCRIPTION"), format!("{description}\n"));
    }
    let mut summary = String::new();
    for n in 1..=chosen.len() {
        if let Some(d) = read_text(&out_dir.join(n.to_string()).join("DESCRIPTION")) {
            summary.push_str(&format!("{n}: {d}"));
        }
    }
    let reply = verdict(
        ctx,
        "mutants",
        &problems,
        format!("{} mutant(s) in {}", chosen.len(), out_dir.display()),
    );
    if problems.is_empty() {
        if let Some(o) = reply.get("stdout").and_then(Value::as_str) {
            return tool_reply(0, format!("{o}{summary}"), "");
        }
    }
    reply
}
