# Changelog

## 0.2.0

- Liveness now drives interference. Values live around a loop could get the same register.
- Within one block, all registers present are treated as interfering, since blocks carry no
  instruction order. Expect more conservative (still valid) allocations.
- `LivenessAnalysis::analyze` returns `Result`: repeated ids, unknown successors and more than
  4096 registers are errors.
- `spill_vregs` only assigns slots. The store-then-load pairs it emitted did nothing.
- 256 or more colors no longer wraps to none; `allocate_with_file` now uses the file.
