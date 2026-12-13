//! All public quantities are integral GiB, matching the JVM's -Xmx<n>G.
use anyhow::{ensure, Result};
fn limit(physical_kib: Option<u64>, usable_bytes: Option<u64>) -> u64 {
    // Firmware can be unavailable on virtual PCs. Never round up or use swap.
    physical_kib
        .filter(|v| *v != 0)
        .map(|k| k >> 20)
        .or_else(|| usable_bytes.map(|b| b >> 30))
        .unwrap_or(0)
}
#[cfg(windows)]
pub fn installed() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{
        GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };
    let mut kib = 0;
    // SAFETY: both output buffers are initialized, aligned, and live for each synchronous call.
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) } != 0 && kib > 0 {
        return limit(Some(kib), None);
    }
    let mut info = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut info) } != 0 {
        limit(None, Some(info.ullTotalPhys))
    } else {
        0
    }
}
#[cfg(not(windows))]
pub fn installed() -> u64 {
    0
}
pub fn checked(gib: u64, max: u64) -> Result<u64> {
    ensure!(
        max > 0,
        "Cannot determine physical RAM. Check Windows memory information and restart Vale."
    );
    ensure!(
        (1..=max).contains(&gib),
        "Choose between 1 and {max} GB in Settings before playing."
    );
    Ok(gib)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_takes_precedence_and_floor() {
        for n in [2, 4, 8, 12, 16, 32, 64, 128] {
            assert_eq!(limit(Some(n << 20), Some((n - 1) << 30)), n);
            assert_eq!(limit(None, Some((n << 30) + 1234)), n);
        }
        assert_eq!(limit(Some(0), Some((8 << 30) - 1)), 7);
    }
    #[test]
    fn bad_request_cannot_bypass_slider() {
        assert!(checked(0, 8).is_err());
        assert!(checked(9, 8).is_err());
        assert!(checked(u64::MAX, 8).is_err());
        assert_eq!(checked(8, 8).unwrap(), 8);
        assert_eq!(checked(64, 64).unwrap(), 64);
    }
    #[test]
    fn unavailable_is_not_guessed() {
        assert_eq!(limit(None, None), 0);
        assert!(checked(1, 0).is_err());
    }
}
