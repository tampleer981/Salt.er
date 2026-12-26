//! Shuffling and random identifiers.

use std::hash::{BuildHasher, Hasher, RandomState};

/// A source of random numbers; replaced in tests to make shuffles predictable.
pub trait Random: Send {
    /// Returns a number in `0..bound`; `bound` must be positive.
    fn below(&mut self, bound: usize) -> usize;
}

/// SplitMix64 seeded from the operating system.
pub struct SystemRandom(u64);

impl SystemRandom {
    /// Creates a generator with a fresh seed.
    pub fn new() -> Self {
        // RandomState draws its keys from the operating system's generator.
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(0x9E37_79B9_7F4A_7C15);
        Self(hasher.finish())
    }

    /// Returns the next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

impl Default for SystemRandom {
    fn default() -> Self {
        Self::new()
    }
}

impl Random for SystemRandom {
    fn below(&mut self, bound: usize) -> usize {
        ((u128::from(self.next_u64()) * bound as u128) >> 64) as usize
    }
}

/// Shuffles a slice in place (Fisher–Yates).
pub fn shuffle<T>(items: &mut [T], random: &mut dyn Random) {
    for i in (1..items.len()).rev() {
        items.swap(i, random.below(i + 1));
    }
}

/// Returns 32 random hexadecimal digits, for unique file names.
pub fn unique_token() -> String {
    let mut random = SystemRandom::new();
    format!("{:016x}{:016x}", random.next_u64(), random.next_u64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn shuffle_keeps_every_item_and_changes_the_order() {
        let mut items: Vec<u32> = (0..64).collect();
        shuffle(&mut items, &mut SystemRandom::new());
        assert_ne!(items, (0..64).collect::<Vec<_>>());
        assert_eq!(items.iter().copied().collect::<HashSet<_>>().len(), 64);
    }

    #[test]
    fn below_covers_its_range() {
        let mut random = SystemRandom::new();
        let seen: HashSet<usize> = (0..500).map(|_| random.below(5)).collect();
        assert_eq!(seen, HashSet::from([0, 1, 2, 3, 4]));
    }

    #[test]
    fn tokens_are_unique() {
        assert_ne!(unique_token(), unique_token());
        assert_eq!(unique_token().len(), 32);
    }
}
