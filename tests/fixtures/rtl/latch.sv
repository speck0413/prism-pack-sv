// Seeded bug: q is not assigned when en is low, so synthesis infers a latch.
module latch (
    input  logic en,
    input  logic d,
    output logic q
);
  always_comb begin
    if (en) q = d;
  end
endmodule
