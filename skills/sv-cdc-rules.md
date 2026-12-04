# Clock-domain crossing rules

- One bit: a two-flop synchroniser in the destination clock. Both flops are in the same module, back to back, with no logic between them.
- A bus: never sync each bit. Use gray code (counters, pointers) or a handshake (any data with a request and an acknowledge).
- A FIFO between domains: the async FIFO pattern, gray-coded pointers each synchronised into the other domain.
- A reset that leaves its domain: a reset synchroniser (asynchronous assert, synchronous release) in each destination domain.
- No logic between a signal's source flop and its synchroniser. The source must be a flop output.
- Put each crossing in its own small module so a reviewer and a tool can find it.
- Declare every synchroniser in `contract.toml` under `[[synchronisers]]` with its `signal`, `from`, `to` and `kind`. A crossing that is not declared fails the check.
- Never cross with a plain flop, a latch or a multiplexer; the simulation passes and the silicon fails.
