//! UmaBudget + MemoryGuard: the measured-cliff admission policy.

use crate::meminfo::{Meminfo, SwapDev};

/// Cliff fractions of the CURRENT free pool (MemAvailable) at which a fresh
/// allocation starts degrading / is expected to fail. Defaults are the values
/// MEASURED on Jetson AGX Thor (see PROVENANCE.md); re-measure per hardware.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CliffModel {
    pub cliff_low: f64,   // 0.755: write bandwidth still ~67 GB/s at/below this
    pub cliff_high: f64,  // 0.906: bandwidth already collapsed 7.6x by this fraction
}

impl Default for CliffModel {
    fn default() -> Self { Self { cliff_low: 0.755, cliff_high: 0.906 } }
}

impl CliffModel {
    pub fn new(cliff_low: f64, cliff_high: f64) -> Option<Self> {
        if cliff_low > 0.0 && cliff_low < cliff_high && cliff_high <= 4.0 { Some(Self { cliff_low, cliff_high }) } else { None }
    }
}

/// Snapshot of the unified-memory budget under the cliff model.
#[derive(Debug, Clone)]
pub struct UmaBudget {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub committed_estimate_bytes: u64, // Committed_AS if present, else total-available
    pub safe_ceiling_bytes: u64,      // cliff_low * available
    pub hard_ceiling_bytes: u64,      // cliff_high * available
    pub swap_total_bytes: u64,
    pub swap_free_bytes: u64,
    pub zram_bytes: u64,              // swap on zram is compressed RAM: NOT spare capacity
    pub cma_free_bytes: Option<u64>,
    pub model: CliffModel,
}

impl UmaBudget {
    pub fn from_meminfo(mi: &Meminfo, swaps: &[SwapDev], model: CliffModel) -> UmaBudget {
        let kb = |v: u64| v.saturating_mul(1024);
        let available = kb(mi.mem_available_kb);
        UmaBudget {
            total_bytes: kb(mi.mem_total_kb),
            available_bytes: available,
            committed_estimate_bytes: kb(mi.committed_as_kb.unwrap_or(mi.mem_total_kb - mi.mem_available_kb)),
            safe_ceiling_bytes: (available as f64 * model.cliff_low) as u64,
            hard_ceiling_bytes: (available as f64 * model.cliff_high) as u64,
            swap_total_bytes: kb(mi.swap_total_kb),
            swap_free_bytes: kb(mi.swap_free_kb),
            zram_bytes: swaps.iter().filter(|s| s.is_zram()).map(|s| kb(s.size_kb)).sum(),
            cma_free_bytes: mi.cma_free_kb.map(kb),
            model,
        }
    }

    pub fn snapshot() -> std::io::Result<UmaBudget> {
        let mi = Meminfo::from_proc()?;
        Ok(UmaBudget::from_meminfo(&mi, &Meminfo::swap_devices(), CliffModel::default()))
    }

    /// Stable schema uma-guard/v1 (hand-rolled, no serde — box-state convention).
    pub fn to_json(&self, unix_ts: f64) -> String {
        let g = |b: u64| b as f64 / (1024.0 * 1024.0 * 1024.0);
        format!(
            "{{\"schema\":\"uma-guard/v1\",\"unix_ts\":{unix_ts:.3},\"total_gib\":{:.3},\"available_gib\":{:.3},\"committed_estimate_gib\":{:.3},\"safe_ceiling_gib\":{:.3},\"hard_ceiling_gib\":{:.3},\"cliff_low\":{:.3},\"cliff_high\":{:.3},\"swap_total_gib\":{:.3},\"swap_free_gib\":{:.3},\"zram_gib\":{:.3},\"cma_free_gib\":{},\"bytes\":{{\"available\":{},\"safe_ceiling\":{},\"hard_ceiling\":{}}}}}",
            g(self.total_bytes), g(self.available_bytes), g(self.committed_estimate_bytes),
            g(self.safe_ceiling_bytes), g(self.hard_ceiling_bytes),
            self.model.cliff_low, self.model.cliff_high,
            g(self.swap_total_bytes), g(self.swap_free_bytes), g(self.zram_bytes),
            match self.cma_free_bytes { Some(c) => format!("{:.3}", g(c)), None => "null".into() },
            self.available_bytes, self.safe_ceiling_bytes, self.hard_ceiling_bytes)
    }
}

