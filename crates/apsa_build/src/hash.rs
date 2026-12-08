pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut hash = Fnv::new();
    hash.update(bytes);
    hash.finish()
}

pub struct Fnv {
    state: u128,
}

impl Fnv {
    pub const fn new() -> Self {
        Self { state: 0x6c62272e07bb014262b821756295c58d }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.state ^= u128::from(*byte);
            self.state = self.state.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    }

    pub fn finish(&self) -> String {
        format!("{:032x}", self.state)
    }
}

impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}
