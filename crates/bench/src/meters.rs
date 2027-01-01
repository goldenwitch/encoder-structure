//! Meters: every experiment is read with the same ones.

use crate::Bit;
use std::ops::AddAssign;

/// What a forecaster paid for a stream: the sum of -log2 of the chance it gave each bit, always
/// stated before the bit arrived. This is called prequential coding, and the sum is a description
/// length. A bit that is a pure coin flip costs 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BitsPaid {
    pub paid: f64,
    pub heard: u64,
}

impl BitsPaid {
    pub fn add(&mut self, cost: f64) {
        self.paid += cost;
        self.heard += 1;
    }

    /// Bits saved per bit heard. Coin flips allow 0.
    pub fn saving(&self) -> f64 {
        1.0 - self.paid / self.heard as f64
    }

    /// The saving as a share of what a listener who knows the signal saves on it.
    pub fn structure_found(&self, knowing_saving: f64) -> f64 {
        self.saving() / knowing_saving
    }
}

impl AddAssign for BitsPaid {
    fn add_assign(&mut self, other: Self) {
        self.paid += other.paid;
        self.heard += other.heard;
    }
}

/// What a chance costs once the bit is known.
pub fn cost(chance_of_one: f64, bit: Bit) -> f64 {
    -(if bit == 1 {
        chance_of_one
    } else {
        1.0 - chance_of_one
    })
    .log2()
}

/// How much of a round is still there at the final output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Survival {
    /// Share of what the head said that the output still says.
    pub of_said: f64,
    /// Share of what the head heard that the output still says.
    pub of_heard: f64,
}

impl Survival {
    pub fn new(heard: &[Bit], said: &[Bit], output: &[Bit]) -> Self {
        Self {
            of_said: share_equal(said, output),
            of_heard: share_equal(heard, output),
        }
    }

    /// One number: the two shares multiplied. Scored on what was said alone, a head that sends only
    /// zeros would win every round, because nothing is easier to keep.
    pub fn score(&self) -> f64 {
        self.of_said * self.of_heard
    }
}

pub fn share_equal(a: &[Bit], b: &[Bit]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(a, b)| a == b).count() as f64 / a.len() as f64
}

/// What reached the final output, compared with what was first said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arrived {
    pub bits: u64,
    pub wrong: u64,
    pub messages: u64,
    pub whole: u64,
}

impl Arrived {
    /// Counts one message. It arrived whole when every bit is right.
    pub fn add(&mut self, said: &[Bit], output: &[Bit]) {
        assert_eq!(said.len(), output.len());
        let wrong = said.iter().zip(output).filter(|(a, b)| a != b).count() as u64;
        self.bits += said.len() as u64;
        self.wrong += wrong;
        self.messages += 1;
        self.whole += u64::from(wrong == 0);
    }

    pub fn share_wrong(&self) -> f64 {
        self.wrong as f64 / self.bits as f64
    }

    pub fn share_whole(&self) -> f64 {
        self.whole as f64 / self.messages as f64
    }
}

impl AddAssign for Arrived {
    fn add_assign(&mut self, other: Self) {
        self.bits += other.bits;
        self.wrong += other.wrong;
        self.messages += other.messages;
        self.whole += other.whole;
    }
}

/// Compute, counted as weights touched: every table cell read for a forecast or changed by learning.
/// Unlike seconds, the count is the same on every machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touched {
    pub learning: u64,
    pub listening: u64,
}

impl Touched {
    pub fn total(&self) -> u64 {
        self.learning + self.listening
    }
}

impl AddAssign for Touched {
    fn add_assign(&mut self, other: Self) {
        self.learning += other.learning;
        self.listening += other.listening;
    }
}

/// A bit sent as a claim, together with the version of the past that it rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub at: usize,
    pub bit: Bit,
    /// Earlier places the claim was worked out from, and what each was taken to be.
    pub rests_on: Vec<(usize, Bit)>,
}

