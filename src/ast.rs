//! Reads the JSON that `slang --ast-json` writes. Only what the pack tools need: modules, their
//! ports and instances, and for every clocked block its clock, the variables it assigns and
//! the variables it reads.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    /// `in`, `out` or `inout`.
    pub dir: String,
    /// `None` when the width cannot be read from the type (a struct, an interface).
    pub width: Option<u32>,
    pub type_text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Flop {
    pub clock: String,
    /// Names of the other edge events (asynchronous resets).
    pub async_events: Vec<String>,
    /// Each assignment of the block: the variable written and everything that decides or feeds
    /// it (the right-hand side and the conditions around it).
    pub edges: Vec<(String, BTreeSet<String>)>,
}

#[derive(Debug, Clone, Default)]
pub struct Module {
    /// The module's own name.
    pub name: String,
    /// The instance name for a top-level instance or a child.
    pub instance: String,
    pub ports: Vec<Port>,
    pub flops: Vec<Flop>,
    pub children: Vec<Module>,
}

/// Name of a `symbol` field: `"4739773969960 clk_a"` is `clk_a`.
fn symbol_name(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    s.split_once(' ').map(|(_, n)| n.to_string())
}

/// Width of a type such as `logic[7:0]` or `logic`. Packed ranges multiply.
pub fn type_width(t: &str) -> Option<u32> {
    let base = t.split('[').next().unwrap_or(t).trim();
    if !matches!(base, "logic" | "bit" | "reg" | "wire" | "") {
        return None;
    }
    let mut width = 1u32;
    let mut rest = &t[base.len()..];
    while let Some(open) = rest.find('[') {
        let close = rest[open..].find(']')? + open;
        let (a, b) = rest[open + 1..close].split_once(':')?;
        let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        width = width.checked_mul(((a - b).abs() + 1) as u32)?;
        rest = &rest[close + 1..];
    }
    Some(width)
}

