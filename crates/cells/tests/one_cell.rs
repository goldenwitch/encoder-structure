//! What a single closed cell does with a stream.

use bench::{
    Bit,
    knowing::Knowing,
    meters::{Arrived, BitsPaid, contradictions, share_equal},
    noise::Gaps,
    rng::Mulberry,
    signal::{Rule, coin_flips},
};
use cells::cell::Cell;

const ROUND: usize = 240;
const RULE: Rule = Rule::new(30, 8, 6);

fn heard(said: &[Bit]) -> Vec<Bit> {
    Gaps::new(1, 0.05, said.len(), 1).cross(said, 0, 0..1)
}

#[test]
fn learns_a_rule_through_noise_and_claims_without_contradiction() {
    let said = RULE.speak(36_000, &mut Mulberry::new(1));
    let heard = heard(&said);
    let mut cell = Cell::new(60.0);
    let (mut paid, mut arrived, mut claims) = (BitsPaid::default(), Arrived::default(), 0);
    for (r, (said, heard)) in said.chunks(ROUND).zip(heard.chunks(ROUND)).enumerate() {
        let late = r >= 100;
        let sent = cell.say(heard);
        let reasons = cell.claims(&sent);
        claims += reasons.len();
        assert_eq!(contradictions(&reasons), 0, "round {r}");
        for claim in &reasons {
            assert_eq!(
                claim.bit, sent.bits[claim.at],
                "a claim is what leaves the cell"
            );
        }
        if late {
            for (a, b) in said.chunks(48).zip(sent.bits.chunks(48)) {
                arrived.add(a, b);
            }
        }
        let cost = cell.learn(heard);
        if late {
            paid += BitsPaid {
                paid: cost,
                heard: ROUND as u64,
            };
        }
    }
    let knowing = Knowing::new(RULE, 0.05).saving(&heard);
    assert!(claims > 30_000, "{claims} claims");
    assert!(
        paid.structure_found(knowing) > 0.9,
        "found {}",
        paid.structure_found(knowing)
    );
    assert!(
        arrived.share_whole() > 0.75,
        "{} whole",
        arrived.share_whole()
    );
}

#[test]
fn speaking_leaves_no_trace() {
    let heard = heard(&RULE.speak(4_800, &mut Mulberry::new(2)));
    let (mut quiet, mut talkative) = (Cell::new(60.0), Cell::new(60.0));
    for round in heard.chunks(ROUND) {
        for other in heard.chunks(ROUND).take(3) {
            talkative.say(other);
        }
        assert_eq!(quiet.say(round).bits, talkative.say(round).bits);
        assert_eq!(quiet.learn(round), talkative.learn(round));
    }
    assert_eq!(quiet.touched, talkative.touched);
}

#[test]
fn finds_nothing_in_coin_flips() {
    let said = coin_flips(6_000, &mut Mulberry::new(3));
    let mut cell = Cell::new(60.0);
    let mut paid = 0.0;
    for round in said.chunks(ROUND) {
        let sent = cell.say(round);
        assert!(
            share_equal(&sent.bits, round) > 0.97,
            "it changed what it can't know"
        );
        paid += cell.learn(round);
    }
    assert!(paid > 5_990.0, "paid {paid} for 6,000 coin flips");
}
