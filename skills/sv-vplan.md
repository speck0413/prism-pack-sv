# Verification plan items

`vplan.toml` has one `[[items]]` table per verified thing:

- `id`: `V1`, `V2`, ...
- `requirement`: the requirement it verifies, `R1`, ... from `uarch.md`.
- `method`: one of `assert` (a concurrent assertion), `cover` (a cover point), `directed` (a directed test), `random` (a constrained-random test), `formal` (a property proven by the formal tool), `review` (checked by a person at sign-off).
- `name`: the exact identifier of the assertion, cover point or test. It must appear in the bench. Not needed for `review`.
- `stage`: `block` (checked when the block merges) or `regression` (checked by the long run).

Every requirement has at least one item. A control requirement (a handshake, a state machine, an arbiter) needs `assert` or `formal`, not only `directed`. A `review` item is listed at sign-off, so it cannot hide.
