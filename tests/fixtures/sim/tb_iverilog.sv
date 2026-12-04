// Fails on purpose: a $error, then a $fatal.
module tb_iverilog;
  initial begin
    #3;
    $error("bad value %0d", 7);
    #3;
    $fatal(1, "giving up");
  end
endmodule
