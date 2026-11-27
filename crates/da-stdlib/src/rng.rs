use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Hierarchical deterministic seed generator backed by BLAKE3.
///
/// Guarantees locality of change: deriving a child seed from a node ID,
/// semantic key, or integer spatial cell ensures editing one sibling never
/// perturbs random streams elsewhere in the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SeedStream {
    state: [u8; 32],
}

impl SeedStream {
    pub fn from_u64(seed: u64) -> Self {
        let hash = blake3::hash(&seed.to_le_bytes());
        Self {
            state: *hash.as_bytes(),
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            state: *blake3::hash(bytes).as_bytes(),
        }
    }

    pub fn derive_str(&self, salt: &str) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.state);
        hasher.update(b":str:");
        hasher.update(salt.as_bytes());
        Self {
            state: *hasher.finalize().as_bytes(),
        }
    }

    pub fn derive_u64(&self, index: u64) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.state);
        hasher.update(b":u64:");
        hasher.update(&index.to_le_bytes());
        Self {
            state: *hasher.finalize().as_bytes(),
        }
    }

    pub fn derive_cell(&self, cx: i64, cy: i64, cz: i64) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.state);
        hasher.update(b":cell:");
        hasher.update(&cx.to_le_bytes());
        hasher.update(&cy.to_le_bytes());
        hasher.update(&cz.to_le_bytes());
        Self {
            state: *hasher.finalize().as_bytes(),
        }
    }

    pub fn as_u64(&self) -> u64 {
        u64::from_le_bytes(self.state[0..8].try_into().unwrap())
    }

    pub fn as_u32(&self) -> u32 {
        u32::from_le_bytes(self.state[0..4].try_into().unwrap())
    }

    pub fn into_rng(self) -> ChaCha8Rng {
        ChaCha8Rng::from_seed(self.state)
    }

    pub fn next_f32(&self) -> f32 {
        let mut rng = self.into_rng();
        rng.gen_range(0.0f32..1.0f32)
    }

    pub fn range_f32(&self, min: f32, max: f32) -> f32 {
        let mut rng = self.into_rng();
        rng.gen_range(min..=max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchical_seeds_are_deterministic_and_independent() {
        let root = SeedStream::from_u64(1337);
        let a1 = root.derive_str("building_01").derive_u64(3);
        let a2 = SeedStream::from_u64(1337).derive_str("building_01").derive_u64(3);
        let b = root.derive_str("building_02").derive_u64(3);

        assert_eq!(a1, a2);
        assert_ne!(a1, b);
        assert_eq!(a1.as_u64(), a2.as_u64());
    }
}