fn collect_names(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some("NamedValue") {
                if let Some(n) = map.get("symbol").and_then(symbol_name) {
                    out.insert(n);
                }
            }
            for (k, child) in map {
                if k != "symbol" {
                    collect_names(child, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|c| collect_names(c, out)),
        _ => {}
    }
}

/// Collect assignments with the conditions that guard them.
fn collect_assignments(
    v: &Value,
    ctx: &BTreeSet<String>,
    edges: &mut Vec<(String, BTreeSet<String>)>,
) {
    match v {
        Value::Object(map) => {
            let kind = map.get("kind").and_then(Value::as_str);
            if kind == Some("Assignment") {
                let mut lefts = BTreeSet::new();
                if let Some(l) = map.get("left") {
                    collect_names(l, &mut lefts);
                }
                let mut reads = ctx.clone();
                if let Some(r) = map.get("right") {
                    collect_names(r, &mut reads);
                }
                for l in lefts {
                    edges.push((l, reads.clone()));
                }
                return;
            }
            let mut inner = ctx.clone();
            if kind == Some("Conditional") {
                if let Some(c) = map.get("conditions") {
                    collect_names(c, &mut inner);
                }
            }
            if kind == Some("Case") {
                if let Some(c) = map.get("expr") {
                    collect_names(c, &mut inner);
                }
            }
            for (k, child) in map {
                if !matches!(k.as_str(), "conditions" | "timing") {
                    collect_assignments(child, &inner, edges);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|c| collect_assignments(c, ctx, edges)),
        _ => {}
    }
}

fn flop_of(block: &Value) -> Option<Flop> {
    let kind = block.get("procedureKind").and_then(Value::as_str)?;
    if !matches!(kind, "AlwaysFF" | "Always") {
        return None;
    }
    let body = block.get("body")?;
    let timing = body.get("timing")?;
    let events: Vec<&Value> = match timing.get("kind").and_then(Value::as_str) {
        Some("EventList") => timing.get("events")?.as_array()?.iter().collect(),
        Some("SignalEvent") => vec![timing],
        _ => return None,
    };
    let mut names = Vec::new();
    for e in &events {
        let edge = e.get("edge").and_then(Value::as_str).unwrap_or("None");
        if edge == "None" {
            return None; // a level-sensitive `always @(a or b)` is combinational
        }
        names.push(
            e.get("expr")
                .and_then(|x| x.get("symbol"))
                .and_then(symbol_name)?,
        );
    }
    let (clock, rest) = names.split_first()?;
    let mut flop = Flop {
        clock: clock.clone(),
        async_events: rest.to_vec(),
        ..Default::default()
    };
    collect_assignments(body.get("stmt")?, &BTreeSet::new(), &mut flop.edges);
    Some(flop)
}

fn module_of(instance: &Value) -> Option<Module> {
    let body = instance.get("body")?;
    let mut m = Module {
        name: body.get("name").and_then(Value::as_str)?.to_string(),
        instance: instance
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        ..Default::default()
    };
    for member in body.get("members")?.as_array()? {
        match member.get("kind").and_then(Value::as_str) {
            Some("Port") => {
                let type_text = member
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                m.ports.push(Port {
                    name: member
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    dir: match member.get("direction").and_then(Value::as_str) {
                        Some("In") => "in",
                        Some("Out") => "out",
                        _ => "inout",
                    }
                    .to_string(),
                    width: type_width(&type_text),
                    type_text,
                });
            }
            Some("ProceduralBlock") => m.flops.extend(flop_of(member)),
            Some("Instance") => m.children.extend(module_of(member)),
            Some("GenerateBlock" | "GenerateBlockArray") => {
                // Generated instances and flops are found one level down.
                if let Some(arr) = member.get("members").and_then(Value::as_array) {
                    for g in arr {
                        match g.get("kind").and_then(Value::as_str) {
                            Some("Instance") => m.children.extend(module_of(g)),
                            Some("ProceduralBlock") => m.flops.extend(flop_of(g)),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Some(m)
}

/// The top-level modules of an AST JSON document.
pub fn parse(text: &str) -> Result<Vec<Module>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let members = v
        .get("design")
        .and_then(|d| d.get("members"))
        .and_then(Value::as_array)
        .ok_or("no design.members in the file (is it `slang --ast-json` output?)")?;
    let tops: Vec<Module> = members
        .iter()
        .filter(|m| m.get("kind").and_then(Value::as_str) == Some("Instance"))
        .filter_map(module_of)
        .collect();
    if tops.is_empty() {
        return Err("the file has no top-level module".into());
    }
    Ok(tops)
}

impl Module {
    /// This module and all its descendants.
    pub fn all(&self) -> Vec<&Module> {
        let mut out = vec![self];
        for c in &self.children {
            out.extend(c.all());
        }
        out
    }

    /// Distinct clock names of the module's own flops.
    pub fn clocks(&self) -> BTreeSet<String> {
        self.flops.iter().map(|f| f.clock.clone()).collect()
    }

    /// Distinct asynchronous-reset names of the module's own flops.
    pub fn async_resets(&self) -> BTreeSet<String> {
        self.flops
            .iter()
            .flat_map(|f| f.async_events.iter().cloned())
            .collect()
    }
}

/// Crossings found inside one module: a flop in clock domain `to` reads a variable that is
/// assigned in a flop of another clock `from`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Crossing {
    pub module: String,
    pub signal: String,
    pub from: String,
    pub to: String,
    /// The variable the crossing signal is sampled into.
    pub into: String,
}

pub fn crossings(m: &Module) -> Vec<Crossing> {
    let mut domain: BTreeMap<&str, &str> = BTreeMap::new();
    for f in &m.flops {
        for (a, _) in &f.edges {
            domain.insert(a.as_str(), f.clock.as_str());
        }
    }
    let mut out = BTreeSet::new();
    for f in &m.flops {
        for (into, reads) in &f.edges {
            for r in reads {
                if let Some(from) = domain.get(r.as_str()) {
                    if *from != f.clock {
                        out.insert(Crossing {
                            module: m.name.clone(),
                            signal: r.clone(),
                            from: (*from).to_string(),
                            to: f.clock.clone(),
                            into: into.clone(),
                        });
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}
