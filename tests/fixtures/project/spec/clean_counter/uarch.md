# clean_counter

A 4-bit up counter with an enable.

- R1: after reset the count is 0.
- R2: when `en` is high the count increments by one each clock, and wraps from 15 to 0.
- **R3**: when `en` is low the count holds.
