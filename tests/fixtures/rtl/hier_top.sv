// A two-level design for the hierarchy map.
module hier_leaf (
    input  logic       clk,
    input  logic [7:0] d,
    output logic [7:0] q
);
  always_ff @(posedge clk) q <= d;
endmodule

module hier_top (
    input  logic       clk,
    input  logic [7:0] din,
    output logic [7:0] dout
);
  hier_leaf u_leaf (.clk(clk), .d(din), .q(dout));
endmodule
