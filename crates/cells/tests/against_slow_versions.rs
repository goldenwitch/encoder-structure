//! The fast code against slow versions written from the description, sharing none of its code.

use bench::{Bit, rng::Mulberry, signal::Rule};
use cells::{
    habits::Habits,
    listening::{RATES, listen},
};
use std::collections::HashMap;

/// Habits with nothing ever dropped, kept in hash maps.
struct Slow {
    sets: Vec<(Vec<usize>, f64)>,
    /// Beat, weight, the beat it grew from, and when it may grow again.
    beats: Vec<(usize, f64, Option<usize>, usize)>,
    weight: HashMap<(usize, usize, usize), f64>,
    count: HashMap<(usize, usize, usize, Vec<Bit>), [f64; 2]>,
    heard: Vec<Bit>,
}

impl Slow {
    fn new() -> Self {
        let mut sets = vec![(vec![], 0.25)];
        for a in 1..=24 {
            sets.push((vec![a], 0.25 / 24.0));
            for b in a + 1..=24 {
                sets.push((vec![a, b], 0.25 / 276.0));
                sets.extend((b + 1..=24).map(|c| (vec![a, b, c], 0.25 / 2024.0)));
            }
        }
        let weight = sets
            .iter()
            .enumerate()
            .map(|(s, &(_, w))| ((1, 0, s), w))
            .collect();
        let mut slow = Self {
            sets,
            beats: vec![(1, 1.0, None, 0)],
            weight,
            count: HashMap::new(),
            heard: vec![],
        };
        slow.grow();
        slow
    }

    fn grow(&mut self) {
        let t = self.heard.len();
        let lead = (0..self.beats.len())
            .max_by(|&a, &b| self.beats[a].1.total_cmp(&self.beats[b].1))
            .unwrap();
        let (n, w, _, when) = self.beats[lead];
        if t < when {
            return;
        }
        self.beats[lead].3 = (2 * t).max(1024);
        let new: Vec<usize> = (2..=12)
            .map(|m| m * n)
            .filter(|&m| m <= 144 && self.beats.iter().all(|b| b.0 != m))
            .collect();
        if new.is_empty() {
            return;
        }
        self.beats[lead].1 = w / 2.0;
        for &m in &new {
            self.beats.push((m, w / 2.0 / new.len() as f64, Some(n), 0));
            for f in 0..m {
                for s in 0..self.sets.len() {
                    self.weight.insert((m, f, s), self.weight[&(n, f % n, s)]);
                }
            }
        }
    }

    fn hear(&mut self, bit: Bit) -> f64 {
        let t = self.heard.len();
        let found: Vec<Vec<Bit>> = self
            .sets
            .iter()
            .map(|(places, _)| {
                places
                    .iter()
                    .map(|&p| if t >= p { self.heard[t - p] } else { 0 })
                    .collect()
            })
            .collect();
        let counts = |count: &HashMap<_, _>, n: usize, s: usize| -> [f64; 2] {
            count
                .get(&(n, t % n, s, found[s].clone()))
                .copied()
                .unwrap_or([0.0; 2])
        };
        let mut chances = vec![];
        let mut weights = vec![];
        for &(n, _, parent, _) in &self.beats {
            let gave: Vec<f64> = (0..self.sets.len())
                .map(|s| {
                    let c = counts(&self.count, n, s);
                    let one = match parent {
                        None => (c[1] + 0.5) / (c[0] + c[1] + 1.0),
                        Some(p) => {
                            let p = counts(&self.count, p, s);
                            (c[1] + 4.0 * (p[1] + 0.5) / (p[0] + p[1] + 1.0)) / (c[0] + c[1] + 4.0)
                        }
                    };
                    self.weight[&(n, t % n, s)] * if bit == 1 { one } else { 1.0 - one }
                })
                .collect();
            let chance: f64 = gave.iter().sum();
            weights.extend(
                gave.iter()
                    .enumerate()
                    .map(|(s, g)| ((n, t % n, s), g / chance)),
            );
            chances.push(chance);
        }
        self.weight.extend(weights);
        for &(n, ..) in &self.beats {
            for (s, pattern) in found.iter().enumerate() {
                self.count
                    .entry((n, t % n, s, pattern.clone()))
                    .or_insert([0.0; 2])[bit as usize] += 1.0;
            }
        }
        let together: f64 = self.beats.iter().zip(&chances).map(|(b, c)| b.1 * c).sum();
        let alive = self.beats.len() as f64;
        for (beat, chance) in self.beats.iter_mut().zip(&chances) {
            beat.1 = beat.1 * chance / together * 1023.0 / 1024.0 + 1.0 / 1024.0 / alive;
        }
        self.heard.push(bit);
        self.grow();
        -together.log2()
    }
}