/// Counts pairs of claims that cannot both be right: they take the same bit to be different things,
/// whether by claiming it or by resting on it.
///
/// The check reads the claims alone. It shares no code with what made them.
pub fn contradictions(claims: &[Claim]) -> u64 {
    let takes = |c: &Claim| {
        let mut all = c.rests_on.clone();
        all.push((c.at, c.bit));
        all
    };
    let mut pairs = 0;
    for (i, a) in claims.iter().enumerate() {
        let a = takes(a);
        for b in &claims[i + 1..] {
            let clash = takes(b)
                .iter()
                .any(|&(at, bit)| a.iter().any(|&(a_at, a_bit)| at == a_at && bit != a_bit));
            pairs += u64::from(clash);
        }
    }
    pairs
}

/// Mean and spread of one figure over several streams.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pub mean: f64,
    pub low: f64,
    pub high: f64,
    /// Standard error of the mean: how far the mean itself is likely to be off.
    pub error: f64,
}

impl Spread {
    pub fn of(values: &[f64]) -> Self {
        let n = values.len() as f64;
        assert!(n > 0.0, "nothing measured");
        let mean = values.iter().sum::<f64>() / n;
        let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
        Self {
            mean,
            low: values.iter().copied().fold(f64::INFINITY, f64::min),
            high: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            error: (variance / n).sqrt(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coin_flip_costs_one_bit() {
        assert_eq!(cost(0.5, 0), 1.0);
        assert_eq!(cost(0.25, 1), 2.0);
        let mut paid = BitsPaid::default();
        paid.add(cost(0.5, 1));
        assert_eq!(paid.saving(), 0.0);
    }

    #[test]
    fn sending_only_zeros_wins_on_what_was_said_and_loses_on_the_score() {
        let heard: Vec<Bit> = (0..240)
            .map(|t| Bit::from(t % 3 == 0 || t % 5 == 0))
            .collect();
        let nearly: Vec<Bit> = heard
            .iter()
            .enumerate()
            .map(|(t, &b)| b ^ Bit::from(t % 20 == 0))
            .collect();
        let zeros = vec![0; 240];
        let lazy = Survival::new(&heard, &zeros, &zeros);
        let honest = Survival::new(&heard, &heard, &nearly);
        assert!(lazy.of_said > honest.of_said);
        assert!(lazy.score() < honest.score());
    }

    #[test]
    fn a_message_with_one_wrong_bit_did_not_arrive_whole() {
        let mut arrived = Arrived::default();
        arrived.add(&[1, 0, 1, 1], &[1, 0, 1, 1]);
        arrived.add(&[1, 0, 1, 1], &[1, 0, 0, 1]);
        assert_eq!(arrived.share_whole(), 0.5);
        assert_eq!(arrived.share_wrong(), 0.125);
    }

    #[test]
    fn claims_contradict_when_they_take_one_bit_two_ways() {
        let claim = |at, bit, rests_on: &[(usize, Bit)]| Claim {
            at,
            bit,
            rests_on: rests_on.to_vec(),
        };
        let agree = [
            claim(8, 1, &[(0, 1), (1, 0)]),
            claim(9, 0, &[(1, 0), (2, 1)]),
        ];
        assert_eq!(contradictions(&agree), 0);
        let same_parent_two_ways = [claim(8, 1, &[(1, 0)]), claim(9, 0, &[(1, 1)])];
        assert_eq!(contradictions(&same_parent_two_ways), 1);
        let parent_claimed_otherwise = [claim(1, 1, &[]), claim(9, 0, &[(1, 0)])];
        assert_eq!(contradictions(&parent_claimed_otherwise), 1);
    }

    #[test]
    fn spread_reads_mean_and_range() {
        let s = Spread::of(&[1.0, 2.0, 3.0]);
        assert_eq!((s.mean, s.low, s.high), (2.0, 1.0, 3.0));
        assert!((s.error - (1.0_f64 / 3.0).sqrt()).abs() < 1e-12);
    }
}
