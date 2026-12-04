# How to read `contract.toml`

The contract is the single source of truth for a block's interface. Every check compares against it.

- `block`: the module name; it equals the folder name `spec/<block>/`.
- `[[clocks]]`: `name` of each clock, an input port. One clock means a single-clock block.
- `[[resets]]`: `name`, `polarity` (`low` or `high`), `kind` (`async` or `sync`). A reset is an input port.
- `[[ports]]`: `name`, `dir` (`in`, `out`, `inout`), `width` (a number), `clock` (a clock name, `async` or `static`), and for every output `reset_value`.
- A **clock domain** binds a port to the clock whose flops launch or capture it. `async` marks a port that is not synchronous to any clock of this block; it needs a declared synchroniser.
- A **reset value** is the value of the output the first cycle after reset, as a number or a SystemVerilog literal such as `4'd0`.
- `[[handshakes]]`: `protocol` (for example `valid_ready`) and the `signals` it uses.
- `[[synchronisers]]`: `signal`, `from` and `to` (clock names), `kind` (`two_flop`, `gray`, `handshake`, `async_fifo`, `reset_sync`). Only a crossing listed here is allowed.
- `[budget]`: `freq_mhz` and `area_kge`.

Rules for you: keep the port list exactly as written; never invent a port, a width or a reset value; if the contract is unclear, stop and ask (`blocked`, kind `decision`).
