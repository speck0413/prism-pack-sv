// Broken on purpose: a missing semicolon and an unclosed begin.
module syntax_error (
    input  logic clk,
    output logic q
);
  always_ff @(posedge clk) begin
    q <= 1'b1
  end
endmodule
