# Bench style: plain SystemVerilog

Put the bench in `tb/<block>/`:

- `<block>_tb.sv`: module `<block>_tb` with the clock, the reset, the design instance, a driver task, a monitor and the checker.
- `<block>_checks.sv`: the assertions and cover points, bound to the design with `bind`.
- `<block>_tests.sv`: one task per test, named as the plan says.
- `<block>_tb.f`: the file list.

A test reports through the exit code: on any mismatch call `$fatal(1, "...")`; at the end call `$finish`. The run must exit non-zero when a check fails and must fail when the design does nothing.
