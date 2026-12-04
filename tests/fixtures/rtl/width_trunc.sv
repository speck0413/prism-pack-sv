// Seeded bug: an 8-bit sum is assigned to a 4-bit register (width truncation).
module width_trunc (
    input  logic       clk,
    input  logic [7:0] a,
    input  logic [7:0] b,
    output logic [3:0] sum
);
  always_ff @(posedge clk) begin
    sum <= a + b;
  end
endmodule
