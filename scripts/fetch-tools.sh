#!/bin/sh
# Downloads the pinned Verible and slang Linux builds into tools/bin, checking SHA-256.
# Nothing is installed system-wide. Needs: curl (or wget), sha256sum, tar, sh.
# Usage: scripts/fetch-tools.sh [--force]
set -eu

VERIBLE_TAG="v0.0-4306-g230db676"
VERIBLE_FILE="verible-${VERIBLE_TAG}-linux-static-x86_64.tar.gz"
VERIBLE_URL="https://github.com/chipsalliance/verible/releases/download/${VERIBLE_TAG}/${VERIBLE_FILE}"
VERIBLE_SHA256="8d9b868f57b092511e94a9e5706de718fa95bae6a48f8aeb3c297323760d4203"

SLANG_TAG="v12.2"
SLANG_FILE="slang-linux-x86_64.tar.gz"
SLANG_URL="https://github.com/MikePopoloski/slang/releases/download/${SLANG_TAG}/${SLANG_FILE}"
SLANG_SHA256="5115a2db6a12fa0a9535a95c536d8ca3de0ab0c5149c7668d898d4758cc197d7"

here=$(cd "$(dirname "$0")/.." && pwd)
bin="$here/tools/bin"
force=0
[ "${1:-}" = "--force" ] && force=1

if [ "$(uname -s)" != "Linux" ] || [ "$(uname -m)" != "x86_64" ]; then
  echo "fetch-tools: these pins are Linux x86_64 builds; this machine is $(uname -s) $(uname -m)." >&2
  exit 2
fi

if [ "$force" = 0 ] && [ -x "$bin/verible-verilog-lint" ] && [ -x "$bin/slang" ]; then
  echo "tools/bin already holds Verible and slang (use --force to fetch again)"
  exit 0
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

get() { # url file
  if command -v curl >/dev/null 2>&1; then curl -fsSL --retry 3 -o "$2" "$1"
  else wget -q -O "$2" "$1"; fi
}
check() { # file sha
  got=$(sha256sum "$1" | cut -d' ' -f1)
  if [ "$got" != "$2" ]; then
    echo "fetch-tools: SHA-256 mismatch for $(basename "$1")" >&2
    echo "  expected $2" >&2
    echo "  got      $got" >&2
    exit 1
  fi
}

mkdir -p "$bin" "$work/verible" "$work/slang"
get "$VERIBLE_URL" "$work/$VERIBLE_FILE"; check "$work/$VERIBLE_FILE" "$VERIBLE_SHA256"
get "$SLANG_URL" "$work/$SLANG_FILE";     check "$work/$SLANG_FILE" "$SLANG_SHA256"
tar -xzf "$work/$VERIBLE_FILE" -C "$work/verible"
tar -xzf "$work/$SLANG_FILE" -C "$work/slang"

vb="$work/verible/verible-${VERIBLE_TAG}/bin"
for t in verible-verilog-lint verible-verilog-syntax; do
  cp "$vb/$t" "$bin/$t"; chmod 755 "$bin/$t"
done
cp "$work/slang/slang" "$bin/slang"; chmod 755 "$bin/slang"
printf 'verible %s\nslang %s\n' "$VERIBLE_TAG" "$SLANG_TAG" > "$here/tools/VERSIONS"
echo "fetched Verible $VERIBLE_TAG and slang $SLANG_TAG into $bin"
