# PROVENANCE

Clean-room Rust, written 2026-12-30 on the Jetson AGX Thor it guards. No third-party crate
code was read or translated; the only interfaces consumed are documented Linux kernel ABI
(`/proc/meminfo`, `/proc/swaps`, `/dev/zram*`, mmap/munmap/madvise syscalls).

## Where the cliff constants come from

`cliff_low = 0.755` and `cliff_high = 0.906` (fractions of the free pool at start) are
**measured values**, not guesses, from fleet experiment #5 "the unified-memory paging cliff"
(2026-12-29, Jetson AGX Thor, base free-at-start 53.00 GiB):

- steady GPU write bandwidth 67.2 GB/s @40 GiB (0.755x) → 8.8 GB/s @48 GiB (0.906x, 7.6x
  collapse) → 3.3 GB/s @53 GiB; reads survive at 44–60 GB/s throughout.
- hard fault at 1.000–1.057x: 53 GiB completes with 0 mismatches; 56/60 GiB die LOUD
  (illegal memory access + Xid 109/31 MMU faults in the kernel log).
- 203.21 billion 32-bit elements (812.8 GB read back) compared bitwise: **0 mismatches** —
  failure is loud, never silent.
- no hysteresis: a fresh 512 MiB buffer regained 74–106 GB/s after every fault, so the
  guard models recovery as immediate.

Source: fleet repo SuperInstance/memory-phase, commit `e3e84ed` (harness: `paging_cliff.cu`,
`run_sweep.py`; logs preserved with the results). This crate's capture of `/proc/meminfo` in
`tests/data/meminfo-thor-2026-12-30.txt` is from the same box.

## Hardware-specificity [READ THIS]

The fractions above were measured on ONE board (128 GiB unified AGX Thor, zram + swapfile
config as in the README caveats). Orin, Xavier, DGX Spark-class boxes, and servers have
different pools, swap tiers, and MMU behaviour. Re-measure per hardware with
`uma-guard probe --max-gib N` before trusting the defaults; the model is configurable
precisely for that.

The design borrows the CLI/RESULT-line convention from the sibling crate `box-state`
(same fleet, same author), not its code.
