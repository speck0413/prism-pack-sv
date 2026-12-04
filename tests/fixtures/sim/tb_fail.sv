// A bench that fails on purpose: one $error, one failed assertion, then the run ends.
module tb_fail;
  logic clk = 0;
  logic [3:0] a = 4'd2;
  always #5 clk = ~clk;
  initial begin
    #12;
    $error("data mismatch: expected 4 got %0d", a);
    #20;
    $display("done");
    $finish;
  end
  a_never_three: assert property (@(posedge clk) a != 4'd2)
    else $error("assertion a_never_three failed");
endmodule
