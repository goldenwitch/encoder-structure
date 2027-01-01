//! Habits: what tends to follow what, learned one bit at a time.
//!
//! An idea is a set of up to three places in the last 24 bits, with a table that counts which bit
//! followed each pattern found there. Ideas also keep a beat: a count from 1 to `n`, with its own
//! tables at each count. Every idea forecasts every bit, and the weight behind it is multiplied by
//! the chance it gave to what arrived. That is the whole of the learning: Bayes' rule, over ideas
//! that were all there from the start.
//!
//! Weighing sets of places follows Willems, Shtarkov and Tjalkens, "Context weighting for general
//! finite-context sources" (1996). The tables use the estimator of Krichevsky and Trofimov (1981).
//! A table on a longer beat leans on the table of the beat it grew from until it has counts of its
//! own, as in MacKay and Peto, "A hierarchical Dirichlet language model" (1995).

use bench::{Bit, meters::cost};
use std::sync::Arc;

/// How far back a cell can look.
pub const WINDOW: usize = 24;
/// Most places one idea reads.
pub const PLACES: usize = 3;
/// How many sets of up to three places there are in the window.
const IDEAS: usize = 1 + 24 + 276 + 2024;
/// Ideas that nobody holds any more are looked for once in this many bits.
const SWEEP: usize = 240;
/// A beat grows its multiples up to this many times its own length.
const MULTIPLES: usize = 12;
/// No beat is longer than this.
const LONGEST: usize = 144;
/// A beat waits at least until this many bits have been heard before it grows a second time.
const FIRST_AGAIN: usize = 1024;
/// How many counts a borrowed forecast is worth.
const BORROWED: f32 = 4.0;
/// Share of the weight that is handed round at every bit, so that a beat which was behind can come
/// back quickly. This is the fixed share of Herbster and Warmuth, "Tracking the best expert" (1998).
const SHARED: f64 = 1.0 / 1024.0;

/// Up to three places back, counted from 1. An unused place reads as 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places([u8; PLACES]);

impl Places {
    const UNUSED: u8 = 32;

    /// The pattern found at these places. The most recent bit of `past` is its lowest.
    pub fn pattern(&self, past: u32) -> usize {
        let past = u64::from(past & ((1 << WINDOW) - 1));
        let [a, b, c] = self.0;
        ((past >> (a - 1) & 1) | (past >> (b - 1) & 1) << 1 | (past >> (c - 1) & 1) << 2) as usize
    }

    pub fn list(&self) -> Vec<usize> {
        self.0
            .iter()
            .filter(|&&p| p != Self::UNUSED)
            .map(|&p| p as usize)
            .collect()
    }

    /// How far back the furthest place is.
    pub fn reach(&self) -> usize {
        self.list().into_iter().max().unwrap_or(0)
    }

    /// Every set of up to three places, with its weight before anything is heard: even between the
    /// sizes, then even within a size.
    fn all() -> Vec<(Self, f32)> {
        let w = WINDOW as u8;
        let none = Self::UNUSED;
        let mut by_size = [vec![[none; 3]], vec![], vec![], vec![]];
        for a in 1..=w {
            by_size[1].push([a, none, none]);
            for b in a + 1..=w {
                by_size[2].push([a, b, none]);
                by_size[3].extend((b + 1..=w).map(|c| [a, b, c]));
            }
        }
        by_size
            .iter()
            .flat_map(|sets| {
                let weight = 1.0 / (by_size.len() * sets.len()) as f32;
                sets.iter().map(move |&s| (Self(s), weight))
            })
            .collect()
    }
}

/// Counts of 0s and 1s after each of the eight patterns. At 255 both counts are halved, so old
/// habits fade.
type Table = [[u8; 2]; 1 << PLACES];

/// What is believed at one count of one beat.
#[derive(Clone, Debug, Default)]
struct Phase {
    /// Positions in the list of every set of places.
    idea: Vec<u16>,
    weight: Vec<f32>,
    table: Vec<Table>,
}

impl Phase {
    /// The same ideas with the same weight behind them, and empty tables.
    fn grow(&self) -> Self {
        Self {
            idea: self.idea.clone(),
            weight: self.weight.clone(),
            table: vec![Table::default(); self.idea.len()],
        }
    }

