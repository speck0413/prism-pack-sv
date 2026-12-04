// Seeded bug: `valid_w` is never declared, so the port connection creates an implicit net.
module leaf (
    input  logic a,
    output logic y
);
  assign y = ~a;
endmodule

module implicit_net (
    input  logic in_a,
    output logic out_y
);
  leaf u_leaf (.a(in_a), .y(valid_w));
  assign out_y = in_a;
endmodule
