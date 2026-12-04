#!/bin/sh
# Assembles the installable pack folder dist/sv/ (copy it to <prism exe dir>/packs/sv/ or to your
# per-user packs folder). Builds the release library, and includes tools/bin when it was fetched.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
cargo build --release
out="$here/dist/sv"
rm -rf "$out"
mkdir -p "$out"
cp pack.toml THIRD_PARTY_LICENSES LICENSE README.md "$out/"
cp target/release/libsv_pack.so target/release/sv-pack "$out/"
for d in agents skills prompts workflows defaults fixtures; do cp -r "$d" "$out/$d"; done
if [ -d tools/bin ]; then
  mkdir -p "$out/tools"
  cp -r tools/bin "$out/tools/bin"
  cp tools/VERSIONS "$out/tools/VERSIONS"
else
  echo "package: tools/bin is missing; run scripts/fetch-tools.sh first for the bundled Verible and slang" >&2
fi
echo "packed $out"