    /// The two ideas with the most weight behind them.
    fn leaders(&self) -> (usize, Option<usize>) {
        let (mut first, mut second) = (0, None);
        for i in 1..self.weight.len() {
            if self.weight[i] > self.weight[first] {
                (first, second) = (i, Some(first));
            } else if second.is_none_or(|s| self.weight[i] > self.weight[s]) {
                second = Some(i);
            }
        }
        (first, second)
    }
}

#[derive(Clone, Debug)]
struct Beat {
    length: usize,
    grew_from: Option<usize>,
    phases: Vec<Phase>,
    weight: f64,
    /// Bits paid since it was grown, less what the leading beat paid in the same time.
    behind: f64,
    /// The beat may grow again once this many bits have been heard.
    grows_at: usize,
}

/// The chance of a 1 after each pattern, for the leading idea at one count of a beat.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub places: Places,
    pub chance: [f32; 1 << PLACES],
}

/// The leading idea at one count, and the next one where it is nearly as heavy.
#[derive(Clone, Debug, PartialEq)]
pub struct Answers {
    pub leads: Answer,
    pub nearly: Option<Answer>,
}

#[derive(Clone, Debug)]
pub struct Habits {
    /// Every set of places an idea can read.
    places: Arc<[Places]>,
    /// Ideas that some beat still holds, brought up to date now and then.
    held: Vec<u16>,
    beats: Vec<Beat>,
    /// An idea is dropped once it is this many bits behind the leader.
    patience: f64,
    heard: usize,
    pub touched: u64,
}

impl Habits {
    pub fn new(patience: f64) -> Self {
        assert!(
            (1.0..=100.0).contains(&patience),
            "patience runs from 1 to 100 bits"
        );
        let (places, weight): (Vec<_>, Vec<_>) = Places::all().into_iter().unzip();
        let every_idea = Phase {
            idea: (0..places.len() as u16).collect(),
            weight,
            table: vec![Table::default(); places.len()],
        };
        let mut habits = Self {
            held: (0..places.len() as u16).collect(),
            places: places.into(),
            beats: vec![Beat {
                length: 1,
                grew_from: None,
                phases: vec![every_idea],
                weight: 1.0,
                behind: 0.0,
                grows_at: 0,
            }],
            patience,
            heard: 0,
            touched: 0,
        };
        habits.grow_from_leader();
        habits
    }

    /// Takes in one bit and the past it followed. Returns what the bit cost: -log2 of the chance
    /// that all ideas together gave it beforehand.
    pub fn hear(&mut self, past: u32, bit: Bit) -> f64 {
        let floor = (-self.patience).exp2() as f32;
        if self.heard.is_multiple_of(SWEEP) {
            self.sweep();
        }
        let mut pattern = [0; IDEAS];
        for &idea in &self.held {
            pattern[usize::from(idea)] = self.places[usize::from(idea)].pattern(past) as u8;
        }
        let mut chances = vec![0.0; self.beats.len()];
        let mut together = 0.0;
        // What each beat's tables say before this bit, for the longer beats that lean on it. An idea
        // the shorter beat has dropped says nothing either way.
        let mut lent: Vec<Option<Box<[f32; IDEAS]>>> = vec![None; self.beats.len()];
        for beat in &self.beats {
            if let (true, Some(p)) = (beat.weight > 0.0, beat.grew_from) {
                lent[p].get_or_insert_with(|| {
                    let parent = &self.beats[p];
                    let phase = &parent.phases[self.heard % parent.length];
                    let mut says = Box::new([0.5; IDEAS]);
                    for (&idea, table) in phase.idea.iter().zip(&phase.table) {
                        let idea = usize::from(idea);
                        says[idea] = alone(&table[usize::from(pattern[idea])]);
                    }
                    says
                });
            }
        }
        for (beat, chance) in self.beats.iter_mut().zip(&mut chances) {
            if beat.weight > 0.0 {
                let borrowed = beat.grew_from.and_then(|p| lent[p].as_deref());
                let phase = &mut beat.phases[self.heard % beat.length];
                self.touched += phase.idea.len() as u64;
                *chance = learn(phase, borrowed, &pattern, bit, floor);
                together += beat.weight * *chance;
            }
        }
        self.heard += 1;
        self.reweigh(&chances, together);
        self.grow_from_leader();
        cost(together, 1)
    }