/// One admission decision. Reasons carry the numbers that produced them.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Ok,
    Throttle(String),
    Refuse(String),
}

impl Verdict {
    pub fn kind(&self) -> &'static str {
        match self { Verdict::Ok => "ok", Verdict::Throttle(_) => "throttle", Verdict::Refuse(_) => "refuse" }
    }
}

pub struct MemoryGuard { pub model: CliffModel }

impl Default for MemoryGuard { fn default() -> Self { Self { model: CliffModel::default() } } }

impl MemoryGuard {
    pub fn new() -> MemoryGuard { MemoryGuard::default() }
    pub fn with_model(model: CliffModel) -> MemoryGuard { MemoryGuard { model } }

    /// Pure math against a known budget — what the unit tests pin down.
    /// Hardware wording follows [`MemoryGuard::admit_against_hw`] with the
    /// real device identity.
    pub fn admit_against(&self, b: &UmaBudget, requested_bytes: u64) -> Verdict {
        self.admit_against_hw(b, requested_bytes, crate::hw::is_nvidia_tegra())
    }

    /// Same admission math with an injectable hardware identity
    /// (`tegra = true` ⇔ NVIDIA Tegra/Jetson-class, the only platform where
    /// this cliff has actually been measured). Kept public so downstream
    /// tools and the regression tests can exercise both message paths.
    ///
    /// Honesty rule: Xid 109/31 loud-fault claims appear ONLY on Tegra —
    /// on other hardware the cliff is an unvalidated envelope and the
    /// stated risk is kernel OOM / loud faults in general, per
    /// board-lane-2026-12-30 IMPROVEMENTS #2 (UNO Q witnessed Thor wording
    /// printed on foreign hardware).
    pub fn admit_against_hw(&self, b: &UmaBudget, requested_bytes: u64, tegra: bool) -> Verdict {
        if b.available_bytes == 0 {
            return Verdict::Refuse("MemAvailable is 0".into());
        }
        let ratio = requested_bytes as f64 / b.available_bytes as f64;
        let r = format!("requested={requested_bytes} available={} ratio={ratio:.3}", b.available_bytes);
        if ratio < self.model.cliff_low {
            Verdict::Ok
        } else if ratio < self.model.cliff_high {
            Verdict::Throttle(if tegra {
                format!("write-degradation zone {r}: expect >>7x bandwidth collapse (Thor: 67.2->8.8 GB/s)")
            } else {
                format!("write-degradation zone {r}: unvalidated envelope — defaults are Jetson AGX Thor measurements (67.2->8.8 GB/s there); this hardware's cliff is unmeasured, run probe")
            })
        } else {
            Verdict::Refuse(if tegra {
                format!("at/above cliff_high {r}: Thor faults LOUD at 1.000-1.057x (Xid 109/31), 0.906x already 20x degraded")
            } else {
                format!("at/above cliff_high {r}: unvalidated envelope — defaults are Jetson AGX Thor measurements; on THIS hardware expect kernel OOM kill or loud driver/GPU faults before silent corruption, exact cliff unmeasured here, run probe")
            })
        }
    }

