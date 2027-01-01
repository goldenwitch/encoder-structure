//! A closed cell. It knows its own rule and what it hears.
//!
//! It works in rounds. In a round it hears some bits, settles what it believes was said, and sends
//! that on. What it sends is worked out from habits that stand still for the round, so a round can
//! be tried without leaving a trace. Learning is a separate step.

use crate::{
    habits::{Answers, Habits, WINDOW},
    listening::{self, Believed, RATES},
};
use bench::{
    Bit,
    meters::{Claim, Touched},
};

/// Share of the trust that is handed back at every round, so that trust once lost can return.
const SHARED: f64 = 1.0 / 1024.0;

/// What a cell sends after one round.
#[derive(Clone, Debug)]
pub struct Sent {
    /// One bit for every bit heard: the one it claims was said, or the one it heard.
    pub bits: Vec<Bit>,
    /// What the claims rest on. Empty while the cell only passes on what it hears.
    believed: Option<Believed>,
    pub touched: u64,
}

#[derive(Clone, Debug)]
pub struct Cell {
    /// Learns from a past it takes exactly as heard.
    doubting: Habits,
    /// Learns from a past it has worked out for itself.
    believing: Habits,
    heard_past: u32,
    believed_past: u32,
    /// How much better the believing habits describe what is heard, as a share of the weight.
    trust: f64,
    /// Weight behind each flip rate.
    rates: [f64; RATES.len()],
    /// The believing habits, one answer per count: for the leading beat, and for one nearly as heavy.
    answers: Vec<Answers>,
    nearly: Option<Vec<Answers>>,
    /// Rounds in which belief gave way and started again from doubt.
    pub restarts: u32,
    pub touched: Touched,
}

impl Cell {
    pub fn new(patience: f64) -> Self {
        let habits = Habits::new(patience);
        let mut cell = Self {
            doubting: habits.clone(),
            believing: habits,
            heard_past: 0,
            believed_past: 0,
            trust: 0.5,
            rates: [1.0 / RATES.len() as f64; RATES.len()],
            answers: Vec::new(),
            nearly: None,
            restarts: 0,
            touched: Touched::default(),
        };
        cell.settle_answers();
        cell
    }

    /// The flip rate with the most weight behind it.
    pub fn flip_rate(&self) -> f32 {
        let best = (0..RATES.len()).max_by(|&a, &b| self.rates[a].total_cmp(&self.rates[b]));
        RATES[best.expect("there are rates to choose from")]
    }

    /// Whether the cell makes claims yet, or still passes on what it hears.
    pub fn claims_anything(&self) -> bool {
        self.trust > 0.5
    }

    /// The length of the beat it keeps.
    pub fn beat(&self) -> usize {
        self.answers.len()
    }

    pub fn answers(&self) -> &[Answers] {
        &self.answers
    }

    fn believe(&self, heard: &[Bit], rate: f32) -> Believed {
        let start = self.believing.heard();
        listening::listen(&self.answers, start, self.believed_past, heard, rate)
    }

    /// What the cell sends on after hearing these bits. Nothing in the cell changes.
    ///
    /// All claims in a round come from one version of what was said, so no two of them rest on
    /// pasts that contradict each other. A bit leaves as heard where a version nearly as heavy says
    /// something else.
    pub fn say(&self, heard: &[Bit]) -> Sent {
        if !self.claims_anything() {
            return Sent {
                bits: heard.to_vec(),
                believed: None,
                touched: 0,
            };
        }
        let start = self.believing.heard();
        let rate = self.flip_rate();
        let mut believed = self.believe(heard, rate);
        if let Some(nearly) = &self.nearly {
            let other = listening::listen(nearly, start, self.believed_past, heard, rate);
            believed.touched += other.touched;
            for (open, (a, b)) in believed
                .open
                .iter_mut()
                .zip(believed.said.iter().zip(&other.said))
            {
                *open |= a != b;
            }
        }
        let bits = (0..heard.len())
            .map(|t| {
                if believed.open[t] {
                    heard[t]
                } else {
                    believed.said[t]
                }
            })
            .collect();
        Sent {
            bits,
            touched: believed.touched,
            believed: Some(believed),
        }
    }

    /// The claims in what was just sent, each with the earlier bits it rests on. Ask before the
    /// cell learns, while its habits are still the ones it spoke from.
    pub fn claims(&self, sent: &Sent) -> Vec<Claim> {
        sent.believed.as_ref().map_or_else(Vec::new, |believed| {
            listening::claims(&self.answers, self.believing.heard(), believed)
        })
    }

    /// Learns from everything heard in a round. Returns the bits paid to describe it.
    pub fn learn(&mut self, heard: &[Bit]) -> f64 {
        let before = self.doubting.touched + self.believing.touched;
        let mut doubting_paid = 0.0;
        for &bit in heard {
            doubting_paid += self.doubting.hear(self.heard_past, bit);
            self.heard_past = self.heard_past << 1 | u32::from(bit);
        }

        // Each flip rate describes the round in turn. The habits stand still, and every bit is
        // forecast before it is heard, so belief can't flatter itself.
        let tried: Vec<Believed> = RATES
            .iter()
            .map(|&rate| self.believe(heard, rate))
            .collect();
        self.touched.listening += tried.iter().map(|b| b.touched).sum::<u64>();
        let paid: Vec<f64> = tried.iter().map(|b| b.paid).collect();
        let believing_paid = reweigh(&mut self.rates, &paid);
        let best = RATES
            .iter()
            .position(|&r| r == self.flip_rate())
            .expect("one of the rates");

        let mut sides = [self.trust, 1.0 - self.trust];
        let together = reweigh(&mut sides, &[believing_paid, doubting_paid]);
        self.trust = sides[0];

        for (&said, &bit) in tried[best].said.iter().zip(heard) {
            self.believing.hear(self.believed_past, bit);
            self.believed_past = self.believed_past << 1 | u32::from(said);
        }
        self.touched.learning += self.doubting.touched + self.believing.touched - before;
        if self.trust < SHARED {
            // Belief has talked itself into something. It starts again from what was heard.
            self.believing = self.doubting.clone();
            self.believing.touched = 0;
            self.believed_past = self.heard_past;
            self.trust = 0.5;
            self.restarts += 1;
        }
        self.settle_answers();
        together
    }

    fn settle_answers(&mut self) {
        let (leads, nearly) = self.believing.leading();
        self.answers = self.believing.answers(leads);
        self.nearly = nearly.map(|n| self.believing.answers(n));
    }
}

/// Bayes' rule over a few explanations, given the bits each paid for the same stretch. A fixed share
/// of the weight is then spread evenly. Returns what they paid together.
fn reweigh(weights: &mut [f64], paid: &[f64]) -> f64 {
    let least = paid.iter().copied().fold(f64::INFINITY, f64::min);
    for (weight, paid) in weights.iter_mut().zip(paid) {
        *weight *= (least - paid).exp2();
    }
    let total: f64 = weights.iter().sum();
    let even = SHARED / weights.len() as f64;
    for weight in weights.iter_mut() {
        *weight = *weight / total * (1.0 - SHARED) + even;
    }
    least - total.log2()
}

const _: () = assert!(WINDOW < 32);
