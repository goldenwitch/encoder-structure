//! Noise: every so often a bit arrives flipped.

use crate::{Bit, rng::SplitMix};

/// A row of noisy gaps that a stream crosses from left to right.
///
/// Which bits flip in a gap is drawn once. Everyone who listens across the same gap therefore hears
/// the same flips, and no route through a graph is better off for having had luckier noise.
#[derive(Clone, Debug)]
pub struct Gaps {
    flips: Vec<Vec<Bit>>,
}

impl Gaps {
    /// `gaps` gaps, each flipping a bit with chance `rate`.
    pub fn new(gaps: usize, rate: f64, len: usize, seed: u64) -> Self {
        assert!(
            (0.0..=0.5).contains(&rate),
            "a flip rate runs from 0 to one half"
        );
        let flips = (0..gaps)
            .map(|g| {
                let mut rng = SplitMix::new(seed, &format!("gap {g}"));
                (0..len).map(|_| Bit::from(rng.unit() < rate)).collect()
            })
            .collect();
        Self { flips }
    }

    pub fn count(&self) -> usize {
        self.flips.len()
    }

    /// What is heard after crossing the gaps in `gaps`, for bits that start at place `at` in the stream.
    pub fn cross(&self, said: &[Bit], at: usize, gaps: std::ops::Range<usize>) -> Vec<Bit> {
        let mut heard = said.to_vec();
        for flips in &self.flips[gaps] {
            for (bit, flip) in heard.iter_mut().zip(&flips[at..]) {
                *bit ^= flip;
            }
        }
        heard
    }
}

/// The flip rate left after crossing `gaps` gaps with nobody in between.
pub fn rate_across(rate: f64, gaps: usize) -> f64 {
    (1.0 - (1.0 - 2.0 * rate).powi(gaps as i32)) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_flip_at_their_rate_and_add_up() {
        let gaps = Gaps::new(3, 0.05, 200_000, 1);
        let said = vec![0; 200_000];
        for g in 1..=3 {
            let wrong: u32 = gaps
                .cross(&said, 0, 0..g)
                .iter()
                .map(|&b| u32::from(b))
                .sum();
            let rate = f64::from(wrong) / 200_000.0;
            assert!(
                (rate - rate_across(0.05, g)).abs() < 0.003,
                "{g} gaps: {rate}"
            );
        }
    }

    #[test]
    fn everyone_hears_the_same_flips() {
        let gaps = Gaps::new(2, 0.1, 1_000, 4);
        let said = vec![1; 1_000];
        let whole = gaps.cross(&said, 0, 0..2);
        let halves = gaps.cross(&gaps.cross(&said, 0, 0..1), 0, 1..2);
        assert_eq!(whole, halves);
        assert_eq!(whole[300..400], gaps.cross(&said[300..400], 300, 0..2));
    }
}
