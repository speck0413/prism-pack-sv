//! Protocol conformance: every message through the C ABI (the built cdylib, loaded as PRISM's pack
//! host loads it) and through the sidecar binary (one process per call, message in argv, JSON on
//! stdin and stdout), and the two must agree.

mod common;
use common::*;
use serde_json::{json, Value};
use std::ffi::{c_char, CString};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn cdylib() -> PathBuf {
    let dir = repo().join("target").join(if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    });
    let lib = dir.join("libsv_pack.so");
    if !lib.is_file() {
        // `cargo test` builds the library as an rlib only; build the cdylib once.
        let mut cmd = Command::new(env!("CARGO"));
        cmd.arg("build").arg("--lib").current_dir(repo());
        if !cfg!(debug_assertions) {
            cmd.arg("--release");
        }
        assert!(cmd.status().unwrap().success());
    }
    assert!(lib.is_file(), "{} was not built", lib.display());
    lib
}

type CallFn = unsafe extern "C" fn(*const c_char, *const u8, usize, *mut usize) -> *mut u8;
type FreeFn = unsafe extern "C" fn(*mut u8, usize);

/// One call through the C exports, the way `prism pack-host` makes it.
fn native(message: &str, input: &[u8]) -> Vec<u8> {
    unsafe {
        let lib = libloading::Library::new(cdylib()).unwrap();
        let abi: libloading::Symbol<unsafe extern "C" fn() -> u32> =
            lib.get(b"prism_pack_abi").unwrap();
        assert_eq!(abi(), prism_pack_sdk::ABI);
        let call: libloading::Symbol<CallFn> = lib.get(b"prism_pack_call").unwrap();
        let free: libloading::Symbol<FreeFn> = lib.get(b"prism_pack_free").unwrap();
        let msg = CString::new(message).unwrap();
        let mut len = 0usize;
        let ptr = call(msg.as_ptr(), input.as_ptr(), input.len(), &mut len);
        assert!(!ptr.is_null());
        let out = std::slice::from_raw_parts(ptr, len).to_vec();
        free(ptr, len);
        out
    }
}

/// One call to the sidecar binary, with the working folder and environment PRISM gives a pack.
fn sidecar(message: &str, input: &[u8]) -> Vec<u8> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sv-pack"))
        .arg(message)
        .current_dir(repo())
        .env("PRISM_PACK_PROTOCOL", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "the sidecar exits 0 for every message"
    );
    out.stdout
}

fn both(message: &str, request: &Value) -> Value {
    let input = serde_json::to_vec(request).unwrap();
    let a: Value = serde_json::from_slice(&native(message, &input))
        .unwrap_or_else(|e| panic!("native {message}: {e}"));
    let b: Value = serde_json::from_slice(&sidecar(message, &input))
        .unwrap_or_else(|e| panic!("sidecar {message}: {e}"));
    assert_eq!(
        a, b,
        "{message}: the C ABI and the sidecar must answer the same"
    );
    a
}

fn is_object(v: &Value) {
    assert!(v.is_object(), "a reply is a JSON object: {v}");
}

#[test]
fn describe_through_both_transports() {
    let d = both("describe", &json!({}));
    is_object(&d);
    assert_eq!(d["id"], "sv");
    assert_eq!(d["version"], "0.1.0");
    assert!(
        d["protocol_min"].as_u64().unwrap() <= prism_pack_sdk::ABI as u64
            && d["protocol_max"].as_u64().unwrap() >= prism_pack_sdk::ABI as u64
    );
    let typed: prism_pack_sdk::Describe = serde_json::from_value(d).unwrap();
    assert!(typed.extra.contains_key("experts") && !typed.flows.is_empty());
}

#[test]
fn detect_through_both_transports() {
    let d = both(
        "detect",
        &json!({ "root": repo().join("tests/fixtures").to_string_lossy() }),
    );
    let typed: prism_pack_sdk::Detected = serde_json::from_value(d).unwrap();
    assert!(typed.score >= 40 && !typed.reasons.is_empty());
    let e = both("detect", &json!({}));
    assert!(
        e["error"].is_string(),
        "a bad request is an error reply, not a crash"
    );
}

