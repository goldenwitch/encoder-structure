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

## Running it

Rust 1.88 or later is the only requirement.

```sh
cargo test --workspace
cargo run --release -p bench                   # what can be found in seven rules, through 0 to 3 gaps
cargo run --release -p bench -- 30:12:8 90:8:6 # the same for rules of your choice
```

The tests also meet figures saved from an earlier C implementation: the same seeds give the same streams bit for bit, and context trees pay the same number of bits for them.

## Built on

- F. M. J. Willems, Y. M. Shtarkov and T. J. Tjalkens, [The context-tree weighting method: basic properties](https://webmath.univ-rennes1.fr/stat/GPE/COURBES/articles/willems95.pdf), 1995.
- S. Wolfram's elementary cellular automata.
- Mulberry32 by Tommy Ettinger (public domain), and SplitMix64 by G. L. Steele, D. Lea and C. H. Flood.

## License

MIT
