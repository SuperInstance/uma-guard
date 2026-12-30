//! Zero-dep hardware identity: does THIS machine actually deserve the
//! Thor-specific cliff wording? The write-cliff constants (cliff_low=0.755,
//! cliff_high=0.906, Xid 109/31 loud-fault band) were MEASURED on Jetson AGX
//! Thor only — printing them as fact on other boards overstates the evidence
//! (witnessed on UNO Q, board-lane-2026-12-30 IMPROVEMENTS #2).

/// True when this machine is (very likely) an NVIDIA Tegra/Jetson-class
/// device — i.e. the platform family the cliff defaults were measured on.
/// Detection is file-based, never networked, and FAILS CLOSED: unreadable
/// or absent identity files return false, so Thor-specific claims only
/// appear where Tegra compatibility strings were actually seen.
pub fn is_nvidia_tegra() -> bool {
    let dt = ["/proc/device-tree/compatible", "/sys/firmware/devicetree/base/compatible"];
    let dmi_vendor = "/sys/class/dmi/id/sys_vendor";
    let dmi_board = "/sys/class/dmi/id/board_name";
    is_nvidia_tegra_at(&dt, dmi_vendor, dmi_board)
}

/// Injectable path version — what the regression tests pin down.
pub fn is_nvidia_tegra_at(dt_paths: &[&str], dmi_vendor: &str, dmi_board: &str) -> bool {
    for p in dt_paths {
        if let Ok(raw) = std::fs::read(p) {
            // compatible is a NUL-separated list of <vendor>,<board> strings
            for entry in raw.split(|b| *b == 0) {
                if std::str::from_utf8(entry).map(|s| s.contains("nvidia,tegra")).unwrap_or(false) {
                    return true;
                }
            }
        }
    }
    // x86 Jetson-style boards expose DMI instead of a device tree
    let v = std::fs::read_to_string(dmi_vendor).unwrap_or_default();
    let b = std::fs::read_to_string(dmi_board).unwrap_or_default();
    v.trim().eq_ignore_ascii_case("NVIDIA") && b.trim().eq_ignore_ascii_case("Jetson")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tegra_detected_only_from_compatibility_strings() {
        let dir = std::env::temp_dir().join(format!("ug-hw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tegra = dir.join("compat-tegra");
        std::fs::write(&tegra, "nvidia,p4071-0000+p3834-0008\0nvidia,tegra264\0").unwrap();
        let qcom = dir.join("compat-qcom");
        std::fs::write(&qcom, "qualcomm,iq8075\0").unwrap();
        let missing = dir.join("nope");
        assert!(is_nvidia_tegra_at(&[tegra.to_str().unwrap()], "/nonexistent-v", "/nonexistent-b"));
        assert!(!is_nvidia_tegra_at(&[qcom.to_str().unwrap()], "/nonexistent-v", "/nonexistent-b"));
        assert!(!is_nvidia_tegra_at(&[missing.to_str().unwrap()], "/nonexistent-v", "/nonexistent-b"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