#[test]
fn habits_pay_what_a_slow_version_pays() {
    let bits = Rule::new(30, 4, 8).speak(150, &mut Mulberry::new(2));
    let (mut fast, mut slow) = (Habits::new(100.0), Slow::new());
    let mut past = 0;
    let (mut fast_paid, mut slow_paid) = (0.0, 0.0);
    for &bit in &bits {
        fast_paid += fast.hear(past, bit);
        slow_paid += slow.hear(bit);
        past = past << 1 | u32::from(bit);
    }
    assert!(
        (fast_paid - slow_paid).abs() < 1e-2,
        "{fast_paid} against {slow_paid}"
    );
    assert!(
        slow.beats.len() > 12,
        "the stream is long enough for a second beat to grow"
    );
}

#[test]
fn listening_pays_what_trying_every_message_pays() {
    // Habits learned from a rule on rows of 3, so its places are few enough to try everything.
    let bits = Rule::new(110, 3, 20).speak(600, &mut Mulberry::new(5));
    let mut habits = Habits::new(60.0);
    let mut past = 0;
    for &bit in &bits {
        habits.hear(past, bit);
        past = past << 1 | u32::from(bit);
    }
    let answers = habits.answers(habits.leading().0);
    let heard: Vec<Bit> = bits[300..312]
        .iter()
        .enumerate()
        .map(|(t, &b)| b ^ Bit::from(t == 7))
        .collect();
    for rate in RATES {
        let believed = listen(&answers, habits.heard(), past, &heard, rate);
        let mut chance = 0.0;
        for said in 0..1_u32 << heard.len() {
            let mut recent = past;
            let mut this = 1.0_f64;
            for (t, &h) in heard.iter().enumerate() {
                let bit = said >> t & 1;
                let a = &answers[(habits.heard() + t) % answers.len()];
                let pattern = a
                    .leads
                    .places
                    .list()
                    .iter()
                    .rev()
                    .fold(0, |x, &p| x << 1 | recent >> (p - 1) & 1);
                let mut one = (f64::from(a.leads.chance[pattern as usize]) - f64::from(rate))
                    / (1.0 - 2.0 * f64::from(rate));
                one = one.clamp(0.001, 0.999);
                if let Some(rival) = &a.nearly {
                    let pattern = rival
                        .places
                        .list()
                        .iter()
                        .rev()
                        .fold(0, |x, &p| x << 1 | recent >> (p - 1) & 1);
                    if (rival.chance[pattern as usize] > 0.5) != (one > 0.5) {
                        one = 0.5;
                    }
                }
                this *= if bit == 1 { one } else { 1.0 - one };
                this *= if bit == u32::from(h) {
                    1.0 - f64::from(rate)
                } else {
                    f64::from(rate)
                };
                recent = recent << 1 | bit;
            }
            chance += this;
        }
        // The listener drops versions more than a thousand times lighter than the best, so it pays a little more.
        let extra = believed.paid + chance.log2();
        assert!(
            (-0.001..0.05).contains(&extra),
            "at {rate}: {} against {}",
            believed.paid,
            -chance.log2()
        );
    }
}
