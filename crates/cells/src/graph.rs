//! Graphs of closed cells, and the three limits that shape them.
//!
//! Cells stand in columns. The signal comes in on the left, and every connection points to the
//! right. Cells in the first column are heads: they hear the signal itself. The output stands after
//! the last column. Three limits say which connections can exist:
//!
//! - **out**: how many connections may leave a cell,
//! - **into**: how many may arrive at a cell,
//! - **reach**: how many columns a connection may cross.
//!
//! The output takes any number of connections, since every route has to end there.

use bench::rng::SplitMix;
use std::{fmt, str::FromStr};

/// A cell, or the output, which has the number after the last cell.
pub type Node = usize;

/// The most of something, or no limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Limit {
    AtMost(usize),
    Any,
}

impl Limit {
    pub fn allows(self, count: usize) -> bool {
        match self {
            Self::AtMost(most) => count <= most,
            Self::Any => true,
        }
    }
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AtMost(most) => write!(f, "{most}"),
            Self::Any => f.write_str("any"),
        }
    }
}

impl FromStr for Limit {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s.parse() {
            _ if s == "any" => Ok(Self::Any),
            Ok(0) | Err(_) => Err(format!("expected a number from 1, or any, and found {s:?}")),
            Ok(most) => Ok(Self::AtMost(most)),
        }
    }
}

/// The rule every cell in a graph follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub out: Limit,
    pub into: Limit,
    pub reach: Limit,
}

impl Shape {
    /// One connection out, one in, to the next column: separate stacks, side by side.
    pub const STACKS: Self = Self {
        out: Limit::AtMost(1),
        into: Limit::AtMost(1),
        reach: Limit::AtMost(1),
    };
}

/// Written out/in/reach, such as `1/any/any`.
impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.out, self.into, self.reach)
    }
}

impl FromStr for Shape {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let parts: Vec<&str> = s.split('/').collect();
        let &[out, into, reach] = parts.as_slice() else {
            return Err(format!(
                "expected out/in/reach, such as 1/any/any, and found {s:?}"
            ));
        };
        Ok(Self {
            out: out.parse()?,
            into: into.parse()?,
            reach: reach.parse()?,
        })
    }
}

/// Where the cells stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub columns: usize,
    pub rows: usize,
}

impl Layout {
    pub fn cells(&self) -> usize {
        self.columns * self.rows
    }

    pub fn output(&self) -> Node {
        self.cells()
    }

    /// Columns are counted from 0. The output stands in a column of its own, after the last.
    pub fn column(&self, node: Node) -> usize {
        node / self.rows
    }

    pub fn heads(&self) -> std::ops::Range<Node> {
        0..self.rows
    }
}

/// The connections that exist in a graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wiring {
    layout: Layout,
    shape: Shape,
    /// Where each cell's connections lead.
    to: Vec<Vec<Node>>,
}

impl Wiring {
    /// Every connection the reach allows, with the other two limits still open.
    pub fn wide(layout: Layout, shape: Shape) -> Self {
        let mut wiring = Self {
            layout,
            shape,
            to: Vec::new(),
        };
        wiring.to = (0..layout.cells())
            .map(|a| {
                (a + 1..=layout.output())
                    .filter(|&b| wiring.in_reach(a, b))
                    .collect()
            })
            .collect();
        wiring
    }

    /// A graph drawn by lot that keeps to every limit.
    pub fn by_lot(layout: Layout, shape: Shape, rng: &mut SplitMix) -> Self {
        let mut wiring = Self::wide(layout, shape);
        wiring.narrow(shape.out, shape.into, |_, _| 0.0, rng);
        wiring
    }

    /// Goes through every connection within reach, strongest first, and makes each one that the two
    /// limits still have room for. Equals take their turn by lot.
    pub fn narrow(
        &mut self,
        out: Limit,
        into: Limit,
        strength: impl Fn(Node, Node) -> f64,
        rng: &mut SplitMix,
    ) {
        let mut possible: Vec<(Node, Node)> = Self::wide(self.layout, self.shape)
            .to
            .iter()
            .enumerate()
            .flat_map(|(a, to)| to.iter().map(move |&b| (a, b)))
            .collect();
        rng.shuffle(&mut possible);
        possible.sort_by(|&(a, b), &(c, d)| strength(c, d).total_cmp(&strength(a, b)));
        self.to = vec![Vec::new(); self.layout.cells()];
        for (a, b) in possible {
            let room = b == self.layout.output() || into.allows(self.arriving(b) + 1);
            if room && out.allows(self.to[a].len() + 1) {
                self.to[a].push(b);
            }
        }
    }

