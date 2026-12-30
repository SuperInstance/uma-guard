//! Raw Linux syscalls via inline asm — keeps the crate dependency-free.
//! Only mmap/munmap/madvise are needed; unsupported arches fail loudly, never fake it.

pub const PROT_READ: i64 = 1;
pub const PROT_WRITE: i64 = 2;
pub const MAP_PRIVATE: i64 = 0x02;
pub const MAP_ANONYMOUS: i64 = 0x20;
pub const MAP_NORESERVE: i64 = 0x4000;
pub const MADV_DONTNEED: i64 = 4;

#[cfg(target_arch = "aarch64")]
unsafe fn syscall6(n: i64, a0: i64, a1: i64, a2: i64, a3: i64, a4: i64, a5: i64) -> i64 {
    let ret: i64;
    core::arch::asm!(
        "svc #0",
        inlateout("x0") a0 => ret,
        inlateout("x1") a1 => _,
        inlateout("x2") a2 => _,
        inlateout("x3") a3 => _,
        inlateout("x4") a4 => _,
        inlateout("x5") a5 => _,
        in("x8") n,
        lateout("x6") _, lateout("x7") _, lateout("x9") _, lateout("x10") _,
        lateout("x11") _, lateout("x12") _, lateout("x13") _, lateout("x14") _,
        lateout("x15") _, lateout("x16") _, lateout("x17") _,
        options(nostack)
    );
    ret
}

#[cfg(target_arch = "x86_64")]
unsafe fn syscall6(n: i64, a0: i64, a1: i64, a2: i64, a3: i64, a4: i64, a5: i64) -> i64 {
    let ret: i64;
    core::arch::asm!(
        "syscall",
        inlateout("rax") n => ret,
        in("rdi") a0, in("rsi") a1, in("rdx") a2,
        in("r10") a3, in("r8") a4, in("r9") a5,
        lateout("rcx") _, lateout("r11") _,
        options(nostack)
    );
    ret
}

#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
unsafe fn syscall6(_n: i64, _a0: i64, _a1: i64, _a2: i64, _a3: i64, _a4: i64, _a5: i64) -> i64 {
    -38 // -ENOSYS
}

fn errno(v: i64) -> Option<i64> {
    // Linux syscalls return -1..-4095 for errors.
    if v < 0 && v >= -4095 { Some(-v) } else { None }
}

/// mmap an anonymous region. Returns the base address on success.
pub unsafe fn mmap_anon(len: i64, prot: i64, flags: i64) -> Result<i64, i64> {
    let n = {
        #[cfg(target_arch = "aarch64")] { 222 }
        #[cfg(target_arch = "x86_64")] { 9 }
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))] { -1 }
    };
    let r = syscall6(n, 0, len, prot, flags, -1, 0);
    match errno(r) { Some(e) => Err(e), None => Ok(r) }
}

pub unsafe fn munmap(addr: i64, len: i64) -> Result<(), i64> {
    let n = {
        #[cfg(target_arch = "aarch64")] { 215 }
        #[cfg(target_arch = "x86_64")] { 11 }
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))] { -1 }
    };
    let r = syscall6(n, addr, len, 0, 0, 0, 0);
    match errno(r) { Some(e) => Err(e), None => Ok(()) }
}

pub unsafe fn madvise(addr: i64, len: i64, advice: i64) -> Result<(), i64> {
    let n = {
        #[cfg(target_arch = "aarch64")] { 221 }
        #[cfg(target_arch = "x86_64")] { 28 }
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))] { -1 }
    };
    let r = syscall6(n, addr, len, advice, 0, 0, 0);
    match errno(r) { Some(e) => Err(e), None => Ok(()) }
}

/// True when this build can actually run the probe.
pub const SUPPORTED: bool = cfg!(any(target_arch = "aarch64", target_arch = "x86_64"));
