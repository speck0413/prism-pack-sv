// Bench fragments: the names the plan uses.
module clean_counter_tb;
  logic clk, rst_n, en;
  logic [3:0] count;
  clean_counter dut (.*);
  a_reset_zero: assert property (@(posedge clk) !rst_n |=> count == 4'd0);
  a_hold: assert property (@(posedge clk) disable iff (!rst_n) !en |=> $stable(count));
  c_wrap: cover property (@(posedge clk) count == 4'd15 && en);
  task t_count_up; endtask
endmodule
