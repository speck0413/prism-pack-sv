//! `detect`: how sure the pack is that a folder is an RTL (SystemVerilog) project.
//!
//! The signals are R1 to R11 of PRISM's detection spec. The walk is bounded (40,000 paths, depth
//! 8, 24 file probes of 32 KiB) and breadth first, so shallow manifests are always seen. The
//! reply never lowers PRISM's own score: PRISM keeps the higher of the two.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 40_000;
const MAX_DEPTH: usize = 8;
const MAX_PROBES: usize = 24;
const PROBE_BYTES: usize = 32 * 1024;

const VENDOR_DIRS: [&str; 12] = [
    "third_party",
    "vendor",
    "external",
    "extern",
    "deps",
    "submodules",
    "node_modules",
    ".git",
    ".prism",
    "target",
    "build",
    "__pycache__",
];

const SOURCE_EXTS: [&str; 14] = [
    "rs", "ts", "tsx", "js", "jsx", "py", "go", "c", "h", "cpp", "hpp", "java", "kt", "swift",
];

const MAKE_WORDS: [&str; 14] = [
    "vcs",
    "xrun",
    "irun",
    "vsim",
    "vlog",
    "verilator",
    "iverilog",
    "qverify",
    "spyglass",
    "sg_shell",
    "jg",
    "dc_shell",
    "genus",
    "yosys",
];

/// One result, before it is turned into JSON.
#[derive(Debug, Default, PartialEq)]
pub struct Score {
    pub score: u32,
    pub reasons: Vec<String>,
    pub globs: Vec<String>,
    pub subkind: Option<String>,
    pub note: Option<String>,
    pub truncated: bool,
}

struct Listing {
    /// Workspace-relative paths with forward slashes.
    files: Vec<String>,
    truncated: bool,
}

fn list(root: &Path) -> Listing {
    let mut files = Vec::new();
    let mut truncated = false;
    let mut queue: std::collections::VecDeque<(PathBuf, usize)> = std::collections::VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));
    'walk: while let Some((dir, depth)) = queue.pop_front() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if VENDOR_DIRS.contains(&name.as_str()) {
                    continue;
                }
                if depth + 1 > MAX_DEPTH {
                    truncated = true;
                    continue;
                }
                queue.push_back((e.path(), depth + 1));
            } else if ft.is_file() {
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or(name);
                files.push(rel);
                if files.len() >= MAX_FILES {
                    truncated = true;
                    break 'walk;
                }
            }
        }
    }
    Listing { files, truncated }
}

