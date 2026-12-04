# Property patterns

Write each property from a plan item, name it as the plan says, and give every antecedent a `cover`.

- Handshake stability: `a_valid_stable: assert property (@(posedge clk) disable iff (!rst_n) valid && !ready |=> valid && $stable(data));`
- No overflow: `a_no_overflow: assert property (@(posedge clk) disable iff (!rst_n) full |-> !push);`
- One-hot: `a_onehot: assert property (@(posedge clk) disable iff (!rst_n) $onehot(state));`
- Eventual response with a bound: `a_resp: assert property (@(posedge clk) disable iff (!rst_n) req |-> ##[1:16] ack);`
- A cover for each antecedent: `c_req: cover property (@(posedge clk) req);` A property whose antecedent never happens proves nothing.

Rules: use a clock and a reset in every property; keep a property to one idea; never write `assume` to make an assertion pass.
