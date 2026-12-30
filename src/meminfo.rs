//! /proc/meminfo + swap/zram parsing. Missing fields are `None`, never errors.

use std::fs;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meminfo {
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub committed_as_kb: Option<u64>,
    pub cma_total_kb: Option<u64>,
    pub cma_free_kb: Option<u64>,
    pub dirty_kb: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwapDev {
    pub filename: String,
    pub kind: String,
    pub size_kb: u64,
    pub used_kb: u64,
}

impl SwapDev {
    pub fn is_zram(&self) -> bool {
        self.filename.contains("zram")
    }
}

fn kb_of(line: &str, key: &str) -> Option<u64> {
    let mut it = line.split_whitespace();
    let k = it.next()?;
    if k != format!("{key}:") { return None; }
    it.next().and_then(|v| v.parse().ok())
}

impl Meminfo {
    pub fn parse(text: &str) -> Option<Meminfo> {
        let get = |key: &str| text.lines().find_map(|l| kb_of(l, key));
        let m = Meminfo {
            mem_total_kb: get("MemTotal")?,
            mem_available_kb: get("MemAvailable")?,
            swap_total_kb: get("SwapTotal").unwrap_or(0),
            swap_free_kb: get("SwapFree").unwrap_or(0),
            committed_as_kb: get("Committed_AS"),
            cma_total_kb: get("CmaTotal"),
            cma_free_kb: get("CmaFree"),
            dirty_kb: get("Dirty"),
        };
        Some(m)
    }

    pub fn from_proc() -> std::io::Result<Meminfo> {
        let t = fs::read_to_string("/proc/meminfo")?;
        Meminfo::parse(&t).ok_or_else(|| std::io::Error::other("MemTotal/MemAvailable missing from /proc/meminfo"))
    }

    /// Active swap devices from /proc/swaps (missing file → empty, e.g. containers).
    pub fn swap_devices() -> Vec<SwapDev> {
        let Ok(t) = fs::read_to_string("/proc/swaps") else { return Vec::new() };
        t.lines().skip(1).filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() >= 5 {
                Some(SwapDev { filename: f[0].into(), kind: f[1].into(),
                    size_kb: f[2].parse().unwrap_or(0), used_kb: f[3].parse().unwrap_or(0) })
            } else { None }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "MemTotal:       128702716 kB\nMemFree:         2000000 kB\nMemAvailable:   37773720 kB\nBuffers:          500000 kB\nSwapTotal:      50331640 kB\nSwapFree:       42154140 kB\nDirty:           4557296 kB\nCommitted_AS:   46526856 kB\nCmaTotal:         524288 kB\nCmaFree:            1428 kB\n";

    #[test]
    fn parses_fields() {
        let m = Meminfo::parse(SAMPLE).unwrap();
        assert_eq!(m.mem_total_kb, 128702716);
        assert_eq!(m.mem_available_kb, 37773720);
        assert_eq!(m.swap_total_kb, 50331640);
        assert_eq!(m.committed_as_kb, Some(46526856));
        assert_eq!(m.cma_free_kb, Some(1428));
        assert_eq!(m.dirty_kb, Some(4557296));
    }

    #[test]
    fn missing_optional_is_none_not_error() {
        let m = Meminfo::parse("MemTotal: 100 kB\nMemAvailable: 50 kB\n").unwrap();
        assert_eq!(m.swap_total_kb, 0);
        assert_eq!(m.committed_as_kb, None);
        assert!(Meminfo::parse("nonsense").is_none());
    }

    #[test]
    fn real_thor_fixture_parses() {
        const F: &str = include_str!("../tests/data/meminfo-thor-2026-12-30.txt");
        let m = Meminfo::parse(F).expect("fixture");
        assert!(m.mem_total_kb > 100_000_000); // 128 GiB box
        assert!(m.mem_available_kb > 1_000_000);
    }
}
