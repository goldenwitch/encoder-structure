//! A listener who knows the rule, the row, where messages start and how often bits flip.
//!
//! It tries every first row a message could have had. Nobody can do better with what was heard, so
//! its figures are the ceiling that encoders are measured against.

use crate::{Bit, signal::Rule};

pub struct Knowing {
    len: usize,
    messages: Vec<Vec<Bit>>,
    rate: f64,
}

impl Knowing {
    pub fn new(rule: Rule, rate: f64) -> Self {
        Self {
            len: rule.message_len(),
            messages: (0..1_u32 << rule.width)
                .map(|first| rule.message(first))
                .collect(),
            rate,
        }
    }

    /// The likeliest message behind what was heard, and the bits it costs to describe what was heard.
    pub fn hear(&self, heard: &[Bit]) -> (&[Bit], f64) {
        assert_eq!(heard.len(), self.len, "one message at a time");
        let mut best = (usize::MAX, 0);
        let mut chance = 0.0;
        for (i, message) in self.messages.iter().enumerate() {
            let wrong = message.iter().zip(heard).filter(|(a, b)| a != b).count();
            best = best.min((wrong, i));
            chance +=
                self.rate.powi(wrong as i32) * (1.0 - self.rate).powi((self.len - wrong) as i32);
        }
        let cost = -(chance / self.messages.len() as f64).log2();
        (&self.messages[best.1], cost)
    }

    /// Bits saved per bit heard, averaged over whole messages.
    pub fn saving(&self, heard: &[Bit]) -> f64 {
        let (paid, bits) = heard
            .chunks_exact(self.len)
            .fold((0.0, 0), |(paid, bits), m| {
                (paid + self.hear(m).1, bits + m.len())
            });
        1.0 - paid / bits as f64
    }
}
