/// Seeded RNG.
pub(crate) struct Dice {
    state: u64,
}

impl Dice {
    pub fn seeded(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn between(&mut self, lowest: f32, highest: f32) -> f32 {
        lowest + (highest - lowest) * self.fraction()
    }

    pub fn chance(&mut self, probability: f32) -> bool {
        self.fraction() < probability
    }

    pub fn sign(&mut self) -> f32 {
        if self.chance(0.5) { 1.0 } else { -1.0 }
    }

    fn fraction(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^= mixed >> 31;
        (mixed >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_always_rolls_the_same() {
        let rolls = |seed| {
            let mut dice = Dice::seeded(seed);
            [dice.between(0.0, 1.0), dice.between(0.0, 1.0), dice.sign()]
        };
        assert_eq!(rolls(7), rolls(7));
        assert_ne!(rolls(7), rolls(8));
    }

    #[test]
    fn rolls_stay_in_range_and_cover_it() {
        let mut dice = Dice::seeded(1);
        let rolls: Vec<f32> = (0..1000).map(|_| dice.between(2.0, 3.0)).collect();
        assert!(rolls.iter().all(|roll| (2.0..3.0).contains(roll)));
        assert!(rolls.iter().any(|roll| *roll < 2.1));
        assert!(rolls.iter().any(|roll| *roll > 2.9));
    }
}
