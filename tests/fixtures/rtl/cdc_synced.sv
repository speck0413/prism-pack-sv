// The cdc_unsync design done right: a two-flop synchroniser in the destination clock.
module cdc_synced (
    input  logic clk_a,
    input  logic clk_b,
    input  logic rst_n,
    input  logic start,
    output logic seen_b
);
  logic flag_a;
  logic sync1;
  always_ff @(posedge clk_a or negedge rst_n) begin
    if (!rst_n) flag_a <= 1'b0;
    else flag_a <= start;
  end
  always_ff @(posedge clk_b or negedge rst_n) begin
    if (!rst_n) begin
      sync1  <= 1'b0;
      seen_b <= 1'b0;
    end else begin
      sync1  <= flag_a;
      seen_b <= sync1;
    end
  end
endmodule