    /// The most connections that leave a cell, and the most that arrive at one.
    pub fn widest(&self) -> (usize, usize) {
        let out = self.to.iter().map(Vec::len).max().unwrap_or(0);
        let into = (0..self.layout.cells())
            .map(|b| self.arriving(b))
            .max()
            .unwrap_or(0);
        (out, into)
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    pub fn leaving(&self, cell: Node) -> &[Node] {
        &self.to[cell]
    }

    /// How many connections arrive at a node.
    pub fn arriving(&self, node: Node) -> usize {
        self.to.iter().filter(|to| to.contains(&node)).count()
    }

    fn in_reach(&self, a: Node, b: Node) -> bool {
        let (from, to) = (self.layout.column(a), self.layout.column(b));
        to > from && self.shape.reach.allows(to - from)
    }

    /// Every way from a head to the output.
    pub fn routes(&self) -> Vec<Vec<Node>> {
        self.layout
            .heads()
            .flat_map(|head| self.routes_from(head))
            .collect()
    }

    /// Every way from one cell to the output. The output itself is left out of the list.
    pub fn routes_from(&self, cell: Node) -> Vec<Vec<Node>> {
        let mut routes = Vec::new();
        for &next in &self.to[cell] {
            if next == self.layout.output() {
                routes.push(vec![cell]);
            } else {
                for rest in self.routes_from(next) {
                    routes.push([&[cell], rest.as_slice()].concat());
                }
            }
        }
        routes
    }

    /// Whether every connection keeps to the limits.
    pub fn is_legal(&self) -> bool {
        (0..self.to.len()).all(|a| {
            self.shape.out.allows(self.to[a].len())
                && self.shape.into.allows(self.arriving(a))
                && self.to[a].iter().all(|&b| self.in_reach(a, b))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Layout = Layout {
        columns: 3,
        rows: 3,
    };

    fn every_shape() -> Vec<Shape> {
        let limits = [Limit::AtMost(1), Limit::AtMost(2), Limit::Any];
        let mut shapes = Vec::new();
        for out in limits {
            for into in limits {
                shapes.extend(limits.map(|reach| Shape { out, into, reach }));
            }
        }
        shapes
    }

    #[test]
    fn stacks_stay_apart() {
        for seed in 0..20 {
            let wiring = Wiring::by_lot(LAYOUT, Shape::STACKS, &mut SplitMix::new(seed, "test"));
            let routes = wiring.routes();
            assert_eq!(routes.len(), 3);
            let mut cells: Vec<Node> = routes.concat();
            cells.sort_unstable();
            assert_eq!(cells, (0..9).collect::<Vec<_>>());
        }
    }

    #[test]
    fn no_limits_means_every_connection() {
        let shape = "any/any/any".parse().unwrap();
        let wiring = Wiring::by_lot(LAYOUT, shape, &mut SplitMix::new(1, "test"));
        // From each head: straight out, through one cell of either later column, or through both.
        assert_eq!(wiring.routes().len(), 3 * (1 + 3 + 3 + 9));
    }

    #[test]
    fn one_way_out_never_splits() {
        let shape = "1/any/any".parse().unwrap();
        for seed in 0..20 {
            let wiring = Wiring::by_lot(LAYOUT, shape, &mut SplitMix::new(seed, "test"));
            assert_eq!(wiring.routes().len(), 3, "one route for each head");
        }
    }

    #[test]
    fn graphs_by_lot_keep_to_their_limits() {
        for shape in every_shape() {
            for seed in 0..20 {
                let wiring = Wiring::by_lot(LAYOUT, shape, &mut SplitMix::new(seed, "test"));
                assert!(wiring.is_legal(), "{shape}");
                assert!(!wiring.routes().is_empty(), "{shape}");
            }
        }
    }

    #[test]
    fn narrowing_keeps_the_strongest() {
        let shape = "1/any/any".parse().unwrap();
        let mut wiring = Wiring::wide(LAYOUT, shape);
        let strength = |a, b| if b == a + 4 { 1.0 } else { 0.0 };
        wiring.narrow(
            shape.out,
            shape.into,
            strength,
            &mut SplitMix::new(1, "test"),
        );
        for a in [0, 1, 3, 4] {
            assert_eq!(wiring.leaving(a), [a + 4]);
        }
        assert!(wiring.is_legal());
    }

    #[test]
    fn shapes_are_read_from_text() {
        for shape in every_shape() {
            assert_eq!(shape.to_string().parse(), Ok(shape));
        }
        assert!("1/0/any".parse::<Shape>().is_err());
        assert!("1/1".parse::<Shape>().is_err());
    }
}