    /// Live admission against current /proc/meminfo. Unreadable meminfo => Refuse
    /// (a guard that guesses is worse than one that stops).
    pub fn admit(&self, requested_bytes: u64) -> Verdict {
        match UmaBudget::snapshot() {
            Ok(b) => self.admit_against(&b, requested_bytes),
            Err(e) => Verdict::Refuse(format!("cannot read /proc/meminfo: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meminfo::Meminfo;

    fn budget_with_available(avail_kb: u64) -> UmaBudget {
        let mi = Meminfo { mem_total_kb: 128 * 1024 * 1024, mem_available_kb: avail_kb,
            swap_total_kb: 50 * 1024 * 1024, swap_free_kb: 40 * 1024 * 1024,
            committed_as_kb: Some(45 * 1024 * 1024), ..Default::default() };
        UmaBudget::from_meminfo(&mi, &[], CliffModel::default())
    }

    const KIB: u64 = 1024;

    #[test]
    fn verdict_math_boundaries() {
        let g = MemoryGuard::new();
        let b = budget_with_available(100 * 1024 * 1024); // 100 GiB available
        assert_eq!(g.admit_against(&b, 50 * 1024 * 1024 * KIB).kind(), "ok");
        let f64gib = 1024.0f64.powi(3);
        // just below cliff_low stays ok, just above enters throttle (edge exactness
        // is float-fragile by design; the zone is what matters)
        assert_eq!(g.admit_against(&b, (100.0 * f64gib * 0.754) as u64).kind(), "ok");
        assert_eq!(g.admit_against(&b, (100.0 * f64gib * 0.756) as u64).kind(), "throttle");
        let mid = 80 * 1024 * 1024 * KIB; // 0.80x
        assert_eq!(g.admit_against(&b, mid).kind(), "throttle");
        // at/above cliff_high => refuse (boundary is a strict <)
        let at_high = (100.0 * 1024.0f64.powi(3) * 0.907) as u64;
        assert_eq!(g.admit_against(&b, at_high).kind(), "refuse");
        assert_eq!(g.admit_against(&b, 150 * 1024 * 1024 * KIB).kind(), "refuse"); // oversubscribe
        let empty = budget_with_available(0);
        assert_eq!(g.admit_against(&empty, 1).kind(), "refuse");
    }

    #[test]
    fn ceilings_follow_model() {
        let b = budget_with_available(100 * 1024 * 1024);
        let gib = 1024u64 * 1024 * 1024;
        assert_eq!(b.safe_ceiling_bytes, (100.0 * gib as f64 * 0.755) as u64);
        assert_eq!(b.hard_ceiling_bytes, (100.0 * gib as f64 * 0.906) as u64);
        assert_eq!(b.committed_estimate_bytes, 45 * 1024 * 1024 * KIB);
    }

    #[test]
    fn refuse_wording_follows_hardware() {
        // Board-lane IMPROVEMENTS #2 regression: Thor/Xid claims ONLY on Tegra.
        let g = MemoryGuard::new();
        let b = budget_with_available(100 * 1024 * 1024);
        let oversub = 150 * 1024 * 1024 * KIB;
        let on_thor = g.admit_against_hw(&b, oversub, true);
        let on_other = g.admit_against_hw(&b, oversub, false);
        let Verdict::Refuse(thor_msg) = on_thor else { panic!("expected refuse") };
        let Verdict::Refuse(other_msg) = on_other else { panic!("expected refuse") };
        assert!(thor_msg.contains("Xid 109/31"), "{thor_msg}");
        assert!(thor_msg.contains("Thor faults LOUD"), "{thor_msg}");
        assert!(!other_msg.contains("Xid"), "foreign hw must not claim Xid: {other_msg}");
        assert!(!other_msg.contains("Thor faults"), "{other_msg}");
        assert!(other_msg.contains("unvalidated envelope"), "{other_msg}");
        assert!(other_msg.contains("kernel OOM"), "{other_msg}");
        // Same split for the throttle band.
        let mid = 80 * 1024 * 1024 * KIB;
        let Verdict::Throttle(t_thor) = g.admit_against_hw(&b, mid, true) else { panic!() };
        let Verdict::Throttle(t_other) = g.admit_against_hw(&b, mid, false) else { panic!() };
        assert!(t_thor.contains("Thor: 67.2->8.8"), "{t_thor}");
        assert!(t_other.contains("unvalidated envelope"), "{t_other}");
        // Live path on this machine: verdict must match what detection says.
        let live = g.admit(20 * 1024 * 1024 * 1024 * 1024); // absurdly large
        if let Verdict::Refuse(msg) = &live {
            let tegra = crate::hw::is_nvidia_tegra();
            assert_eq!(msg.contains("Xid"), tegra, "live message vs detection: {msg} (tegra={tegra})");
        }
    }

    #[test]
    fn json_schema_stable() {
        let b = budget_with_available(100 * 1024 * 1024);
        let j = b.to_json(1798627328.5);
        assert!(j.contains("\"schema\":\"uma-guard/v1\""));
        assert!(j.contains("\"cliff_low\":0.755") && j.contains("\"cliff_high\":0.906"));
        assert!(j.contains("\"cma_free_gib\":null"));
        // valid-ish JSON: braces balanced
        assert!(j.starts_with('{') && j.ends_with('}'));
    }
}
