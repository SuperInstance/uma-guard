//! uma-guard CLI. RESULT lines are grep-friendly (box-state convention).

use uma_guard::{CliffModel, MemoryGuard, ProbeOptions, UmaBudget, Verdict};
use std::time::{SystemTime, UNIX_EPOCH};

fn gib(b: u64) -> f64 { b as f64 / (1024.0 * 1024.0 * 1024.0) }

fn ts() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

fn budget(model: CliffModel) -> Result<UmaBudget, String> {
    use uma_guard::Meminfo;
    let mi = Meminfo::from_proc().map_err(|e| e.to_string())?;
    Ok(UmaBudget::from_meminfo(&mi, &Meminfo::swap_devices(), model))
}

fn print_human(b: &UmaBudget) {
    println!("avail={:.1}G total={:.1}G safe_ceiling={:.1}G ({:.3}x avail) cliff_high={:.1}G ({:.3}x avail) swap_free={:.1}G zram={:.1}G committed={:.1}G",
        gib(b.available_bytes), gib(b.total_bytes), gib(b.safe_ceiling_bytes), b.model.cliff_low,
        gib(b.hard_ceiling_bytes), b.model.cliff_high, gib(b.swap_free_bytes), gib(b.zram_bytes),
        gib(b.committed_estimate_bytes));
    println!("RESULT avail_bytes={} safe_ceiling_bytes={} hard_ceiling_bytes={} cliff_low={:.3} cliff_high={:.3} zram_bytes={}",
        b.available_bytes, b.safe_ceiling_bytes, b.hard_ceiling_bytes, b.model.cliff_low, b.model.cliff_high, b.zram_bytes);
}

fn cmd_status(json: bool) -> i32 {
    match budget(CliffModel::default()) {
        Ok(b) => { if json { println!("{}", b.to_json(ts())); } else { print_human(&b); } 0 }
        Err(e) => { println!("RESULT error=meminfo_unreadable reason={e:?}"); 2 }
    }
}

fn cmd_admit(bytes: u64) -> i32 {
    let v = MemoryGuard::new().admit(bytes);
    let msg = match &v { Verdict::Ok => String::new(), Verdict::Throttle(r) | Verdict::Refuse(r) => format!(" reason={r:?}") };
    println!("verdict={} requested={bytes}{}", v.kind(), msg);
    println!("RESULT admit={} requested_bytes={bytes}{msg}", v.kind());
    match v { Verdict::Ok => 0, Verdict::Throttle(_) => 3, Verdict::Refuse(_) => 4 }
}

fn cmd_probe(max_gib: f64) -> i32 {
    let cap = (max_gib * (1024.0 * 1024.0 * 1024.0)) as u64;
    let o = ProbeOptions { requested_bytes: cap, max_bytes: cap, ..Default::default() };
    match uma_guard::probe(&o) {
        Ok(r) => {
            println!("probe mapped={:.2}G touched_pages={} first={:.1} GiB/s last={:.1} GiB/s slowdown_at={} aborted={}",
                gib(r.mapped_bytes), r.touched_pages, r.gib_s_first, r.gib_s_last,
                match r.slowdown_at_bytes { Some(b) => format!("{:.2}G", gib(b)), None => "none".into() },
                match &r.aborted { Some(a) => format!("{a:?}"), None => "none".into() });
            // gib_s_* is the honest unit (GiB/s). gbps_* repeats the same value
            // for one release (0.1.0 compatibility, deprecated — removed in
            // 0.2.0); it was never Gbit/s. See CHANGELOG 0.1.1.
            println!("RESULT probe mapped_bytes={} touched_pages={} gib_s_first={:.2} gib_s_last={:.2} gbps_first={:.2} gbps_last={:.2} slowdown_at_bytes={} elapsed_s={:.2}",
                r.mapped_bytes, r.touched_pages, r.gib_s_first, r.gib_s_last,
                r.gib_s_first, r.gib_s_last,
                r.slowdown_at_bytes.unwrap_or(0), r.elapsed_s);
            if r.slowdown_at_bytes.is_some() { 5 } else { 0 }
        }
        Err(e) => { println!("RESULT probe=error error={e:?}"); 2 }
    }
}

fn cmd_watch(n: u64, ms: u64) -> i32 {
    for i in 0..n {
        match budget(CliffModel::default()) {
            Ok(b) => println!("RESULT watch[{i}] avail_bytes={} safe_ceiling_bytes={} hard_ceiling_bytes={}",
                b.available_bytes, b.safe_ceiling_bytes, b.hard_ceiling_bytes),
            Err(e) => { println!("RESULT watch error={e:?}"); return 2; }
        }
        if i + 1 < n { std::thread::sleep(std::time::Duration::from_millis(ms)); }
    }
    0
}

fn parse_bytes(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_uppercase();
    let (num, mul): (&str, u64) = if let Some(v) = s.strip_suffix("GIB").or(s.strip_suffix('G')) { (v, 1024*1024*1024) }
        else if let Some(v) = s.strip_suffix("MIB").or(s.strip_suffix('M')) { (v, 1024*1024) }
        else if let Some(v) = s.strip_suffix("KIB").or(s.strip_suffix('K')) { (v, 1024) }
        else { (s.as_str(), 1) };
    num.trim().parse::<f64>().ok().filter(|f| *f >= 0.0).map(|f| (f * mul as f64) as u64)
}

fn usage() {
    // Usage/IO errors exit 2 (box-state family convention, 0.1.1).
    eprintln!("uma-guard [--version] [status [--json] | admit BYTES | probe [--max-gib N] | watch N [ms]]");
    eprintln!("BYTES accept plain bytes or K/M/G suffixes. probe caps at min(requested, --max-gib, 50% MemAvailable).");
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // --version works standalone and on every subcommand invocation.
    if a.iter().any(|s| s == "--version" || s == "-V") {
        println!("uma-guard {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }
    if a.iter().any(|s| s == "--help" || s == "-h") {
        usage();
        std::process::exit(0);
    }
    let code = match a.first().map(String::as_str) {
        Some("status") => cmd_status(a.iter().any(|s| s == "--json")),
        Some("admit") => match a.get(1).and_then(|s| parse_bytes(s)) {
            Some(b) => cmd_admit(b), None => { usage(); 2 } },
        Some("probe") => {
            let max = a.iter().position(|s| s == "--max-gib").and_then(|i| a.get(i + 1)).and_then(|s| s.parse::<f64>().ok())
                .filter(|f| *f > 0.0 && *f <= 64.0).unwrap_or(2.0);
            cmd_probe(max)
        }
        Some("watch") => match a.get(1).and_then(|s| s.parse::<u64>().ok()) {
            Some(n) if n > 0 => cmd_watch(n.min(10_000), a.get(2).and_then(|s| s.parse::<u64>().ok()).unwrap_or(1000)),
            _ => { usage(); 2 } },
        _ => { usage(); 2 }
    };
    std::process::exit(code);
}
