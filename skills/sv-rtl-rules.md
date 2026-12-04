# RTL rules

1. Sequential logic uses `always_ff` with non-blocking assignments (`<=`) only.
2. Combinational logic uses `always_comb` with blocking assignments (`=`) only.
3. In `always_comb`, assign a default to every output first, then override it. No latches.
4. Every `case` is `unique case` with a `default`, or covers every value; the `default` assigns a defined value.
5. No `initial` blocks in RTL. Reset does the initialising.
6. Write every width explicitly: sized literals (`4'd0`), no bare `0` or `1` on a vector.
7. Never assign a wider value to a narrower signal. Cast or slice on purpose, and say why in a comment.
8. One clock per `always_ff`. One reset style per block, as the contract says.
9. Reset every flop that has a reset value in the contract, in the same `always_ff` as its data.
10. Declare every signal. Add `` `default_nettype none `` at the top of each file and restore it at the end.
11. One driver per signal.
12. No combinational loops. No delays (`#`) in RTL.
13. Name state machines with an enum type, and give each a reset state and a default transition.
14. Instantiate by port name (`.a(a)`), never by position, and connect or tie off every port.
15. No inline lint suppressions (`lint_off`, `waive`, `spyglass disable` and the like). Fix the finding. A waiver is a person's decision in `waivers/`.
