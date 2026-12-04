// Seeded bug: an inline lint suppression, which the gate must forbid.
module inline_waiver (
    input  logic [7:0] a,
    output logic [3:0] y
);
  // verilator lint_off WIDTHTRUNC
  assign y = a;
  // verilator lint_on WIDTHTRUNC
  // verilog_lint: waive explicit-parameter-storage-type
endmodule
