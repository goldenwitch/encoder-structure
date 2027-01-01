//! How much room does one cell have?
//!
//! Rules take turns of one round in a single stream. One cell hears all of it. Beside it, each rule
//! gets a cell of its own, told who speaks. Every rule says the same number of bits in every arm.

use bench::{
    Bit,
    ctw::ContextTree,
    knowing::Knowing,
    meters::{Arrived, BitsPaid, Spread, Touched, contradictions},
    noise::Gaps,
    signal::{Rule, Stream},
};
use cells::cell::Cell;
use experiments::{Table, percent, run_all};

const RULES: [u8; 4] = [30, 90, 150, 45];
const ROUND: usize = 240;
const ROUNDS_EACH: usize = 100;
const NOISE: f64 = 0.05;
const STREAMS: u32 = 12;
const PATIENCE: f64 = 60.0;

struct Job {
    rules: usize,
    cells: usize,
    stream: u32,
}

struct Outcome {
    arrived: Arrived,
    found: f64,
    found_by_trees: f64,
    touched: Touched,
    contradictions: u64,
}

fn run(job: &Job) -> Outcome {
    let rules: Vec<Rule> = RULES[..job.rules]
        .iter()
        .map(|&n| Rule::new(n, 8, 6))
        .collect();
    let len = ROUND * ROUNDS_EACH * rules.len();
    let said = Stream::taking_turns(&rules, ROUND, len, job.stream);
    let heard = Gaps::new(1, NOISE, len, u64::from(job.stream)).cross(&said.bits, 0, 0..1);

    let mut cells = vec![Cell::new(PATIENCE); job.cells];
    let mut trees = vec![ContextTree::new(16); job.cells];
    let (mut arrived, mut paid, mut trees_paid) =
        (Arrived::default(), BitsPaid::default(), BitsPaid::default());
    let mut contradicting = 0;
    let rounds = said.bits.chunks(ROUND).zip(heard.chunks(ROUND)).enumerate();
    for (r, (said, heard)) in rounds {
        let who = r % rules.len() % cells.len();
        let sent = cells[who].say(heard);
        contradicting += contradictions(&cells[who].claims(&sent));
        let cost = cells[who].learn(heard);
        let trees_cost = trees[who].read(heard);
        // Read over the last quarter, when what can settle has settled.
        if 4 * r >= 3 * ROUNDS_EACH * rules.len() {
            for (said, sent) in said.chunks(48).zip(sent.bits.chunks(48)) {
                arrived.add(said, sent);
            }
            paid += BitsPaid {
                paid: cost,
                heard: ROUND as u64,
            };
            trees_paid += trees_cost;
        }
    }
    let knowing = rules
        .iter()
        .enumerate()
        .map(|(k, &rule)| {
            let own: Vec<Bit> = heard
                .chunks(ROUND)
                .skip(k)
                .step_by(rules.len())
                .flatten()
                .copied()
                .collect();
            Knowing::new(rule, NOISE).saving(&own)
        })
        .sum::<f64>()
        / rules.len() as f64;
    let mut touched = Touched::default();
    for cell in &cells {
        touched += cell.touched;
    }
    Outcome {
        arrived,
        found: paid.structure_found(knowing),
        found_by_trees: trees_paid.structure_found(knowing),
        touched,
        contradictions: contradicting,
    }
}

fn main() -> std::io::Result<()> {
    let arms: Vec<(usize, usize)> = (1..=4)
        .map(|k| (k, 1))
        .chain((2..=4).map(|k| (k, k)))
        .collect();
    let jobs: Vec<Job> = arms
        .iter()
        .flat_map(|&(rules, cells)| {
            (1..=STREAMS).map(move |stream| Job {
                rules,
                cells,
                stream,
            })
        })
        .collect();
    let outcomes = run_all(&jobs, run);

    let mut table = Table::new(
        "one_cell",
        &[
            "rules",
            "cells",
            "stream",
            "whole",
            "wrong",
            "found",
            "found_by_trees",
            "learning",
            "listening",
            "contradictions",
        ],
    );
    for (job, o) in jobs.iter().zip(&outcomes) {
        table.line(&[
            &job.rules,
            &job.cells,
            &job.stream,
            &percent(o.arrived.share_whole()),
            &percent(o.arrived.share_wrong()),
            &percent(o.found),
            &percent(o.found_by_trees),
            &o.touched.learning,
            &o.touched.listening,
            &o.contradictions,
        ]);
    }
    println!(
        "| Rules | Cells | Arrived whole | Lowest to highest | Structure found | Found by context trees | Weights touched |"
    );
    println!("|---|---|---|---|---|---|---|");
    for ((rules, cells), o) in arms.iter().zip(outcomes.chunks(STREAMS as usize)) {
        let read = |f: &dyn Fn(&Outcome) -> f64| Spread::of(&o.iter().map(f).collect::<Vec<_>>());
        let whole = read(&|o| o.arrived.share_whole());
        println!(
            "| {rules} | {cells} | {}% ± {} | {} to {} | {}% | {}% | {:.0}M |",
            percent(whole.mean),
            percent(whole.error),
            percent(whole.low),
            percent(whole.high),
            percent(read(&|o| o.found).mean),
            percent(read(&|o| o.found_by_trees).mean),
            read(&|o| o.touched.total() as f64).mean / 1e6,
        );
    }
    println!("\nSaved to {}", table.save()?.display());
    Ok(())
}
