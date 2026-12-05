//! Memory admission for paired passages on Linux integrated GPUs. Check between pairs,
//! after the shared model is resident and the preceding context has dropped.

/// The measured 7B KV cost is 1 GiB per 8,192 tokens. Allow another 256 MiB
/// for compute/driver buffers and reserve 1 GiB for the compositor and reader.
#[cfg_attr(
    any(mobile, not(feature = "native-translation-llama")),
    allow(dead_code)
)]
pub(super) fn admit_pair(total_context_tokens: u32) -> bool {
    let required = 1280 + u64::from(total_context_tokens).div_ceil(8);
    let available = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| available_mib(&text));
    // A test can reduce reported headroom without exhausting the desktop's RAM.
    let ceiling = std::env::var("PAPERCUT_HY_TRIAL_AVAILABLE_MIB")
        .ok()
        .and_then(|n| n.parse().ok());
    let pair = admits_pair(available, ceiling, required);
    eprintln!(
        "Hy-MT3 pair: required_mib={required} available_mib={available:?} ceiling_mib={ceiling:?} slots={}",
        if pair { 2 } else { 1 }
    );
    pair
}

fn available_mib(meminfo: &str) -> Option<u64> {
    let line = meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))?;
    let mut fields = line.split_whitespace();
    let kib: u64 = fields.next()?.parse().ok()?;
    (fields.next() == Some("kB")).then_some(kib / 1024)
}

fn admits_pair(available: Option<u64>, ceiling: Option<u64>, required: u64) -> bool {
    available.is_some_and(|mib| mib.min(ceiling.unwrap_or(u64::MAX)) >= required)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pressure_and_missing_telemetry_fall_back_to_one() {
        assert_eq!(
            available_mib("MemFree: 1000 kB\nMemAvailable: 4096 kB\n"),
            Some(4)
        );
        assert_eq!(available_mib("MemFree: 4096 kB\n"), None);
        assert!(!admits_pair(None, Some(u64::MAX), 1600));
        assert!(admits_pair(Some(3328), None, 3328));
        assert!(!admits_pair(Some(3327), Some(u64::MAX), 3328));
        assert!(!admits_pair(Some(6656), Some(256), 1600));
    }
}
