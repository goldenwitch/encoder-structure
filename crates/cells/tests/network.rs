//! Graphs of cells at work.

use bench::{
    meters::contradictions,
    noise::Gaps,
    signal::{Rule, Stream},
};
use cells::{
    graph::{Layout, Shape},
    network::{Connections, Network, Round, Route, Settings},
};

const ROUND: usize = 240;
const LAYOUT: Layout = Layout {
    columns: 2,
    rows: 2,
};
const SETTINGS: Settings = Settings {
    route: Route::BySurvival,
    connections: Connections::BySurvival,
    trials: 4,
    patience: 30.0,
};

fn listen(shape: &str, settings: Settings, rounds: usize) -> (Network, Vec<Round>, Stream) {
    let rules = [Rule::new(30, 8, 6), Rule::new(90, 8, 6)];
    let said = Stream::taking_turns(&rules, ROUND, rounds * ROUND, 1);
    let gaps = Gaps::new(LAYOUT.columns, 0.03, rounds * ROUND, 1);
    let mut network = Network::new(LAYOUT, shape.parse().unwrap(), settings, 1);
    let heard = said
        .bits
        .chunks(ROUND)
        .enumerate()
        .map(|(r, bits)| network.round(bits, r * ROUND, &gaps, r % 2))
        .collect();
    (network, heard, said)
}

#[test]
fn a_wide_graph_narrows_to_its_shape() {
    let shape: Shape = "1/any/any".parse().unwrap();
    let (network, rounds, _) = listen("1/any/any", SETTINGS, 210);
    assert!(network.wiring().is_legal());
    assert_eq!(network.wiring().shape(), shape);
    // Once narrowed, the route that is on is always one of the two that are left.
    let left = network.wiring().routes();
    assert_eq!(left.len(), 2);
    for round in &rounds[200..] {
        assert!(left.contains(&round.route), "{:?}", round.route);
    }
}

#[test]
fn nothing_a_cell_claims_contradicts_itself() {
    let (_, rounds, _) = listen("any/any/any", SETTINGS, 120);
    let claims: usize = rounds.iter().flat_map(|r| &r.claims).map(Vec::len).sum();
    assert!(claims > 10_000, "{claims} claims");
    assert!(
        rounds
            .iter()
            .flat_map(|r| &r.claims)
            .all(|c| contradictions(c) == 0)
    );
}

#[test]
fn a_cell_that_was_never_on_has_learned_nothing() {
    let settings = Settings {
        route: Route::Told,
        connections: Connections::FromTheStart,
        ..SETTINGS
    };
    let (network, rounds, _) = listen("1/any/any", settings, 20);
    for (c, cell) in network.cells().iter().enumerate() {
        let was_on = rounds.iter().any(|r| r.route.contains(&c));
        assert_eq!(cell.touched.learning > 0, was_on, "cell {c}");
    }
}

#[test]
fn the_same_seed_gives_the_same_run() {
    let (a, b) = (
        listen("2/2/any", SETTINGS, 40),
        listen("2/2/any", SETTINGS, 40),
    );
    for (a, b) in a.1.iter().zip(&b.1) {
        assert_eq!((&a.route, &a.output), (&b.route, &b.output));
    }
    assert_eq!(a.0.touched(), b.0.touched());
}

#[test]
fn a_graph_that_knows_nothing_passes_on_what_it_hears() {
    let (_, rounds, said) = listen("1/1/1", SETTINGS, 1);
    let gaps = Gaps::new(LAYOUT.columns, 0.03, ROUND, 1);
    assert_eq!(rounds[0].output, gaps.cross(&said.bits[..ROUND], 0, 0..2));
}
