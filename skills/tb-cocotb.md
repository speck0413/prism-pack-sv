# Bench style: cocotb

Put the bench in `tb/<block>/`:

- `test_<block>.py`: one `@cocotb.test()` per plan item, named as the plan says.
- `model.py`: the reference model, written from the contract.
- `Makefile` or `<block>_tb.f`: the simulator's file list and `TOPLEVEL`.
- Assertions and cover points as SystemVerilog in `<block>_sva.sv`, bound to the design.

A test fails with an `assert` on a mismatch, and the run exits non-zero when any test fails. A test must fail when the design does nothing.
