//! Runs a graph of cells, one round at a time.
//!
//! In each round one route is on: one head, and the cells its bits pass through on the way to the
//! output. Only the cells on that route learn, each from everything it heard. A cell where several
//! connections arrive hears one of them in any round, so nothing has to be added together.
//!
//! Which route is on, and which connections exist, is settled out here. All a cell ever gets is the
//! bits that arrive.

use crate::{
    cell::{Cell, Sent},
    graph::{Layout, Limit, Node, Shape, Wiring},
};
use bench::{
    Bit,
    meters::{Claim, Survival, Touched},
    noise::Gaps,
    rng::SplitMix,
};
use std::{collections::HashMap, rc::Rc};

/// A graph that starts wide halves what a cell may hold once in this many rounds, until the limits of
/// its shape are met. This is successive halving (Karnin, Koren and Somekh, "Almost optimal
/// exploration in multi-armed bandits", 2013), with survival as the record.
const HALVING: usize = 100;

/// How the route for a round is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Routes are tried on the round, and the one whose bits survive best to the output is on.
    BySurvival,
    /// Any route that exists, by lot.
    ByLot,
    /// The head with the same number as the rule that speaks. This tells the graph something it
    /// could not know, and serves as a mark to compare with.
    Told,
}

/// How connections come to exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connections {
    /// Every connection within reach exists at first. The ones whose rounds survive best are kept.
    BySurvival,
    /// The same narrowing at the same times, and lots decide what is kept.
    ByLot,
    /// The graph is drawn by lot before the first round, and stays.
    FromTheStart,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub route: Route,
    pub connections: Connections,
    /// Most routes tried in a round.
    pub trials: usize,
    pub patience: f64,
}

/// What happened in one round.
#[derive(Clone, Debug)]
pub struct Round {
    pub route: Vec<Node>,
    pub output: Vec<Bit>,
    pub survival: Survival,
    /// The claims of each cell on the route, in order.
    pub claims: Vec<Vec<Claim>>,
}

pub struct Network {
    cells: Vec<Cell>,
    wiring: Wiring,
    settings: Settings,
    routes: Vec<Vec<Node>>,
    /// What each connection has carried since the last narrowing: the survival of every round it was
    /// on for, added up. A connection that is used more often and survives better counts for more.
    carried: HashMap<(Node, Node), f64>,
    rounds: usize,
    /// How many connections may leave and enter a cell for now, while the graph is still wide.
    for_now: Option<(usize, usize)>,
    rng: SplitMix,
    trying: u64,
}

/// One cell's part in a trial run.
struct Step {
    heard: Vec<Bit>,
    sent: Sent,
}

struct Run {
    steps: Vec<Rc<Step>>,
    output: Vec<Bit>,
    survival: Survival,
}

/// What a round is heard through.
struct Air<'a> {
    said: &'a [Bit],
    at: usize,
    gaps: &'a Gaps,
}

impl Network {
    pub fn new(layout: Layout, shape: Shape, settings: Settings, seed: u64) -> Self {
        assert!(settings.trials > 0, "a round needs at least one trial");
        let mut rng = SplitMix::new(seed, "network");
        let (wiring, for_now) = match settings.connections {
            Connections::FromTheStart => (Wiring::by_lot(layout, shape, &mut rng), None),
            Connections::BySurvival | Connections::ByLot => {
                let wide = Wiring::wide(layout, shape);
                let widest = wide.widest();
                (wide, Some(widest))
            }
        };
        let routes = wiring.routes();
        assert!(!routes.is_empty(), "no route reaches the output");
        Self {
            cells: vec![Cell::new(settings.patience); layout.cells()],
            wiring,
            settings,
            routes,
            carried: HashMap::new(),
            rounds: 0,
            for_now,
            rng,
            trying: 0,
        }
    }

