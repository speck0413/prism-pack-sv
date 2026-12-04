# Bench style: UVM

Put the bench in `tb/<block>/`:

- `<block>_if.sv`: the interface with clocking blocks.
- `<block>_pkg.sv`: the package with the transaction, sequence, driver, monitor, scoreboard (the reference model), agent, environment and tests.
- `<block>_tb_top.sv`: the top with the clock, the reset, the interface, the design and `run_test()`.
- `<block>_sva.sv`: assertions and cover points, bound to the design.
- `<block>_tb.f`: the file list.

One test class per plan item, named as the plan says. The scoreboard compares against the reference model written from the contract. A test fails the run (a non-zero exit) on any `UVM_ERROR` or `UVM_FATAL`.
