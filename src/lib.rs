//! The `sv` domain pack for PRISM: SystemVerilog for ASIC, Linux.
//!
//! The pack answers the three protocol messages and never starts a tool, an agent or a model:
//! PRISM runs every command, and a gate's verdict is that command's exit code. The pack reads no
//! tool output. See `README.md` for what each message does.
//!
//! * `describe` returns the manifest (`pack.toml`, compiled in).
//! * `detect` scores a folder with the RTL signals R1 to R11.
//! * `run` answers `prism pack run sv <tool>`: files in, files out, no tool started.

pub mod ast;
pub mod detect;
pub mod manifest;
pub mod tools;
pub mod util;

use prism_pack_sdk::unsupported;

/// Handle one protocol message. A panic is turned into an error reply by the SDK's `guarded`.
pub fn handle(message: &str, input: &[u8]) -> Vec<u8> {
    match message {
        "describe" => manifest::describe(),
        "detect" => detect::handle(input),
        "run" => tools::handle(input),
        _ => unsupported(),
    }
}

prism_pack_sdk::export_pack!(handle);
