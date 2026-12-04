//! The `sv` domain pack for PRISM: SystemVerilog for ASIC, Linux.
//!
//! The pack answers the four protocol messages and never starts a tool, an agent or a model:
//! PRISM runs every command. See `README.md` for what each message does.
//!
//! * `describe` returns the manifest (`pack.toml`, compiled in).
//! * `detect` scores a folder with the RTL signals R1 to R11.
//! * `digest` turns tool output (`log`), a launch brief (`brief`) or evidence files
//!   (`evidence`) into findings and a summary of at most 40 lines.
//! * `run` answers `prism pack run sv <tool>`: files in, files out, no tool started.

pub mod ast;
pub mod detect;
pub mod digest;
pub mod manifest;
pub mod tools;
pub mod util;

use prism_pack_sdk::unsupported;

/// Handle one protocol message. A panic is turned into an error reply by the SDK's `guarded`.
pub fn handle(message: &str, input: &[u8]) -> Vec<u8> {
    match message {
        "describe" => manifest::describe(),
        "detect" => detect::handle(input),
        "digest" => digest::handle(input),
        "run" => tools::handle(input),
        _ => unsupported(),
    }
}

prism_pack_sdk::export_pack!(handle);
