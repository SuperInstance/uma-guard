//! # uma-guard
//!
//! Allocation-policy guard for **unified-memory SoCs** (Jetson-class), built on MEASURED
//! data from a Jetson AGX Thor (see PROVENANCE.md): steady write bandwidth collapses
//! 67.2 -> 8.8 -> 3.3 GB/s between **0.755x and 0.906x** of the free pool, and hard
//! faults arrive LOUD at 1.000–1.057x (Xid 109/31 — illegal memory access, never
//! silent corruption: 203.21B elements verified, 0 mismatches).
//!
//! **No hysteresis was measured**: after every oversubscription fault a fresh small
//! buffer immediately regained full bandwidth. Recovery is a property of pressure
//! dropping, not of driver "cooldown" — this guard therefore keeps no sticky state.
//!
//! Zero dependencies: std + a tiny inline-asm syscall layer (aarch64 / x86_64).
//!
//! ## Use
//! ```no_run
//! use uma_guard::{MemoryGuard, Verdict};
//! let g = MemoryGuard::new(); // cliff_low=0.755, cliff_high=0.906 of MemAvailable
//! match g.admit(8 * 1024 * 1024 * 1024) {
//!     Verdict::Ok => println!("alloc"),
//!     Verdict::Throttle(r) => println!("slow but live: {r}"),
//!     Verdict::Refuse(r) => println!("back off: {r}"),
//! }
//! ```
//!
//! Cliff fractions are ONE board's measurements. Call `probe()` on your own hardware
//! and rebuild the `CliffModel` from the observed slowdown point before trusting
//! defaults in production.

pub mod guard;
pub mod hw;
pub mod meminfo;
pub mod os;
pub mod probe;

pub use guard::{CliffModel, MemoryGuard, UmaBudget, Verdict};
pub use hw::{is_nvidia_tegra, is_nvidia_tegra_at};
pub use meminfo::{Meminfo, SwapDev};
pub use probe::{ProbeError, ProbeOptions, ProbeReport, capped_target, probe};
