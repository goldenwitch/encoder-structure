# encoder-structure

Small self-training encoders listen to a noisy stream, learn what structure they can from it, and pass on what they believe was said. This repository measures how the **shape of the graph** they form changes what reaches the far end.

## The bench

`crates/bench` holds everything an experiment needs around the encoders.

- **Signals** (`signal.rs`): streams whose structure is known. A message starts with a random row of bits, and one of Wolfram's 256 elementary rules grows each next row from the one above. In `30:8:6`, rule 30 grows messages of 6 rows, 8 bits wide. Several rules can take turns in one stream.
- **Noise** (`noise.rs`): a stream crosses a row of gaps, and each gap flips some of the bits. The flips in a gap are drawn once, so every listener across it hears the same ones. Differences between graphs then come from the graphs.
- **A knowing listener** (`knowing.rs`): it is told the rule and where messages start, and tries every message that could have been sent. It marks the most that can be found.
- **Context trees** (`ctw.rs`): a published learner, as a baseline.

Every experiment is read with the same meters (`meters.rs`):

| Meter | What it reads |
|---|---|
| Bits paid | The sum of -log2 of the chance a forecaster gave each bit before hearing it. A coin flip costs 1. |
| Structure found | Bits saved, as a share of what the knowing listener saves |
| Survival | How much of a round is still there at the final output: the share of what was said, times the share of what was heard |
| Arrived whole | Share of messages with every bit right at the final output |
| Wrong bits | Share of bits that differ from what was first said |
| Compute | Weights touched, for learning and for listening |
| Contradictions | Pairs of claims that take the same bit to be two different things |

## A cell

`crates/cells` holds the encoder. A cell is closed: it knows its own rule and what it hears. It works in rounds.

- **Habits** (`habits.rs`): what tends to follow what. An idea reads up to three places in the last 24 bits and counts which bit followed each pattern there. It can also keep a beat, with tables of its own at each count. All ideas are there from the start, and each bit multiplies the weight behind an idea by the chance that idea gave it. An idea that falls 60 bits behind the leader is dropped.
- **Listening** (`listening.rs`): what was said under the noise. Several versions of the last round are weighed by how well they fit the habits and how few flips they need. The flip rate is weighed the same way.
- **Claims** (`cell.rs`): all claims in a round come from the one heaviest version, so no two of them rest on pasts that contradict each other. Where a version nearly as heavy says something else, the bit leaves as heard.
- **Doubt** (`cell.rs`): a second set of habits learns from a past taken exactly as heard. The cell makes claims only while the past it believes describes the stream better.

Speaking changes nothing in a cell, so a round can be tried before it counts. Learning is a separate step, and it takes in everything the cell heard.

## A graph of cells

Cells stand in columns, and every connection points to the right. The first column hears the signal, and the output stands after the last. Every cell in a graph follows one rule with three limits, written out/in/reach:

| Limit | What it says | Tightest |
|---|---|---|
| out | How many connections may leave a cell | 1: paths join and never split |
| in | How many may arrive at a cell | 1: paths split and never join |
| reach | How many columns a connection may cross | 1: only the next column |

So `1/1/1` is a row of separate stacks, and `1/any/any` gives each cell a single connection, picked from every cell to its right. Turning one limit at a time gives a grid of graphs whose neighbours differ in one rule (`graph.rs`).

A graph runs in rounds (`network.rs`):

- **One route is on.** A route is one head and the cells its bits pass on the way to the output. Several routes are tried on the round, and the one whose bits survive best is on.
- **Only that route learns**, each cell from everything it heard.
- **A cell hears one connection at a time.** Several may arrive at it, and in any round one of them is on. Nothing is ever added together.
- **Connections are selected.** A graph starts with every connection its reach allows. Every 100 rounds each cell may hold half as many, until the shape's limits are met. The connections that carried the most surviving rounds are kept.
- **Cells stay closed.** Trying, choosing and narrowing happen outside them. A cell gets the bits that arrive and nothing else.

Every column has one noisy gap in front of it. A connection that skips a column still crosses its gap, so every route crosses the same noise.

## Experiments

`experiments/LOG.md` records each one: what was asked, what was expected, and what came out. The results, stream by stream, are in `experiments/results`.

## Running it

Rust 1.88 or later is the only requirement.

```sh
cargo test --workspace
cargo run --release -p bench                   # what can be found in seven rules, through 0 to 3 gaps
cargo run --release -p bench -- 30:12:8 90:8:6 # the same for rules of your choice
cargo run --release -p experiments --bin one_cell
```

The tests also meet figures saved from an earlier C implementation: the same seeds give the same streams bit for bit, and context trees pay the same number of bits for them.

## Built on

- F. M. J. Willems, Y. M. Shtarkov and T. J. Tjalkens, [The context-tree weighting method: basic properties](https://webmath.univ-rennes1.fr/stat/GPE/COURBES/articles/willems95.pdf), 1995.
- F. M. J. Willems, Y. M. Shtarkov and T. J. Tjalkens, [Context weighting for general finite-context sources](https://research.tue.nl/en/publications/context-weighting-for-general-finite-context-sources/), 1996: weighing sets of places.
- R. E. Krichevsky and V. K. Trofimov, "The performance of universal encoding", 1981: turning counts into chances.
- D. J. C. MacKay and L. C. Bauman Peto, "A hierarchical Dirichlet language model", 1995: a finer table that leans on a coarser one.
- M. Herbster and M. K. Warmuth, "Tracking the best expert", 1998: sharing a little weight so that a late starter can catch up.
- J. Hagenauer and P. Hoeher, "A Viterbi algorithm with soft-decision outputs and its applications", 1989: marking the bits on which a near tie disagrees.
- Z. Karnin, T. Koren and O. Somekh, "Almost optimal exploration in multi-armed bandits", 2013: successive halving, used to narrow a graph.
- S. Wolfram's elementary cellular automata.
- Mulberry32 by Tommy Ettinger (public domain), and SplitMix64 by G. L. Steele, D. Lea and C. H. Flood.

## License

MIT
