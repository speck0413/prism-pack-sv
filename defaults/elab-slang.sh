#!/bin/sh
# Default for sv_elab: full elaboration with slang. Every warning is an error, and the elaborated
# design is written to $SV_BUILD/ast.json for the contract, domain and crossing checks.
set -u
: "${SV_RTL_F:?SV_RTL_F is not set (run the ticket env step first)}"
: "${SV_TOP:?SV_TOP is not set}"
: "${SV_BUILD:?SV_BUILD is not set}"
mkdir -p "$SV_BUILD"
slang -f "$SV_RTL_F" --top "$SV_TOP" -Weverything -Werror --ast-json "$SV_BUILD/ast.json" > "$SV_BUILD/elab.log" 2>&1
rc=$?
cat "$SV_BUILD/elab.log"
exit $rc
