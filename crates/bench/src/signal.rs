//! Signals: streams of bits whose structure we know, because we put it there.

use crate::{Bit, rng::Mulberry};
use std::{fmt, str::FromStr};

/// One of Wolfram's 256 elementary rules, spoken in messages.
///
/// A message starts with a random row of `width` bits. Each row after it is worked out from the row
/// above: every bit depends on the three bits over it (left, centre, right), and the row wraps round
/// at its ends. The number of the rule, written in binary, lists the eight answers. A message is read
/// out row by row, left to right, so away from the ends a bit's three parents stand `width + 1`,
/// `width` and `width - 1` places back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub number: u8,
    pub width: u32,
    pub rows: u32,
}

impl Rule {
    pub const fn new(number: u8, width: u32, rows: u32) -> Self {
        Self {
            number,
            width,
            rows,
        }
    }

    /// Bits in one message.
    pub fn message_len(&self) -> usize {
        (self.width * self.rows) as usize
    }

    /// The row under `row`. The leftmost bit is the highest one.
    pub fn next_row(&self, row: u32) -> u32 {
        let w = self.width;
        (0..w).fold(0, |below, i| {
            let left = row >> ((i + 1) % w) & 1;
            let centre = row >> i & 1;
            let right = row >> ((i + w - 1) % w) & 1;
            let answer = u32::from(self.number) >> (left << 2 | centre << 1 | right) & 1;
            below | answer << i
        })
    }

    /// The whole message that grows from a first row.
    pub fn message(&self, first_row: u32) -> Vec<Bit> {
        let mut bits = Vec::with_capacity(self.message_len());
        let mut row = first_row;
        for _ in 0..self.rows {
            bits.extend((0..self.width).rev().map(|i| (row >> i & 1) as Bit));
            row = self.next_row(row);
        }
        bits
    }

    /// Messages with random first rows, one after another, cut off at `len` bits.
    pub fn speak(&self, len: usize, rng: &mut Mulberry) -> Vec<Bit> {
        let mut bits = Vec::with_capacity(len + self.message_len());
        while bits.len() < len {
            let first_row = (rng.unit() * f64::from(1_u32 << self.width)) as u32;
            bits.extend(self.message(first_row));
        }
        bits.truncate(len);
        bits
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.number, self.width, self.rows)
    }
}

/// Reads `number:width:rows`, such as `30:8:6`.
impl FromStr for Rule {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let wrong = || format!("expected number:width:rows, such as 30:8:6, and found {s:?}");
        let parts: Vec<u32> = s
            .split(':')
            .map(|p| p.parse().map_err(|_| wrong()))
            .collect::<Result<_, _>>()?;
        let &[number, width, rows] = parts.as_slice() else {
            return Err(wrong());
        };
        let number = u8::try_from(number).map_err(|_| wrong())?;
        if !(3..=16).contains(&width) || rows == 0 {
            return Err(format!(
                "{s:?}: a row holds 3 to 16 bits, and a message at least one row"
            ));
        }
        Ok(Self::new(number, width, rows))
    }
}

/// A stream in which several rules take turns.
#[derive(Clone, Debug)]
pub struct Stream {
    pub bits: Vec<Bit>,
    /// Which rule spoke each bit, as a position in the list of rules. Encoders never see it.
    pub speaker: Vec<u8>,
}

impl Stream {
    /// Rules speak in order, `turn` bits at a time. Each picks up where it left off, so a turn that
    /// is a whole number of messages always begins with a new message.
    pub fn taking_turns(rules: &[Rule], turn: usize, len: usize, seed: u32) -> Self {
        assert!(
            !rules.is_empty() && turn > 0,
            "a stream needs a speaker and a turn"
        );
        let mut said: Vec<_> = rules
            .iter()
            .enumerate()
            .map(|(k, rule)| {
                let own_seed = seed.wrapping_mul(1000).wrapping_add(17 * k as u32 + 3);
                let share = len.div_ceil(turn * rules.len()) * turn;
                rule.speak(share, &mut Mulberry::new(own_seed)).into_iter()
            })
            .collect();
        let speaker: Vec<u8> = (0..len).map(|t| (t / turn % rules.len()) as u8).collect();
        let bits = speaker
            .iter()
            .map(|&k| {
                said[k as usize]
                    .next()
                    .expect("every rule has enough to say")
            })
            .collect();
        Self { bits, speaker }
    }
}

/// Fair coin flips: a signal with nothing to find.
pub fn coin_flips(len: usize, rng: &mut Mulberry) -> Vec<Bit> {
    (0..len).map(|_| Bit::from(rng.unit() < 0.5)).collect()
}

/// The same bits in a random order. Any structure that rests on order is gone.
pub fn shuffled(mut bits: Vec<Bit>, rng: &mut Mulberry) -> Vec<Bit> {
    for i in (1..bits.len()).rev() {
        bits.swap(i, (rng.unit() * (i + 1) as f64) as usize);
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_30_grows_as_drawn_by_wolfram() {
        let rule = Rule::new(30, 7, 3);
        assert_eq!(
            rule.message(0b000_1000),
            [
                0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 0, 0, 1, 0
            ]
        );
    }

    #[test]
    fn parents_stand_one_row_back() {
        let rule = Rule::new(110, 8, 6);
        let bits = rule.speak(480, &mut Mulberry::new(1));
        for t in (0..bits.len()).filter(|t| t % 48 >= 8 && (1..7).contains(&(t % 8))) {
            let cell = bits[t - 9] << 2 | bits[t - 8] << 1 | bits[t - 7];
            assert_eq!(bits[t], 110 >> cell & 1);
        }
    }

    #[test]
    fn rules_take_turns_and_resume() {
        let rules = [Rule::new(30, 8, 6), Rule::new(90, 8, 6)];
        let s = Stream::taking_turns(&rules, 48, 960, 7);
        for (k, rule) in rules.iter().enumerate() {
            let own: Vec<Bit> = (0..960)
                .filter(|&t| s.speaker[t] == k as u8)
                .map(|t| s.bits[t])
                .collect();
            assert_eq!(own.len(), 480);
            for m in own.chunks(48) {
                let first = m[..8].iter().fold(0, |r, &b| r << 1 | u32::from(b));
                assert_eq!(m, rule.message(first));
            }
        }
    }

    #[test]
    fn rules_are_read_from_text() {
        assert_eq!("30:8:6".parse(), Ok(Rule::new(30, 8, 6)));
        for bad in ["30", "300:8:6", "30:8:6:1", "30:2:6", "30:8:0", "x:8:6"] {
            assert!(bad.parse::<Rule>().is_err(), "{bad}");
        }
    }
}
