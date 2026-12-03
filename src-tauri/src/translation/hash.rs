//! Length-prefixed FNV-1a preserves saved translation identities across application upgrades.

pub(crate) struct StableHasher(u64);

impl StableHasher {
    pub(crate) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(crate) fn write_str(&mut self, value: &str) {
        for byte in value.len().to_le_bytes().into_iter().chain(value.bytes()) {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub(crate) fn finish_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::StableHasher;

    #[test]
    fn length_prefix_separates_part_boundaries() {
        let mut joined = StableHasher::new();
        joined.write_str("ab");
        joined.write_str("c");
        let mut shifted = StableHasher::new();
        shifted.write_str("a");
        shifted.write_str("bc");

        assert_ne!(joined.finish_hex(), shifted.finish_hex());
    }
}
