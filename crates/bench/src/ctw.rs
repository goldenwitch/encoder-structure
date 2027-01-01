//! Context tree weighting, a published learner, as a baseline.
//!
//! Willems, Shtarkov and Tjalkens, "The context-tree weighting method: basic properties" (1995).
//! Every set of contexts that forms a tree over the last `depth` bits gets a weight, and all of them
//! forecast together. A context is an unbroken run of recent bits, so a parent eight places back is
//! only seen together with the seven bits in between.

use crate::{Bit, meters::BitsPaid};
use std::f64::consts::LN_2;

#[derive(Clone, Copy, Default)]
struct Node {
    seen: [f32; 2],
    /// Natural log of the chance this node alone gave its bits.
    alone: f64,
    /// The same, mixed half and half with the split into two longer contexts.
    mixed: f64,
}

#[derive(Clone)]
pub struct ContextTree {
    depth: u32,
    nodes: Vec<Node>,
    past: u32,
}

impl ContextTree {
    pub fn new(depth: u32) -> Self {
        assert!((1..=24).contains(&depth), "a tree looks 1 to 24 bits back");
        Self {
            depth,
            nodes: vec![Node::default(); 2 << depth],
            past: 0,
        }
    }

    /// A node is named by a leading 1 and the last `d` bits.
    fn name(&self, d: u32) -> usize {
        1 << d | self.past as usize & ((1 << d) - 1)
    }

    /// Takes one bit in and returns what it cost: -log2 of the chance it was given beforehand.
    pub fn hear(&mut self, bit: Bit) -> f64 {
        let before = self.nodes[1].mixed;
        for d in (0..=self.depth).rev() {
            let id = self.name(d);
            // The two longer contexts add a 0 or a 1 in front of the last `d` bits.
            let longer = 1 << (d + 1) | id & ((1 << d) - 1);
            let split = (d < self.depth)
                .then(|| self.nodes[longer].mixed + self.nodes[longer | 1 << d].mixed);
            let node = &mut self.nodes[id];
            let [zeros, ones] = node.seen;
            let same = f64::from(node.seen[bit as usize]);
            node.alone += ((same + 0.5) / f64::from(zeros + ones + 1.0)).ln();
            node.seen[bit as usize] += 1.0;
            node.mixed = split.map_or(node.alone, |split| ln_sum(node.alone, split) - LN_2);
        }
        self.past = self.past << 1 | u32::from(bit);
        (before - self.nodes[1].mixed) / LN_2
    }

    /// Bits paid for a whole stream.
    pub fn read(&mut self, bits: &[Bit]) -> BitsPaid {
        let mut paid = BitsPaid::default();
        for &bit in bits {
            paid.add(self.hear(bit));
        }
        paid
    }
}

fn ln_sum(a: f64, b: f64) -> f64 {
    let (high, low) = if a > b { (a, b) } else { (b, a) };
    high + (low - high).exp().ln_1p()
}
