# reg-alloc

Register allocation with liveness analysis and graph coloring for compiler infrastructure.

## Features

- **Register file** — Physical register management with allocation and freeing
- **Liveness analysis** — Backward dataflow analysis over basic blocks (no order inside a block, so it errs toward interference)
- **Interference graph** — Build from liveness, query interference, degree
- **Graph coloring** — Chaitin-style allocation with simplification and spill heuristics
- **Spill management** — Slot allocation and frame size tracking. You place the loads and stores
- **Zero dependencies** — Pure `std` implementation

## Version history

See CHANGELOG.md and crates.io.

## License

MIT