    pub fn wiring(&self) -> &Wiring {
        &self.wiring
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// Weights touched by every cell, trial runs included.
    pub fn touched(&self) -> Touched {
        let mut all = Touched {
            learning: 0,
            listening: self.trying,
        };
        for cell in &self.cells {
            all += cell.touched;
        }
        all
    }

    /// Carries one round through the graph. `at` is where the round begins in the stream, and
    /// `speaker` is the rule that speaks, which only [`Route::Told`] looks at.
    pub fn round(&mut self, said: &[Bit], at: usize, gaps: &Gaps, speaker: usize) -> Round {
        let air = Air { said, at, gaps };
        let mut steps = HashMap::new();
        let tried = self.routes_to_try(speaker);
        let runs: Vec<Run> = tried
            .iter()
            .map(|route| self.run(route, &air, &mut steps))
            .collect();
        let mut best = 0;
        for (i, run) in runs.iter().enumerate() {
            if run.survival.score() > runs[best].survival.score() {
                best = i;
            }
        }
        let route = tried[best].clone();
        let run = &runs[best];
        let claims = route
            .iter()
            .zip(&run.steps)
            .map(|(&c, s)| self.cells[c].claims(&s.sent))
            .collect();
        for (&cell, step) in route.iter().zip(&run.steps) {
            self.cells[cell].learn(&step.heard);
        }
        let output = self.wiring.layout().output();
        for (i, &from) in route.iter().enumerate() {
            let to = route.get(i + 1).copied().unwrap_or(output);
            *self.carried.entry((from, to)).or_insert(0.0) += run.survival.score();
        }
        self.rounds += 1;
        if self.rounds.is_multiple_of(HALVING) {
            self.narrow();
        }
        Round {
            route,
            output: run.output.clone(),
            survival: run.survival,
            claims,
        }
    }

    /// Routes that exist, in an order drawn by lot so that the first of several equals is a fair pick.
    fn routes_to_try(&mut self, speaker: usize) -> Vec<Vec<Node>> {
        match self.settings.route {
            Route::Told => {
                let head = speaker % self.wiring.layout().rows;
                let own = self.routes.iter().find(|r| r[0] == head);
                vec![
                    own.expect("the head that is told to speak has a route")
                        .clone(),
                ]
            }
            Route::ByLot => vec![self.routes[self.rng.below(self.routes.len())].clone()],
            Route::BySurvival => {
                let mut routes = self.routes.clone();
                self.rng.shuffle(&mut routes);
                routes.truncate(self.settings.trials);
                routes
            }
        }
    }

    /// Halves what a cell may hold, and keeps the connections that carried most.
    fn narrow(&mut self) {
        let Some((out, into)) = self.for_now else {
            return;
        };
        let (out, into) = (out.div_ceil(2), into.div_ceil(2));
        let shape = self.wiring.shape();
        let meet = |limit: Limit, for_now: usize| match limit {
            Limit::AtMost(most) => Limit::AtMost(most.max(for_now)),
            Limit::Any => Limit::Any,
        };
        let carried = std::mem::take(&mut self.carried);
        let by_survival = self.settings.connections == Connections::BySurvival;
        self.wiring.narrow(
            meet(shape.out, out),
            meet(shape.into, into),
            |a, b| {
                if by_survival {
                    carried.get(&(a, b)).copied().unwrap_or(0.0)
                } else {
                    0.0
                }
            },
            &mut self.rng,
        );
        self.routes = self.wiring.routes();
        self.for_now = (!self.wiring.is_legal()).then_some((out, into));
    }

    /// Carries a round along one route and leaves no trace in the cells. Routes that begin with the
    /// same cells share those steps.
    fn run(&mut self, route: &[Node], air: &Air, steps: &mut HashMap<Vec<Node>, Rc<Step>>) -> Run {
        let layout = self.wiring.layout();
        let mut bits = air.said.to_vec();
        let mut crossed = 0;
        let mut taken: Vec<Rc<Step>> = Vec::with_capacity(route.len());
        for (i, &cell) in route.iter().enumerate() {
            // One gap stands in front of every column.
            let gaps = layout.column(cell) + 1;
            let step = steps.entry(route[..=i].to_vec()).or_insert_with(|| {
                let heard = air.gaps.cross(&bits, air.at, crossed..gaps);
                let sent = self.cells[cell].say(&heard);
                self.trying += sent.touched;
                Rc::new(Step { heard, sent })
            });
            bits.clone_from(&step.sent.bits);
            crossed = gaps;
            taken.push(Rc::clone(step));
        }
        let output = air.gaps.cross(&bits, air.at, crossed..layout.columns);
        let head = &taken[0];
        let survival = Survival::new(&head.heard, &head.sent.bits, &output);
        Run {
            steps: taken,
            output,
            survival,
        }
    }
}
