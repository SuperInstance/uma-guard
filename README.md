# uma-guard

**Stop before the cliff.** On unified-memory SoCs (Jetson AGX Thor and friends) there is
no spare-memory margin to oversubscribe into: this crate encodes a **measured** write-bandwidth
cliff and refuses/throttles allocations before you fall off it.

Measured on Jetson AGX Thor (128 GiB unified, 2026-12-29 — full provenance in
[PROVENANCE.md](PROVENANCE.md)):

| fraction of free pool | what happens |
|---|---|
| ≤ 0.755× | steady write ~67 GB/s — **ok** |
| 0.755× → 0.906× | 8.8 → 3.3 GB/s (7.6×–20× collapse) — **throttle** |
| 1.000× → 1.057× | LOUD hard fault: illegal access + Xid 109/31 — **refuse** |

**0 silent corruption ever observed** — 203.21B elements / 812.8 GB verified bitwise,
0 mismatches — and **no hysteresis**: after every fault, a fresh 512 MiB buffer was back
to 74–106 GB/s immediately. The guard is stateless because the hardware is.

Zero dependencies · std + inline-asm syscalls (aarch64 / x86_64) · `MIT OR Apache-2.0`.

## Use

```rust,no_run
use uma_guard::{MemoryGuard, Verdict};
let g = MemoryGuard::new(); // cliff_low=0.755, cliff_high=0.906 x MemAvailable
match g.admit(8 * 1024 * 1024 * 1024) {
    Verdict::Ok => println!("alloc"),
    Verdict::Throttle(r) => println!("slow but live: {r}"),
    Verdict::Refuse(r) => println!("back off: {r}"),
}
```

## CLI

```console
$ uma-guard --version
uma-guard 0.1.1

$ uma-guard status
avail=36.0G total=122.7G safe_ceiling=27.2G (0.755x avail) cliff_high=32.6G (0.906x avail) swap_free=40.2G zram=16.0G committed=44.4G
RESULT avail_bytes=37756121088 safe_ceiling_bytes=28505871421 hard_ceiling_bytes=34207045700 cliff_low=0.755 cliff_high=0.906 zram_bytes=17179867136

$ uma-guard admit 8G
$ uma-guard probe --max-gib 2      # find THIS box's slowdown point (capped, safe)
```

`--json` emits the stable `uma-guard/v1` schema. `RESULT` lines are grep-friendly for CI,
quest runners, and witness tapes (same convention as sibling crate `box-state`). Probe
bandwidth keys are **GiB/s** (`gib_s_first`/`gib_s_last`); the 0.1.0 `gbps_*` names read as
Gbit/s and were always wrong — 0.1.1 emits the legacy keys alongside with identical values,
dropped in 0.2.0. Exit codes: 0 ok · 2 usage/error (bare or unknown command → usage on
stderr) · 3 throttle · 4 refuse · 5 probe slowdown observed.

## Safety model of `probe`

- Hard cap: `min(requested, --max-gib, 50% of MemAvailable)`, re-checked between segments.
- `MAP_NORESERVE` mapping, one byte touched per page, timed segments → reports where
  throughput first collapses below 35% of its starting rate.
- Cleanup is `MADV_DONTNEED` + `munmap`; **mlockall is never called**. Default max is 2 GiB.
- It measures your CURRENT cliff; the library constants are Thor's.

## Honest caveats

- Cliff fractions are **one board's measurements** (AGX Thor, 128 GiB, zram + swapfile).
  Re-measure on your hardware with `probe` before production use. On non-NVIDIA-Tegra
  hardware (detected from the device tree / DMI, fails closed) the verdict reasons say
  so — "unvalidated envelope" — instead of quoting Thor Xid numbers (0.1.1).
- zram swap is compressed RAM — it is **not** spare capacity; the CLI shows it separately.
- 0.1.0 is CUDA-free by design; cudaMallocManaged residency tracking is the 0.2.0 milestone.
