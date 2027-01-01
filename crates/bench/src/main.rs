//! Prints what can be found in each rule, and how much of it one published learner finds.

use bench::{
    ctw::ContextTree,
    knowing::Knowing,
    meters::Arrived,
    noise::{Gaps, rate_across},
    rng::Mulberry,
    signal::Rule,
};

const MESSAGES: usize = 4_000;

fn main() -> Result<(), String> {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let rules = if given.is_empty() {
        [30, 45, 60, 90, 102, 110, 150]
            .map(|n| Rule::new(n, 8, 6))
            .to_vec()
    } else {
        given.iter().map(|s| s.parse()).collect::<Result<_, _>>()?
    };
    println!("{MESSAGES} messages of each rule. Each gap flips 5% of the bits.\n");
    println!(
        "| Rule | Gaps | Flipped | Most that can be saved | Saved by context trees | Messages a knowing listener gets whole |"
    );
    println!("|---|---|---|---|---|---|");
    for rule in rules {
        let len = rule.message_len();
        let said = rule.speak(MESSAGES * len, &mut Mulberry::new(1));
        let noise = Gaps::new(3, 0.05, said.len(), 1);
        for gaps in 0..=noise.count() {
            let rate = rate_across(0.05, gaps);
            let heard = noise.cross(&said, 0, 0..gaps);
            let knowing = Knowing::new(rule, rate);
            let mut arrived = Arrived::default();
            for (said, heard) in said.chunks_exact(len).zip(heard.chunks_exact(len)) {
                arrived.add(said, knowing.hear(heard).0);
            }
            println!(
                "| {rule} | {gaps} | {:.1}% | {:.1}% | {:.1}% | {:.1}% |",
                100.0 * rate,
                100.0 * knowing.saving(&heard),
                100.0 * ContextTree::new(16).read(&heard).saving(),
                100.0 * arrived.share_whole(),
            );
        }
    }
    Ok(())
}
