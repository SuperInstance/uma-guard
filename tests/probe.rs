//! CI-safe probe: hard-capped at 64 MiB. If mmap is unsupported (non x86_64/aarch64)
//! the probe reports Unsupported and we assert the error is clean, not a crash.

use uma_guard::{probe, capped_target, ProbeError, ProbeOptions};

const MIB: u64 = 1024 * 1024;

#[test]
fn probe_capped_64mib() {
    let o = ProbeOptions { requested_bytes: 64 * MIB, max_bytes: 64 * MIB,
        segment_bytes: 16 * MIB, page_bytes: 4096, min_keep_available_bytes: 128 * MIB,
        ..Default::default() };
    match probe(&o) {
        Ok(r) => {
            assert!(r.mapped_bytes <= 64 * MIB + 4096);
            assert!(r.touched_pages > 0);
            assert_eq!(r.touched_pages, r.mapped_bytes / 4096);
            assert!(r.gib_s_first > 0.0);
            assert!(r.elapsed_s < 60.0);
        }
        Err(ProbeError::Unsupported) => {} // non-supported arch: fine in CI
        Err(ProbeError::Meminfo(_)) => {}  // container without /proc/meminfo
        Err(e) => panic!("unexpected probe error: {e:?}"),
    }
}

#[test]
fn cap_never_exceeds_half_available() {
    // 1 GiB available -> probe may map at most 512 MiB regardless of request.
    assert_eq!(capped_target(900 * MIB, 4 * 1024 * MIB, 1024 * MIB), 512 * MIB);
}

#[test]
fn zero_request_is_rejected() {
    let o = ProbeOptions { requested_bytes: 0, ..Default::default() };
    assert_eq!(probe(&o).err(), Some(ProbeError::RequestedZero));
}
