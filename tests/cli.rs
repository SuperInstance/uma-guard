//! CLI contract regressions (board-lane-2026-12-30 IMPROVEMENTS #2/#4/#5):
//! --version, usage-to-stderr with exit 2, and the gib_s_* RESULT unit keys.

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_uma-guard")
}

fn run(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(bin()).args(args).output().expect("cli runs");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn version_flag_exits_zero() {
    let (so, se, rc) = run(&["--version"]);
    assert_eq!(rc, 0, "stderr: {se}");
    assert_eq!(so.trim(), format!("uma-guard {}", env!("CARGO_PKG_VERSION")), "{so}");
    assert!(se.is_empty(), "{se}");
    // also on subcommands (0.1.1: --version accepted family-wide)
    let (so2, _, rc2) = run(&["status", "--version"]);
    assert_eq!(rc2, 0);
    assert_eq!(so2.trim(), format!("uma-guard {}", env!("CARGO_PKG_VERSION")));
    let (_, _, rc3) = run(&["-V"]);
    assert_eq!(rc3, 0);
}

#[test]
fn bare_and_unknown_print_usage_to_stderr_rc2() {
    // 0.1.0: usage went to STDOUT (bare/unknown rc=1; --version fell through).
    let (so, se, rc) = run(&[]);
    assert_eq!(rc, 2, "bare invocation must exit 2");
    assert!(so.is_empty(), "usage must NOT be on stdout: {so}");
    assert!(se.contains("uma-guard ["), "usage on stderr: {se}");
    let (so, se, rc) = run(&["frobnicate"]);
    assert_eq!(rc, 2, "unknown command must exit 2");
    assert!(so.is_empty() && se.contains("uma-guard ["), "{so}|{se}");
    let (_, _, rc) = run(&["admit"]);
    assert_eq!(rc, 2, "admit without BYTES is a usage error");
    let (_, _, rc) = run(&["watch"]);
    assert_eq!(rc, 2, "watch without N is a usage error");
}

#[test]
fn probe_result_lines_carry_gib_s_keys_and_legacy_alias() {
    // 0.1.0 printed only gbps_first=… although the value was GiB/s (8x
    // ambiguity, IMPROVEMENTS #4). 0.1.1: honest keys first, legacy key
    // emitted alongside for one release with the SAME value.
    let (so, _se, rc) = run(&["probe", "--max-gib", "0.02"]);
    assert!(rc == 0 || rc == 2, "probe should not abort at 20 MiB (rc={rc}): {so}");
    if rc == 0 {
        assert!(so.contains("first=") && so.contains(" GiB/s"), "human line: {so}");
        let result = so.lines().find(|l| l.starts_with("RESULT probe ")).expect("RESULT line");
        let grab = |k: &str| -> Option<f64> {
            result.split_whitespace().find_map(|t| t.strip_prefix(&format!("{k}=")).and_then(|v| v.parse().ok()))
        };
        let new = grab("gib_s_first").expect("gib_s_first present");
        let legacy = grab("gbps_first").expect("deprecated gbps_first kept for one release");
        assert_eq!(new, legacy, "legacy alias must carry the same value");
        assert!(grab("gib_s_last").is_some() && grab("gbps_last").is_some());
    }
}

#[test]
fn status_and_admit_still_work() {
    let (so, _se, rc) = run(&["status"]);
    assert_eq!(rc, 0, "{so}");
    assert!(so.starts_with("avail="), "{so}");
    let (so, _se, rc) = run(&["admit", "64G"]);
    // on a small board: refuse rc=4; on 128G Thor: ok/throttle — either is fine
    assert!(matches!(rc, 0 | 3 | 4), "rc={rc}: {so}");
    assert!(so.contains("verdict="), "{so}");
    // the message wording must be hardware-honest on whatever box runs this
    if rc == 4 {
        let tegra = uma_guard::is_nvidia_tegra();
        assert_eq!(so.contains("Xid"), tegra, "live refuse wording: {so} (tegra={tegra})");
    }
}
