//! mmap-pressure probe: empirically find THIS box's current cliff.
//! Safety invariants: cap = min(requested, max_bytes, 50% of MemAvailable at start);
//! re-check availability between segments; MADV_DONTNEED + munmap cleanup; never mlock.

use crate::meminfo::Meminfo;
use crate::os;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq)]
pub enum ProbeError { Unsupported, Meminfo(String), MapFailed(i64), RequestedZero }

#[derive(Debug, Clone)]
pub struct ProbeSegment { pub end_bytes: u64, pub gib_per_s: f64 }

#[derive(Debug, Clone)]
pub struct ProbeReport {
    pub mapped_bytes: u64,
    pub touched_pages: u64,
    pub segments: Vec<ProbeSegment>,
    pub gbps_first: f64,
    pub gbps_last: f64,
    /// First segment end where bandwidth fell below slowdown_ratio * first, if any.
    pub slowdown_at_bytes: Option<u64>,
    pub aborted: Option<String>,
    pub elapsed_s: f64,
}

#[derive(Debug, Clone)]
pub struct ProbeOptions {
    pub requested_bytes: u64,
    pub max_bytes: u64,
    pub segment_bytes: u64,
    pub page_bytes: u64,
    pub slowdown_ratio: f64,
    /// Abort mid-probe when MemAvailable drops below this absolute floor.
    pub min_keep_available_bytes: u64,
}

impl Default for ProbeOptions {
    fn default() -> Self {
        Self { requested_bytes: 0, max_bytes: 2 * GIB, segment_bytes: GIB,
               page_bytes: 4096, slowdown_ratio: 0.35, min_keep_available_bytes: GIB }
    }
}

pub const GIB: u64 = 1024 * 1024 * 1024;

/// Effective cap: min(requested, max_bytes, 50% of current MemAvailable).
pub fn capped_target(requested: u64, max_bytes: u64, available_bytes: u64) -> u64 {
    requested.min(max_bytes).min(available_bytes / 2)
}

pub fn probe(o: &ProbeOptions) -> Result<ProbeReport, ProbeError> {
    if !os::SUPPORTED { return Err(ProbeError::Unsupported); }
    if o.requested_bytes == 0 { return Err(ProbeError::RequestedZero); }
    let mi = Meminfo::from_proc().map_err(|e| ProbeError::Meminfo(e.to_string()))?;
    let target = capped_target(o.requested_bytes, o.max_bytes, mi.mem_available_kb * 1024);
    if target < o.page_bytes { return Err(ProbeError::MapFailed(12)); } // ENOMEM, too tight to be safe
    let len = (target.div_ceil(o.page_bytes)) * o.page_bytes; // page-multiple

    let base = unsafe { os::mmap_anon(len as i64, os::PROT_READ | os::PROT_WRITE,
        os::MAP_PRIVATE | os::MAP_ANONYMOUS | os::MAP_NORESERVE) }
        .map_err(ProbeError::MapFailed)?;

    let mut segs: Vec<ProbeSegment> = Vec::new();
    let mut touched: u64 = 0;
    let mut aborted: Option<String> = None;
    let t0 = Instant::now();
    let mut done: u64 = 0;
    let mut last_t = t0;

    while done < len {
        let end = (done + o.segment_bytes).min(len);
        let now = Meminfo::from_proc().map_err(|e| ProbeError::Meminfo(e.to_string()))?;
        if now.mem_available_kb * 1024 < o.min_keep_available_bytes.max(end - done) {
            aborted = Some(format!("MemAvailable guard tripped at {} GiB touched", done / GIB));
            break;
        }
        let mut off = done;
        while off < end {
            unsafe { core::ptr::write_volatile((base + off as i64) as *mut u8, 0xAB); }
            touched += 1;
            off += o.page_bytes;
        }
        let dt = last_t.elapsed().as_secs_f64().max(1e-9);
        last_t = Instant::now();
        segs.push(ProbeSegment { end_bytes: end, gib_per_s: ((end - done) as f64 / GIB as f64) / dt });
        done = end;
    }

    // Cleanup: hand pages back, then unmap. DONTNEED failure is not fatal.
    unsafe { let _ = os::madvise(base, len as i64, os::MADV_DONTNEED); }
    unsafe { let _ = os::munmap(base, len as i64); }

    let gbps_first = segs.first().map(|s| s.gib_per_s).unwrap_or(0.0);
    let gbps_last = segs.last().map(|s| s.gib_per_s).unwrap_or(0.0);
    let slowdown_at_bytes = segs.iter().find(|s| s.gib_per_s < o.slowdown_ratio * gbps_first)
        .map(|s| s.end_bytes);
    Ok(ProbeReport { mapped_bytes: len, touched_pages: touched, segments: segs,
        gbps_first, gbps_last, slowdown_at_bytes, aborted, elapsed_s: t0.elapsed().as_secs_f64() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::CliffModel;
    #[test]
    fn cap_is_min_of_three() {
        assert_eq!(capped_target(100, 80, 1000), 80);      // max binds
        assert_eq!(capped_target(10, 80, 1000), 10);       // request binds
        assert_eq!(capped_target(500, 800, 100), 50);      // 50% available binds
        assert_eq!(capped_target(0, 800, 100), 0);
    }
    #[test]
    fn cliff_model_validation() {
        assert!(CliffModel::new(0.5, 0.4).is_none());
        assert!(CliffModel::new(0.0, 1.0).is_none());
        assert!(CliffModel::new(0.755, 0.906).is_some());
    }
}
