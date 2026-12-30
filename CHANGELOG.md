# Changelog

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
