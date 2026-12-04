// Seeded bug: flag_a is launched by clk_a and sampled by clk_b with no synchroniser.
module cdc_unsync (
    input  logic clk_a,
    input  logic clk_b,
    input  logic rst_n,
    input  logic start,
    output logic seen_b
);
  logic flag_a;
  always_ff @(posedge clk_a or negedge rst_n) begin
    if (!rst_n) flag_a <= 1'b0;
    else flag_a <= start;
  end
  always_ff @(posedge clk_b or negedge rst_n) begin
    if (!rst_n) seen_b <= 1'b0;
    else seen_b <= flag_a;
  end
endmodule
