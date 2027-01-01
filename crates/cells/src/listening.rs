//! Listening: working out what was said from what was heard.
//!
//! A bit may have been flipped on its way. Several versions of what was said are kept side by side,
//! each weighted by how well it fits the habits and how few flips it needs. This is filtering in a
//! hidden Markov process. Two versions that agree on every place the habits can see have the same
//! future, so they join and the heavier one speaks for both (the Viterbi algorithm). Where the
//! lighter one was nearly as heavy and said something else, that bit is marked as open, following
//! Hagenauer and Hoeher, "A Viterbi algorithm with soft-decision outputs" (1989).

use crate::habits::{Answer, Answers};
use bench::{Bit, meters::Claim};

/// Flip rates a listener chooses between, by evidence.
pub const RATES: [f32; 7] = [0.0025, 0.01, 0.025, 0.05, 0.1, 0.17, 0.27];
/// Most versions kept at a time.
const VERSIONS: usize = 64;
/// A version is dropped when it is this much lighter than the heaviest.
const TOO_LIGHT: f32 = 1.0 / (1 << 10) as f32;
/// No habit is trusted further than this.
const SUREST: f32 = 0.999;

/// What a listener makes of one stretch of bits.
#[derive(Clone, Debug)]
pub struct Believed {
    /// The heaviest version of what was said.
    pub said: Vec<Bit>,
    /// Bits on which a version nearly as heavy says something else.
    pub open: Vec<bool>,
    /// Bits it cost to describe what was heard, each forecast before it arrived.
    pub paid: f64,
    /// Versions weighed, added up over the stretch.
    pub touched: u64,
}

/// A row of bits that grows at its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Row([u64; 4]);

impl Row {
    const LONGEST: usize = 256;

    fn set(&mut self, at: usize, bit: bool) {
        self.0[at / 64] |= u64::from(bit) << (at % 64);
    }

    fn get(&self, at: usize) -> bool {
        self.0[at / 64] >> (at % 64) & 1 == 1
    }

