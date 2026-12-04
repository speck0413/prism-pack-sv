## SystemVerilog setup questions

Ask these one at a time, in this order, and write the answers to `.prism/sv/setup.toml`. Show each command back and ask the person to confirm it before it is stored. Every gate passes or fails on its command's exit code only; PRISM reads no log.

1. What sets up your tools (module load, licence variables)? One shell command, or none.
2. Testbench style: UVM, cocotb or plain SystemVerilog? (plain if unsure)
3. The command that compiles and runs one block's quick tests with assertions on. It must exit non-zero when a test fails. Required: block tickets wait for it.
4. Your lint or post-code-edit command (it runs after every RTL change)? Strictness lives in that command: it fails the step only by exiting non-zero. Empty uses the bundled Verible.
5. Do your tools write logs to files rather than stdout? The paths or globs, relative to the worktree (e.g. `build/**/*.log`), or none. They go on those commands as `logs = [...]`, so agents can grep them.
6. How do you elaborate? A command, or leave empty to use the bundled slang.
7. How do you run CDC and RDC? A command, or leave empty: the pack then lists every crossing and fails until a person approves the list.
8. A quick synthesis command? Empty means it is skipped, and the skip is listed.
9. A formal command? Empty means it is skipped, and the skip is listed.
10. The regression smoke command: the same simulator, build and options as the long run, one seed, capped cycles. Required for regression tickets.
11. Who runs the long simulation: PRISM on this machine, or you? (you, if unsure)
12. If PRISM runs it: the command, and the longest it may run.
13. The coverage merge and report command, and the coverage target. Empty means no coverage gate, and that is listed.
14. The synthesis-and-timing command, and where its reports land. Sign-off waits for it.
