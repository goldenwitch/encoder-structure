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

/// How far back a cell can look.
pub const WINDOW: usize = 24;
/// Most places one idea reads.
pub const PLACES: usize = 3;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
        let mut all: Vec<_> = by_size
            .iter()
            .flat_map(|sets| {
                let weight = 1.0 / (by_size.len() * sets.len()) as f32;
                sets.iter().map(move |&s| (Self(s), weight))
            })
            .collect();
        all.sort_by_key(|&(places, _)| places);
        all
    }
}

/// Counts of 0s and 1s after each of the eight patterns. At 255 both counts are halved, so old
/// habits fade.
type Table = [[u8; 2]; 1 << PLACES];

/// What is believed at one count of one beat.
#[derive(Clone, Debug, Default)]
struct Phase {
    /// Sorted, so that a longer beat can walk along with the beat it grew from.
    places: Vec<Places>,
    weight: Vec<f32>,
    table: Vec<Table>,
}

impl Phase {
    /// The same ideas with the same weight behind them, and empty tables.
    fn grow(&self) -> Self {
        Self {
            places: self.places.clone(),
            weight: self.weight.clone(),
            table: vec![Table::default(); self.places.len()],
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
        let table = vec![Table::default(); places.len()];
        let every_idea = Phase {
            places,
            weight,
            table,
        };
        let mut habits = Self {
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
        let mut together = 0.0;
        // Longer beats stand after the beat they grew from. Going backwards lets each one lean on
        // its parent's table as it was before this bit.
        let mut chances = vec![0.0; self.beats.len()];
        for b in (0..self.beats.len()).rev() {
            if self.beats[b].weight == 0.0 {
                continue;
            }
            let (earlier, rest) = self.beats.split_at_mut(b);
            let beat = &mut rest[0];
            let parent = beat.grew_from.map(|p| {
                let p = &earlier[p];
                &p.phases[self.heard % p.length]
            });
            let phase = &mut beat.phases[self.heard % beat.length];
            self.touched += phase.places.len() as u64;
            chances[b] = learn(phase, parent, past, bit, floor);
            together += beat.weight * chances[b];
        }
        self.heard += 1;
        self.reweigh(&chances, together);
        self.grow_from_leader();
        cost(together, 1)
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
                    places: phase.places[i],
                    chance: std::array::from_fn(|x| {
                        let borrowed = parent.and_then(|p| {
                            let j = p.places.binary_search(&phase.places[i]).ok()?;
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

/// Every idea at one count forecasts the bit, is weighed by how it did, and counts it. Returns the
/// chance they gave the bit together.
fn learn(phase: &mut Phase, parent: Option<&Phase>, past: u32, bit: Bit, floor: f32) -> f64 {
    let odds = |one: f32| if bit == 1 { one } else { 1.0 - one };
    let counted = |counts: &mut [u8; 2]| {
        if counts[bit as usize] == u8::MAX {
            *counts = counts.map(|c| c / 2);
        }
        counts[bit as usize] += 1;
    };
    let mut total = 0.0_f32;
    let mut heaviest = 0.0_f32;
    let mut walk = 0;
    let ideas = phase
        .places
        .iter()
        .zip(&mut phase.weight)
        .zip(&mut phase.table);
    for ((&places, weight), table) in ideas {
        let x = places.pattern(past);
        let borrowed = parent.map(|p| {
            while p.places.get(walk).is_some_and(|&q| q < places) {
                walk += 1;
            }
            if p.places.get(walk) == Some(&places) {
                alone(&p.table[walk][x])
            } else {
                0.5
            }
        });
        let counts = &mut table[x];
        *weight *= odds(forecast(counts, borrowed));
        total += *weight;
        heaviest = heaviest.max(*weight);
        counted(counts);
    }
    let least = floor * heaviest;
    if phase.weight.iter().any(|&w| w < least) {
        let keep: Vec<bool> = phase.weight.iter().map(|&w| w >= least).collect();
        let mut kept = keep.iter();
        phase
            .places
            .retain(|_| *kept.next().expect("one for each idea"));
        let mut kept = keep.iter();
        phase
            .table
            .retain(|_| *kept.next().expect("one for each idea"));
        phase.weight.retain(|&w| w >= least);
    }
    for weight in &mut phase.weight {
        *weight /= total;
    }
    f64::from(total)
}
