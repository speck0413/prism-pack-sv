## SystemVerilog setup questions

Ask these one at a time, in this order, and write the answers to `.prism/sv/setup.toml`. Show each command back and ask the person to confirm it before it is stored.

1. What sets up your tools (module load, licence variables)? One shell command, or none.
2. Testbench style: UVM, cocotb or plain SystemVerilog? (plain if unsure)
3. The command that compiles and runs one block's quick tests with assertions on. It must exit non-zero when a test fails. Required: block tickets wait for it.
4. How do you lint? A command, or leave empty to use the bundled Verible.
5. How do you elaborate? A command, or leave empty to use the bundled slang.
6. How do you run CDC and RDC? A command, or leave empty: the pack then lists every crossing and fails until a person approves the list.
7. A quick synthesis command? Empty means it is skipped, and the skip is listed.
8. A formal command? Empty means it is skipped, and the skip is listed.
9. The regression smoke command: the same simulator, build and options as the long run, one seed, capped cycles. Required for regression tickets.
10. Who runs the long simulation: PRISM on this machine, or you? (you, if unsure)
11. If PRISM runs it: the command, and the longest it may run.
12. The coverage merge and report command, and the coverage target. Empty means no coverage gate, and that is listed.
13. The synthesis-and-timing command, and where its reports land. Sign-off waits for it.