fn ext(path: &str) -> String {
    path.rsplit('.')
        .next()
        .filter(|e| !e.contains('/') && path.contains('.'))
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn depth(path: &str) -> usize {
    path.matches('/').count()
}

fn probe(root: &Path, rel: &str) -> String {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(root.join(rel)) else {
        return String::new();
    };
    let mut buf = vec![0u8; PROBE_BYTES];
    let n = f.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Whole-word search that is not fooled by `vcs_helper` or `my-vsim`.
fn has_word(text: &str, word: &str) -> bool {
    let b = text.as_bytes();
    let w = word.as_bytes();
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut i = 0;
    while i + w.len() <= b.len() {
        if &b[i..i + w.len()] == w
            && (i == 0 || !is_word(b[i - 1]))
            && (i + w.len() == b.len() || !is_word(b[i + w.len()]))
        {
            return true;
        }
        i += 1;
    }
    false
}

/// Score a folder.
pub fn score_folder(root: &Path) -> Score {
    let listing = list(root);
    score_paths(root, &listing.files, listing.truncated)
}

fn score_paths(root: &Path, files: &[String], truncated: bool) -> Score {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut dirs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut names: Vec<&str> = Vec::new();
    for f in files {
        *counts.entry(ext(f)).or_default() += 1;
        names.push(base(f));
        let parts: Vec<&str> = f.split('/').collect();
        for d in parts.iter().take(parts.len().saturating_sub(1)).take(3) {
            dirs.insert(d.to_ascii_lowercase());
        }
    }
    let n = |e: &str| counts.get(e).copied().unwrap_or(0);
    let has_name = |name: &str| names.contains(&name);
    let has_ext = |e: &str| n(e) > 0;

    let mut score = 0u32;
    let mut reasons: Vec<(u32, String)> = Vec::new();
    let mut add = |score: &mut u32, id: &str, w: u32, text: String| {
        *score += w;
        reasons.push((w, format!("{id}: {text}")));
    };

    // R1
    let sv = n("sv") + n("svh");
    if sv >= 3 {
        add(
            &mut score,
            "R1",
            30,
            format!("{sv} SystemVerilog files (.sv, .svh)"),
        );
    } else if sv >= 1 {
        add(&mut score, "R1", 12, format!("{sv} SystemVerilog file(s)"));
    }
    // R2
    let coq = has_name("_CoqProject") || has_ext("vo") || has_name("v.mod");
    let verilog = n("v") + n("vh");
    let v_counts = verilog >= 3 && !coq;
    if v_counts {
        add(
            &mut score,
            "R2",
            20,
            format!("{verilog} Verilog files (.v)"),
        );
    }
    // R3
    let vhdl = n("vhd") + n("vhdl");
    let mut subkind = None;
    let mut note = None;
    if vhdl >= 3 {
        add(&mut score, "R3", 20, format!("{vhdl} VHDL files"));
        if sv + verilog == 0 {
            subkind = Some("vhdl".to_string());
        }
    }
    // Probes
    let mut probes = 0usize;
    let mut take = |rel: &str| -> String {
        if probes >= MAX_PROBES {
            return String::new();
        }
        probes += 1;
        probe(root, rel)
    };
    // R4: filelists
    let mut lists: Vec<&String> = files
        .iter()
        .filter(|f| matches!(ext(f).as_str(), "f" | "vc" | "flist"))
        .collect();
    lists.sort_by_key(|f| (depth(f), f.to_string()));
    for f in lists.iter().take(4) {
        let t = take(f);
        if t.contains(".sv") || t.contains(".v") || t.contains("+incdir+") {
            add(
                &mut score,
                "R4",
                20,
                format!("filelist {f} lists HDL files"),
            );
            break;
        }
    }
    // R5
    let has_dir = |names: &[&'static str]| -> Option<&'static str> {
        names.iter().copied().find(|d| dirs.contains(*d))
    };
    if let Some(d) = has_dir(&["rtl", "hdl"]) {
        add(&mut score, "R5a", 15, format!("directory {d}/"));
    }
    if let Some(d) = has_dir(&["tb", "verif", "dv", "testbench"]) {
        add(&mut score, "R5b", 10, format!("directory {d}/"));
    }
    if let Some(d) = has_dir(&["syn", "synth", "formal", "constraints"]) {
        add(&mut score, "R5c", 5, format!("directory {d}/"));
    }
    // R6
    if has_ext("sdc") {
        add(&mut score, "R6", 10, "a .sdc constraints file".to_string());
    }
    if has_ext("upf") || has_ext("lib") || has_ext("lef") {
        add(&mut score, "R6", 5, "a .upf, .lib or .lef file".to_string());
    }
    // R7: Makefiles at the root and in the usual folders
    let mut makes: Vec<&String> = files
        .iter()
        .filter(|f| {
            let b = base(f);
            matches!(b, "Makefile" | "makefile" | "GNUmakefile")
                && (depth(f) == 0
                    || ["rtl/", "sim/", "tb/", "verif/", "dv/", "syn/", "scripts/"]
                        .iter()
                        .any(|p| f.starts_with(p) && depth(f) == 1))
        })
        .collect();
    makes.sort_by_key(|f| (depth(f), f.to_string()));
    let mut make_text = String::new();
    for f in makes.iter().take(6) {
        make_text.push_str(&take(f));
        make_text.push('\n');
    }
    if let Some(w) = MAKE_WORDS.iter().find(|w| has_word(&make_text, w)) {
        add(&mut score, "R7", 15, format!("a Makefile calls {w}"));
    }
    // R8
    if has_name("Bender.yml")
        || has_ext("core")
        || has_ext("sby")
        || has_name(".rules.verible_lint")
    {
        add(
            &mut score,
            "R8",
            15,
            "Bender.yml, a FuseSoC .core, a .sby or a Verible rules file".to_string(),
        );
    }
    // R9
    let mut py = String::new();
    for f in [
        "requirements.txt",
        "pyproject.toml",
        "setup.py",
        "setup.cfg",
    ] {
        if files.iter().any(|x| x == f) {
            py.push_str(&take(f));
            py.push('\n');
        }
    }
    if py.contains("cocotb") || make_text.contains("TOPLEVEL_LANG") {
        add(
            &mut score,
            "R9",
            10,
            "cocotb in a Python probe or TOPLEVEL_LANG in a Makefile".to_string(),
        );
    }
    // R10
    let hdl = sv + if v_counts { verilog } else { 0 } + vhdl;
    let general: usize = SOURCE_EXTS.iter().map(|e| n(e)).sum();
    let source_files = hdl + general + if v_counts { 0 } else { verilog };
    if source_files > 0 && hdl * 100 >= source_files * 30 {
        add(
            &mut score,
            "R10",
            15,
            format!("{hdl} of {source_files} source files are HDL"),
        );
    }
    // R11
    if ["xdc", "qsf", "qpf", "xpr", "lpf", "pcf"]
        .iter()
        .any(|e| has_ext(e))
    {
        add(&mut score, "R11", 5, "an FPGA project file".to_string());
        subkind = Some("fpga".to_string());
    }
    if subkind.is_some() {
        note = Some(
            "the sv pack targets SystemVerilog for ASIC; the static checks still apply".to_string(),
        );
    }

    reasons.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut globs: Vec<String> = Vec::new();
    for d in [
        "rtl",
        "hdl",
        "tb",
        "verif",
        "dv",
        "testbench",
        "formal",
        "syn",
        "synth",
        "constraints",
    ] {
        if dirs.contains(d) {
            globs.push(format!("{d}/**"));
        }
    }
    if globs.is_empty() && sv + verilog > 0 {
        globs.extend(["**/*.sv", "**/*.svh", "**/*.v"].map(String::from));
    }
    Score {
        score: score.min(100),
        reasons: reasons.into_iter().map(|(_, r)| r).take(8).collect(),
        globs,
        subkind,
        note,
        truncated,
    }
}

/// The `detect` message.
pub fn handle(input: &[u8]) -> Vec<u8> {
    let req: Value =
        serde_json::from_slice(if input.is_empty() { b"{}" } else { input }).unwrap_or(json!({}));
    let Some(root) = req
        .get("root")
        .and_then(Value::as_str)
        .filter(|r| !r.is_empty())
    else {
        return prism_pack_sdk::error_reply("detect needs a `root` folder");
    };
    let root = Path::new(root);
    if !root.is_dir() {
        return prism_pack_sdk::error_reply(&format!("`{}` is not a folder", root.display()));
    }
    let s = score_folder(root);
    // A truncated walk may have missed files: scale down, never up.
    let score = if s.truncated {
        (s.score as f32 * 0.8) as u32
    } else {
        s.score
    };
    prism_pack_sdk::reply(&json!({
        "score": score,
        "reasons": s.reasons,
        "globs": s.globs,
        "subkind": s.subkind,
        "note": s.note,
    }))
}
