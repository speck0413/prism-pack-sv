//! Small helpers shared by the messages.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Largest file the pack reads into memory.
pub const MAX_READ_BYTES: u64 = 64 << 20;

/// Read a text file (lossy UTF-8). `None` when it is missing, unreadable or too large.
pub fn read_text(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_READ_BYTES {
        return None;
    }
    std::fs::read(path)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The caller's environment for one call: the request's `env` object first, then the process.
pub struct Ctx {
    pub root: PathBuf,
    env: HashMap<String, String>,
}

impl Ctx {
    /// `request` is the JSON of the call. `cwd` names the project folder; without it the
    /// process's `PWD` and then its working folder are used.
    pub fn from_request(request: &Value) -> Self {
        let mut env = HashMap::new();
        if let Some(obj) = request.get("env").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    env.insert(k.clone(), s.to_string());
                }
            }
        }
        let root = request
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("PWD")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        Ctx { root, env }
    }

    pub fn var(&self, key: &str) -> Option<String> {
        self.env
            .get(key)
            .cloned()
            .or_else(|| std::env::var(key).ok())
            .filter(|v| !v.is_empty())
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        let p = Path::new(rel);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root.join(p)
        }
    }
}

/// Whether `rel` is a plain relative path with no `..` (used for names that become paths).
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// All files under `dir` (sorted, symlinks not followed, at most `limit`).
pub fn list_files(dir: &Path, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                out.push(p);
                if out.len() >= limit {
                    out.sort();
                    return out;
                }
            }
        }
    }
    out.sort();
    out
}

/// Is `path` an HDL source file (`.sv`, `.svh`, `.v`, `.vh`)?
pub fn is_hdl(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("sv" | "svh" | "v" | "vh")
    )
}

/// A tool reply: exit code plus text.
pub fn tool_reply(code: i32, stdout: impl Into<String>, stderr: impl Into<String>) -> Value {
    serde_json::json!({ "exit_code": code, "stdout": stdout.into(), "stderr": stderr.into() })
}
