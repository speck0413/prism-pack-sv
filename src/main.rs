//! Sidecar entry point: `sv-pack <message>`, JSON request on stdin, JSON reply on stdout.
//! It answers exactly like the native library, so a pack folder can use either one in
//! `pack.toml` (`sidecar = ["./sv-pack"]` or `native = "libsv_pack.so"`).

use std::io::{Read, Write};

fn main() {
    let message = std::env::args().nth(1).unwrap_or_default();
    let mut input = Vec::new();
    if std::io::stdin().read_to_end(&mut input).is_err() {
        input.clear();
    }
    let out = prism_pack_sdk::guarded(sv_pack::handle, &message, &input);
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(&out);
    let _ = stdout.flush();
}
