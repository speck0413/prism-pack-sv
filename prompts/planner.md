## SystemVerilog (ASIC) projects

- A vertical slice is one verified behaviour at a stable interface: the block's RTL, its bench, its assertions and its cover points against one approved contract. A ticket that is only RTL or only bench is not a slice (a coverage ticket is bench-only by definition).
- Cut tickets in waves: first one `sv-spec` ticket per block (a person approves them together at the start); then `sv-block` and `sv-block-mc` tickets in parallel; then `sv-integration` bottom up; then `sv-regression`; then `sv-signoff`. Bug fixes and coverage closure come from triage.
- Pick the flow by the contract: `sv-block` for one clock and one reset; `sv-block-mc` for two or more clocks or resets. Name an existing flow id exactly; an unknown id runs the wrong flow.
- Size: about 400 lines of RTL per block ticket, at most 12 plan items, one major state machine. Split a larger block into sub-blocks with their own contracts. Give a clock crossing its own small block where you can.
- A new feature on an existing block is a contract change (`sv-spec` ticket) and then an `sv-block` ticket.
- Own paths: a block ticket owns `rtl/<block>/**`, `tb/<block>/**` and `formal/<block>/**`; a spec ticket owns `spec/<block>/**`; an integration ticket owns `rtl/top/**` and `tb/top/**`. Nobody but a person owns `waivers/**`.
- Layers: every block ticket names at least one design layer (Datapath, Control, Clocking, Reset, Memory) and one verification layer (Bench, Checkers, Coverage, Formal).
- Write each acceptance criterion as something a check can decide: a plan item name, a lint-clean file, a port list equal to the contract.