    /// Finds which ideas are still held anywhere, so that the others can be passed over.
    fn sweep(&mut self) {
        let mut held = [false; IDEAS];
        for phase in self.beats.iter().flat_map(|b| &b.phases) {
            for &idea in &phase.idea {
                held[usize::from(idea)] = true;
            }
        }
        self.held.retain(|&idea| held[usize::from(idea)]);
    }

    fn reweigh(&mut self, chances: &[f64], together: f64) {
        let alive = self.beats.iter().filter(|b| b.weight > 0.0).count() as f64;
        for (beat, chance) in self.beats.iter_mut().zip(chances) {
            if beat.weight > 0.0 {
                beat.weight = beat.weight * chance / together * (1.0 - SHARED) + SHARED / alive;
                beat.behind -= chance.log2();
            }
        }
        let least = self
            .beats
            .iter()
            .filter(|b| b.weight > 0.0)
            .map(|b| b.behind)
            .fold(f64::INFINITY, f64::min);
        for b in 0..self.beats.len() {
            let beat = &mut self.beats[b];
            if beat.weight == 0.0 {
                continue;
            }
            beat.behind -= least;
            // Others may still lean on a beat that has fallen behind. It stays until they are gone.
            if beat.behind > self.patience
                && !self
                    .beats
                    .iter()
                    .any(|o| o.weight > 0.0 && o.grew_from == Some(b))
            {
                self.beats[b].weight = 0.0;
                self.beats[b].phases = Vec::new();
            }
        }
    }

    fn leading_beat(&self) -> usize {
        (0..self.beats.len())
            .max_by(|&a, &b| self.beats[a].weight.total_cmp(&self.beats[b].weight))
            .expect("there is always a beat")
    }

    /// The leading beat grows its multiples. They start with its ideas and the weight behind them.
    /// Those that fall behind and are dropped get another chance each time the bits heard have
    /// doubled, by when the ideas they start with are surer.
    fn grow_from_leader(&mut self) {
        let parent = self.leading_beat();
        if self.heard < self.beats[parent].grows_at {
            return;
        }
        self.beats[parent].grows_at = (2 * self.heard).max(FIRST_AGAIN);
        let Beat {
            length,
            weight,
            behind,
            ..
        } = self.beats[parent];
        let new: Vec<usize> = (2..=MULTIPLES)
            .map(|m| m * length)
            .filter(|&n| {
                n <= LONGEST && self.beats.iter().all(|b| b.length != n || b.weight == 0.0)
            })
            .collect();
        if new.is_empty() {
            return;
        }
        self.beats[parent].weight = weight / 2.0;
        let share = weight / 2.0 / new.len() as f64;
        for length in new {
            let old = &self.beats[parent];
            let phases = (0..length)
                .map(|f| old.phases[f % old.length].grow())
                .collect();
            self.beats.push(Beat {
                length,
                grew_from: Some(parent),
                phases,
                weight: share,
                behind,
                grows_at: 0,
            });
        }
    }

    /// The beat with the most weight behind it, and the next one where it is nearly as heavy.
    pub fn leading(&self) -> (usize, Option<usize>) {
        let first = self.leading_beat();
        let second = (0..self.beats.len())
            .filter(|&b| b != first && 2.0 * self.beats[b].weight > self.beats[first].weight)
            .max_by(|&a, &b| self.beats[a].weight.total_cmp(&self.beats[b].weight));
        (first, second)
    }

    pub fn length_of(&self, beat: usize) -> usize {
        self.beats[beat].length
    }

    /// One answer for every count of a beat.
    pub fn answers(&self, beat: usize) -> Vec<Answers> {
        let beat = &self.beats[beat];
        beat.phases
            .iter()
            .enumerate()
            .map(|(f, phase)| {
                let parent = beat.grew_from.map(|p| {
                    let p = &self.beats[p];
                    &p.phases[f % p.length]
                });
                let answer = |i: usize| Answer {
                    places: self.places[usize::from(phase.idea[i])],
                    chance: std::array::from_fn(|x| {
                        let borrowed = parent.and_then(|p| {
                            let j = p.idea.binary_search(&phase.idea[i]).ok()?;
                            Some(alone(&p.table[j][x]))
                        });
                        forecast(&phase.table[i][x], parent.map(|_| borrowed.unwrap_or(0.5)))
                    }),
                };
                let (first, second) = phase.leaders();
                Answers {
                    leads: answer(first),
                    nearly: second
                        .filter(|&s| 2.0 * phase.weight[s] > phase.weight[first])
                        .map(answer),
                }
            })
            .collect()
    }