#[test]
fn digest_through_both_transports() {
    let log = repo()
        .join("tests/recorded/verilator-latch.log")
        .to_string_lossy()
        .into_owned();
    let d = both(
        "digest",
        &json!({ "kind": "log", "exit_code": 1, "paths": [log] }),
    );
    let typed: prism_pack_sdk::DigestReply = serde_json::from_value(d.clone()).unwrap();
    assert!(typed
        .findings
        .iter()
        .any(|f| f.rule == "LATCH" && f.line == 7));
    assert!(typed.summary.lines().count() <= 40);
    assert_eq!(d["status"], "fail");
    for kind in ["brief", "evidence"] {
        let r = both(
            "digest",
            &json!({ "kind": kind, "exit_code": 0, "paths": [] }),
        );
        assert_eq!(r["status"], "fail", "{kind} with nothing to read fails");
    }
    let r = both("digest", &json!({ "kind": "nonsense" }));
    assert_eq!(r["unsupported"], true);
}

#[test]
fn run_through_both_transports() {
    let p = counter_project();
    let r = both(
        "run",
        &json!({ "tool": "contract-lint", "args": [], "cwd": p.root().to_string_lossy(), "env": { "PRISM_OWNED_PATHS": "rtl/clean_counter/**" } }),
    );
    assert_eq!(r["exit_code"], 0, "{r}");
    let r = both(
        "run",
        &json!({ "tool": "wave-slice", "args": ["s", "0", "1"] }),
    );
    assert_eq!(r["unsupported"], true);
    let r = both("run", &json!({ "tool": "readback", "args": [] }));
    assert_eq!(r["exit_code"], 2);
    let r = both("run", &json!({}));
    assert!(r["error"].is_string());
    // the typed request the SDK defines is accepted
    let req = prism_pack_sdk::RunRequest {
        tool: "version".into(),
        args: vec![],
        ..Default::default()
    };
    let r = both("run", &serde_json::to_value(req).unwrap());
    assert!(r["stdout"].as_str().unwrap().starts_with("sv pack 0.1.0"));
}

#[test]
fn unknown_messages_are_unsupported_and_garbage_is_an_error_never_a_crash() {
    for m in [
        "experts",
        "workflows",
        "scaffolds",
        "evidence",
        "estimate",
        "nav",
        "",
        "describe2",
    ] {
        let r = both(m, &json!({}));
        assert_eq!(r, json!({ "unsupported": true }), "{m:?}");
    }
    for m in ["describe", "detect", "digest", "run"] {
        for bad in [&b"not json"[..], b"", b"[1,2]", b"\xff\xfe\x00"] {
            let a: Value = serde_json::from_slice(&native(m, bad)).unwrap();
            let b: Value = serde_json::from_slice(&sidecar(m, bad)).unwrap();
            assert_eq!(a, b, "{m} on {bad:?}");
            is_object(&a);
        }
    }
}

#[test]
fn a_null_message_and_a_null_input_do_not_crash_the_library() {
    unsafe {
        let lib = libloading::Library::new(cdylib()).unwrap();
        let call: libloading::Symbol<CallFn> = lib.get(b"prism_pack_call").unwrap();
        let free: libloading::Symbol<FreeFn> = lib.get(b"prism_pack_free").unwrap();
        let mut len = 0usize;
        let ptr = call(std::ptr::null(), std::ptr::null(), 0, &mut len);
        let out = std::slice::from_raw_parts(ptr, len).to_vec();
        assert_eq!(out, br#"{"unsupported":true}"#);
        free(ptr, len);
        free(std::ptr::null_mut(), 0); // freeing nothing is fine
    }
}

#[test]
fn the_describe_reply_is_stable_across_calls_and_small() {
    let a = native("describe", b"{}");
    let b = native("describe", b"{}");
    assert_eq!(a, b);
    assert!(a.len() < 64 * 1024, "describe is {} bytes", a.len());
}

#[test]
fn the_sidecar_form_of_pack_toml_would_load_the_same_pack() {
    // PRISM's discovery reads id, version and either `sidecar` or `native`; a sidecar variant
    // of this pack.toml differs only in that key.
    let text = std::fs::read_to_string(repo().join("pack.toml")).unwrap();
    let sidecar_form = text.replace("native = \"libsv_pack.so\"", "sidecar = [\"./sv-pack\"]");
    let t: toml::Table = sidecar_form.parse().unwrap();
    assert!(t.contains_key("sidecar") && !t.contains_key("native"));
    assert_eq!(t["id"].as_str(), Some("sv"));
}
