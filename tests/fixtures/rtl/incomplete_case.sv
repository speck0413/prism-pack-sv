// Seeded bug: the case has no default and does not cover state 2'b11.
module incomplete_case (
    input  logic       clk,
    input  logic [1:0] sel,
    output logic [3:0] y
);
  logic [3:0] y_n;
  always_comb begin
    y_n = 4'd0;
    case (sel)
      2'b00: y_n = 4'd1;
      2'b01: y_n = 4'd2;
      2'b10: y_n = 4'd4;
    endcase
  end
  always_ff @(posedge clk) y <= y_n;
endmodule
