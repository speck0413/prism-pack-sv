#!/bin/sh
# Default for sv_lint: Verible lint over the files of $SV_RTL_F. Exits non-zero on any finding.
# A .rules.verible_lint file in the project is honoured; inline waivers are rejected elsewhere.
set -u
: "${SV_RTL_F:?SV_RTL_F is not set (run the ticket env step first)}"
: "${SV_BUILD:?SV_BUILD is not set}"
mkdir -p "$SV_BUILD"
files=$(sh "$SV_PACK/defaults/filelist.sh" "$SV_RTL_F")
if [ -z "$files" ]; then echo "lint-verible: $SV_RTL_F lists no source file" >&2; exit 2; fi
# shellcheck disable=SC2086
verible-verilog-lint $files > "$SV_BUILD/lint.log" 2>&1
rc=$?
cat "$SV_BUILD/lint.log"
exit $rc