    /// Bits heard so far, which is where every beat stands.
    pub fn heard(&self) -> usize {
        self.heard
    }
}

/// The chance of a 1 from counts alone.
fn alone(&[zeros, ones]: &[u8; 2]) -> f32 {
    (f32::from(ones) + 0.5) / (f32::from(zeros) + f32::from(ones) + 1.0)
}

/// The chance of a 1 from counts, leaning on a borrowed chance while there are few.
fn forecast(counts: &[u8; 2], borrowed: Option<f32>) -> f32 {
    let &[zeros, ones] = counts;
    borrowed.map_or_else(
        || alone(counts),
        |b| (f32::from(ones) + BORROWED * b) / (f32::from(zeros) + f32::from(ones) + BORROWED),
    )
}

/// One divided by a number of counts plus `EXTRA`, for every number of counts a table can hold.
const fn shares<const EXTRA: usize>() -> [f32; 512] {
    let mut shares = [0.0; 512];
    let mut n = 0;
    while n < 512 {
        shares[n] = 1.0 / (n + EXTRA) as f32;
        n += 1;
    }
    shares
}
static ALONE: [f32; 512] = shares::<1>();
static LEANING: [f32; 512] = shares::<{ BORROWED as usize }>();

/// Every idea at one count forecasts the bit, is weighed by how it did, and counts it. Returns the
/// chance they gave the bit together.
fn learn(
    phase: &mut Phase,
    borrowed: Option<&[f32; IDEAS]>,
    pattern: &[u8; IDEAS],
    bit: Bit,
    floor: f32,
) -> f64 {
    match borrowed {
        Some(borrowed) => weigh(phase, pattern, bit, floor, |idea, same, all| {
            let lent = if bit == 1 {
                borrowed[idea]
            } else {
                1.0 - borrowed[idea]
            };
            (f32::from(same) + BORROWED * lent) * LEANING[all]
        }),
        None => weigh(phase, pattern, bit, floor, |_, same, all| {
            (f32::from(same) + 0.5) * ALONE[all]
        }),
    }
}

/// `chance` gives the chance of the bit that came, from an idea, how often the same bit came after
/// this pattern before, and how often any bit did.
fn weigh(
    phase: &mut Phase,
    pattern: &[u8; IDEAS],
    bit: Bit,
    floor: f32,
    chance: impl Fn(usize, u8, usize) -> f32,
) -> f64 {
    let bit = usize::from(bit & 1);
    let (mut total, mut heaviest, mut lightest) = (0.0_f32, 0.0_f32, f32::INFINITY);
    for ((&idea, weight), table) in phase
        .idea
        .iter()
        .zip(&mut phase.weight)
        .zip(&mut phase.table)
    {
        let idea = usize::from(idea);
        let counts = &mut table[usize::from(pattern[idea] & 7)];
        let all = usize::from(counts[0]) + usize::from(counts[1]);
        *weight *= chance(idea, counts[bit], all);
        total += *weight;
        heaviest = heaviest.max(*weight);
        lightest = lightest.min(*weight);
        if counts[bit] == u8::MAX {
            *counts = counts.map(|c| c / 2);
        }
        counts[bit] += 1;
    }
    let least = floor * heaviest;
    if lightest < least {
        let mut kept = 0;
        for i in 0..phase.weight.len() {
            if phase.weight[i] >= least {
                phase.idea[kept] = phase.idea[i];
                phase.table[kept] = phase.table[i];
                phase.weight[kept] = phase.weight[i];
                kept += 1;
            }
        }
        phase.idea.truncate(kept);
        phase.table.truncate(kept);
        phase.weight.truncate(kept);
    }
    let scale = 1.0 / total;
    for weight in &mut phase.weight {
        *weight *= scale;
    }
    f64::from(total)
}
