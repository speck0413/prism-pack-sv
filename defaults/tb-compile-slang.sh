#!/bin/sh
# Default for sv_tb_compile: elaborate the bench against the design in $SV_RTL_F without running
# it. For a plain SystemVerilog bench only; UVM and cocotb benches need your own command.
set -u
: "${SV_RTL_F:?SV_RTL_F is not set (run the ticket env step first)}"
: "${SV_TB_F:?SV_TB_F is not set}"
: "${SV_BUILD:?SV_BUILD is not set}"
mkdir -p "$SV_BUILD"
slang -f "$SV_RTL_F" -f "$SV_TB_F" --top "${SV_TB_TOP:-${SV_BLOCK}_tb}" > "$SV_BUILD/tb-compile.log" 2>&1
rc=$?
cat "$SV_BUILD/tb-compile.log"
exit $rc
