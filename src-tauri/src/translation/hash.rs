//! Length-prefixed FNV-1a preserves saved translation identities across application upgrades.

pub(crate) struct StableHasher(u64);

impl StableHasher {
    pub(crate) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(super) fn write_with_length(&mut self, value: &str, width: usize) {
        let length = (value.len() as u64).to_le_bytes();
        for byte in length[..width].iter().copied().chain(value.bytes()) {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub(crate) fn finish_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

/// Build the common draft identity prefix. The writer uses its native word
/// size, and transfer validation also accepts drafts written on the other size.
pub(super) fn draft_identity_hasher(
    source: &str,
    source_language: &str,
    target_language: &str,
    model: &str,
    quality: &str,
    repair: &str,
    width: usize,
) -> StableHasher {
    let mut hash = StableHasher::new();
    for part in [
        source,
        source_language,
        target_language,
        model,
        quality,
        repair,
    ] {
        hash.write_with_length(part, width);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::StableHasher;

    #[test]
    fn length_prefix_separates_part_boundaries() {
        let mut joined = StableHasher::new();
        joined.write_with_length("ab", 8);
        joined.write_with_length("c", 8);
        let mut shifted = StableHasher::new();
        shifted.write_with_length("a", 8);
        shifted.write_with_length("bc", 8);

        assert_ne!(joined.finish_hex(), shifted.finish_hex());
    }
}
