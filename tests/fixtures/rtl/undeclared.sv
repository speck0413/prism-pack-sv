// Broken on purpose: `missing_sig` is used inside the module body and was never declared.
module undeclared (
    input  logic clk,
    output logic q
);
  always_ff @(posedge clk) q <= missing_sig;
endmodule
