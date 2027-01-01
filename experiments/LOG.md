# Experiment log

Each entry says what was asked, what was held fixed, what was expected before the run, and what came out. Dead ends stay in.

Unless an entry says otherwise, messages are 48 bits long (6 rows of 8), a round is 240 bits, every gap flips 5% of the bits, and figures are read over the last quarter of a stream. "±" is the standard error of the mean.

## 1. How much room does one cell have?

`cargo run --release -p experiments --bin one_cell`, about 2 minutes on 4 cores.

**Asked.** Rules take turns of one round in a single stream. What can one cell keep up with, and what can the same rules do with a cell each?

**Held fixed.** 24,000 bits of every rule, one gap of noise, patience of 60 bits. 12 streams for each line. With a cell each, the cells are told who speaks.

**Expected.** Trial runs on single streams had shown a cell doing well with one rule and poorly with three. So: messages arrive whole less often with every rule added to one cell, and stay level with a cell each.

**Came out.**

| Rules | Cells | Arrived whole | Lowest to highest | Structure found | Found by context trees | Weights touched |
|---|---|---|---|---|---|---|
| 1 | 1 | 78.8% ± 3.5 | 48.8 to 90.4 | 90.5% | 40.8% | 170M |
| 2 | 1 | 55.2% ± 2.7 | 38.4 to 67.6 | 66.6% | 42.1% | 309M |
| 3 | 1 | 32.0% ± 3.2 | 17.6 to 49.3 | 41.0% | 31.4% | 305M |
| 4 | 1 | 9.0% ± 0.4 | 6.4 to 11.0 | 12.3% | 26.6% | 358M |
| 2 | 2 | 78.5% ± 1.6 | 67.6 to 84.0 | 94.2% | 49.1% | 416M |
| 3 | 3 | 82.5% ± 0.7 | 79.5 to 87.2 | 94.8% | 41.4% | 662M |
| 4 | 4 | 80.0% ± 1.0 | 74.8 to 84.2 | 93.6% | 41.5% | 799M |

With nobody listening, 8.5% of messages cross one gap whole.

- **A cell fills up.** Each rule added takes about 23 points. At four rules the cell is as good as absent.
- **The room is in the cells.** With one each, four rules do as well as two.
- **Likely reason.** These rules read the same places and answer differently. At each count of its beat, a cell keeps one table for a set of places, so the rules blur into a compromise.
- **Context trees do better at four rules.** They look at 16 bits in one piece, which is enough to tell the rules apart now and then. A cell reads three places and can't.
- **No contradictions** among the claims, in any run.

**Directions.** How does the room change when a cell may read a fourth place, or keep a second table for the same places?