    fn differences(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] ^ other.0[i]))
    }

    fn add(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a |= b;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Version {
    /// The last bits it says were said, the most recent lowest.
    recent: u32,
    weight: f32,
    said: Row,
    open: Row,
}

/// The chance that a 1 was said, from the chance that a 1 is heard.
fn under_the_noise(heard: f32, rate: f32) -> f32 {
    ((heard - rate) / (1.0 - 2.0 * rate)).clamp(1.0 - SUREST, SUREST)
}

fn chance_said(answers: &Answers, recent: u32, rate: f32) -> f32 {
    let look = |a: &Answer| a.chance[a.places.pattern(recent)];
    let leads = look(&answers.leads);
    // Two ideas that are nearly as heavy and lean opposite ways cancel out: no forecast.
    match &answers.nearly {
        Some(rival) if (look(rival) - 0.5) * (leads - 0.5) < 0.0 => 0.5,
        _ => under_the_noise(leads, rate),
    }
}

/// Listens to one stretch. `beat` holds the answers for every count, `start` is the count the
/// stretch begins at, and `recent` is what was said just before it.
pub fn listen(beat: &[Answers], start: usize, recent: u32, heard: &[Bit], rate: f32) -> Believed {
    assert!(
        heard.len() <= Row::LONGEST,
        "a stretch holds at most {} bits",
        Row::LONGEST
    );
    let reach = beat
        .iter()
        .flat_map(|a| [Some(&a.leads), a.nearly.as_ref()])
        .flatten()
        .map(|a| a.places.reach())
        .max()
        .unwrap_or(0)
        .max(1);
    let seen: u32 = (1 << reach) - 1;
    let mut versions = vec![Version {
        recent: recent & seen,
        weight: 1.0,
        said: Row::default(),
        open: Row::default(),
    }];
    let (mut paid, mut touched) = (0.0, 0);
    // Versions stay in the order of their recent bits. The bit that is about to fall out of sight is
    // the highest one, so the halves with a 0 and a 1 there are each in order, and joining versions
    // is a walk along both halves.
    let mut next = Vec::with_capacity(2 * VERSIONS);
    for (t, &bit) in heard.iter().enumerate() {
        touched += versions.len() as u64;
        let answers = &beat[(start + t) % beat.len()];
        let fits = |said: bool| if said == (bit == 1) { 1.0 - rate } else { rate };
        next.clear();
        let split = versions.partition_point(|v| v.recent >> (reach - 1) & 1 == 0);
        let (low, high) = versions.split_at(split);
        let (mut i, mut j) = (0, 0);
        let kept = seen >> 1;
        while i < low.len() || j < high.len() {
            let a = low.get(i).map(|v| v.recent & kept);
            let b = high.get(j).map(|v| v.recent & kept);
            let joined = a == b;
            let first = a.is_some() && (b.is_none() || a <= b);
            let (v, other) = match (first, joined) {
                (_, true) => (&low[i], Some(&high[j])),
                (true, _) => (&low[i], None),
                (false, _) => (&high[j], None),
            };
            i += usize::from(first);
            j += usize::from(!first || joined);
            let one = chance_said(answers, v.recent, rate);
            let other = other.map(|o| (o, chance_said(answers, o.recent, rate)));
            for said in [false, true] {
                let chance = |one: f32| if said { one } else { 1.0 - one };
                let mut version = *v;
                version.weight = v.weight * chance(one) * fits(said);
                if let Some((o, one)) = other {
                    let mut o = *o;
                    o.weight = o.weight * chance(one) * fits(said);
                    let weight = version.weight + o.weight;
                    version = Version {
                        weight,
                        ..join(version, o)
                    };
                }
                version.recent = (version.recent << 1 | u32::from(said)) & seen;
                version.said.set(t, said);
                next.push(version);
            }
        }
        let total: f32 = next.iter().map(|v| v.weight).sum();
        paid -= f64::from(total).log2();
        keep_heaviest(&mut next, total);
        std::mem::swap(&mut versions, &mut next);
    }
    let speaks = versions
        .into_iter()
        .reduce(join)
        .expect("one version is always kept");
    Believed {
        said: (0..heard.len())
            .map(|t| Bit::from(speaks.said.get(t)))
            .collect(),
        open: (0..heard.len()).map(|t| speaks.open.get(t)).collect(),
        paid,
        touched,
    }
}

/// The heavier version speaks, and remembers what a near tie left open.
fn join(a: Version, b: Version) -> Version {
    let (mut heavy, light) = if a.weight >= b.weight { (a, b) } else { (b, a) };
    if 2.0 * light.weight > heavy.weight {
        heavy.open.add(&heavy.said.differences(&light.said));
        heavy.open.add(&light.open);
    }
    heavy
}

fn keep_heaviest(versions: &mut Vec<Version>, total: f32) {
    let heaviest = versions.iter().map(|v| v.weight).fold(0.0, f32::max);
    let mut least = heaviest * TOO_LIGHT;
    if versions.len() > VERSIONS {
        let mut weights: Vec<f32> = versions.iter().map(|v| v.weight).collect();
        let (_, &mut cut, _) = weights.select_nth_unstable_by(VERSIONS, |a, b| b.total_cmp(a));
        // Strictly above the cut, unless everything is equally heavy.
        least = least.max(if cut < heaviest { cut.next_up() } else { cut });
    }
    versions.retain(|v| v.weight >= least);
    versions.truncate(2 * VERSIONS);
    for v in versions {
        v.weight /= total;
    }
}

/// The claims in a stretch, each with the earlier bits it was worked out from.
pub fn claims(beat: &[Answers], start: usize, believed: &Believed) -> Vec<Claim> {
    (0..believed.said.len())
        .filter(|&t| !believed.open[t])
        .map(|t| Claim {
            at: t,
            bit: believed.said[t],
            rests_on: beat[(start + t) % beat.len()]
                .leads
                .places
                .list()
                .into_iter()
                .filter_map(|back| t.checked_sub(back))
                .map(|at| (at, believed.said[at]))
                .collect(),
        })
        .collect()
}
