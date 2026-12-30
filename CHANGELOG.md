# Changelog

## 0.1.1 — 2026-12-30

Patch release from the board-lane-2026-12-30 exercise (UNO Q #1 + Thor);
items ② ④ ⑤ of that lane's top-5.

- **Fixed (MEDIUM, IMPROVEMENTS #2): hardware-aware refusal wording.** 0.1.0
  printed the Thor-specific evidence line ("Thor faults LOUD at
  1.000-1.057x (Xid 109/31)…") on ANY machine — witnessed on UNO Q where
  that cliff was never measured. New `hw` module detects NVIDIA Tegra
  (device-tree `compatible` strings, DMI fallback; zero-dep, fails closed);
  on non-Tegra hardware the throttle/refuse reasons now say **unvalidated
  envelope**, name the general risks (kernel OOM kill / loud driver-GPU
  faults), and point to `probe` — no Xid claims on unmeasured hardware.
  `MemoryGuard::admit_against_hw(.., tegra: bool)` exposes the split for
  tests and embedders.
- **Fixed (LOW-MED, IMPROVEMENTS #4): probe units are GiB/s, now named that.**
  `ProbeReport::gbps_first`/`gbps_last` → `gib_s_first`/`gib_s_last` (values
  were always GiB/s — the 0.1.0 name read as Gbit/s, an 8× ambiguity). CLI
  `RESULT probe` lines emit the new keys and, for this release only, the old
  `gbps_first=`/`gbps_last=` aliases carrying identical values; **legacy keys
  and the deprecated method aliases go away in 0.2.0.** The `uma-guard/v1`
  JSON schema is unchanged — checked against the board tape: 0.1.0
  `status --json` never emitted bandwidth fields, so no schema bump is
  needed; the wrong name lived only in the machine `RESULT` line.
- **Added (LOW, IMPROVEMENTS #5): `--version`/`-V`** (prints
  `uma-guard <crate version>`, rc 0; accepted standalone or with any
  subcommand) and `--help`/`-h`. Bare/unknown commands and missing
  arguments now print usage to **stderr with exit 2** (0.1.0: stdout, rc 1
  observed on the board — family convention per the deploy-records worklist).
- Tests: injectable-hw refuse/throttle message paths (`hw.rs` unit test,
  `guard.rs` regression), CLI exit-code and version contract, and
  `gib_s_*` + legacy-alias value equality on live probe output.

## 0.1.0 — 2026-12-30

First release, built and live-validated on Jetson AGX Thor (128 GiB unified memory,
CUDA 13.5 box, driver 595.113).

- `Meminfo::parse` / `from_proc()`: MemTotal, MemAvailable, SwapTotal/Free, Committed_AS,
  CmaTotal/CmaFree, Dirty; plus `/proc/swaps` with zram detection.
- `CliffModel`: write-degradation cliff fractions of the free pool, defaults
  cliff_low=0.755, cliff_high=0.906 — measured on this Thor (experiment #5, 2026-12-29:
  steady GPU write 67.2 GB/s @0.755x → 8.8 @0.906x → 3.3 GB/s; hard fault 1.000–1.057x with
  loud Xid 109/31, zero silent corruption).
- `UmaBudget::snapshot()`: total, available, committed_estimate (Committed_AS),
  safe_ceiling_bytes = cliff_low × available, hard_ceiling_bytes = cliff_high × available.
- `MemoryGuard::admit(requested_bytes) -> Verdict::{Ok, Throttle, Refuse}` against live
  MemAvailable. No hysteresis was measured — recovery is immediate when pressure drops —
  so the guard never latches a degraded state.
- `probe()`: guarded MAP_NORESERVE anonymous mapping, one byte written per page in timed
  segments; hard-capped at min(requested, --max, 50% of MemAvailable); MADV_DONTNEED +
  munmap on cleanup; never calls mlockall.
- Raw-syscall layer (aarch64 `svc`, x86_64 `syscall` inline asm) — zero dependencies.
  Unsupported architectures get `ProbeError::Unsupported`, never a silent fallback.
- CLI: `status [--json]` (schema `uma-guard/v1`), `admit BYTES`, `probe [--max-gib N]`,
  `watch N [ms]`; grep-friendly `RESULT` lines (box-state convention).
- Tests: meminfo fixture parse (real Thor capture in tests/data/), verdict math at
  ok/throttle/refuse boundaries, JSON schema stability, 64 MiB-capped probe (CI-safe).

Milestone 0.2.0 (planned): cudaMallocManaged page-residency tracking via the CUDA driver
API — deliberately NOT in 0.1.0 to keep the crate dependency- and CUDA-free.
