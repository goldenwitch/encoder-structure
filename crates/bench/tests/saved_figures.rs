//! Figures saved from an earlier C implementation, met again here with the same seeds.

use bench::{
    Bit,
    ctw::ContextTree,
    knowing::Knowing,
    rng::Mulberry,
    signal::{Rule, coin_flips, shuffled},
};

/// The C program drew the noise from the same generator, right after the signal.
fn heard(rule: Rule, rate: f64, len: usize) -> Vec<Bit> {
    let mut rng = Mulberry::new(5);
    let mut bits = rule.speak(len, &mut rng);
    for bit in &mut bits {
        *bit ^= Bit::from(rng.unit() < rate);
    }
    bits
}

#[test]
fn streams_are_the_same_bit_for_bit() {
    // FNV-1a over the bits, worked out by the C program.
    for (number, rate, len, expected) in [
        (30, 0.0, 16_000, 0xf908_3da4_3960_7e3d_u64),
        (30, 0.05, 16_000, 0x2f50_6bb5_b3c7_a6c0),
        (110, 0.0, 8_000, 0x9a8e_a6fd_2028_78c8),
        (150, 0.0, 8_000, 0x7967_e125_3044_cc77),
        (250, 0.05, 8_000, 0xb4ab_a75e_862d_ee9a),
        (90, 0.05, 8_000, 0xec9c_dfe6_3f5a_093c),
    ] {
        let found = heard(Rule::new(number, 12, 8), rate, len)
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        assert_eq!(found, expected, "rule {number} at {rate}");
    }
}

#[test]
fn context_trees_pay_the_same() {
    // The C program printed five digits.
    for (number, rate, len, expected) in [
        (30, 0.0, 16_000, 15_926.0),
        (30, 0.05, 16_000, 16_006.0),
        (90, 0.05, 8_000, 7_959.7),
        (110, 0.0, 8_000, 7_257.9),
        (150, 0.0, 8_000, 5_550.4),
        (250, 0.05, 8_000, 4_572.1),
    ] {
        let paid = ContextTree::new(16)
            .read(&heard(Rule::new(number, 12, 8), rate, len))
            .paid;
        let digit = if expected > 10_000.0 { 0.5 } else { 0.05 };
        assert!(
            (paid - expected).abs() <= digit,
            "rule {number} at {rate}: {paid}"
        );
    }
}

#[test]
fn a_listener_who_knows_saves_what_it_should() {
    // When every first row gives its own message and bits flip with chance p, a message of r rows
    // costs one random row and the flips: a saving of 1 - 1/r - h(p). The C program estimated the
    // same figure from 150 messages, which puts it within about two and a half points.
    let h = |p: f64| {
        if p == 0.0 {
            0.0
        } else {
            -p * p.log2() - (1.0 - p) * (1.0 - p).log2()
        }
    };
    for (rule, rate, saved) in [
        ("30:12:8", 0.0, 0.875),
        ("30:12:8", 0.05, 0.5904),
        ("30:8:6", 0.0, 0.8333),
        ("30:8:6", 0.05, 0.557),
        ("30:8:6", 0.1, 0.3868),
    ] {
        let rule: Rule = rule.parse().unwrap();
        let exact = 1.0 - 1.0 / f64::from(rule.rows) - h(rate);
        let found = Knowing::new(rule, rate).saving(&heard(rule, rate, 3_000 * rule.message_len()));
        assert!(
            (found - exact).abs() < 0.008,
            "{rule} at {rate}: {found} for {exact}"
        );
        assert!(
            (saved - exact).abs() < 0.025,
            "{rule} at {rate}: {saved} for {exact}"
        );
    }
}

#[test]
fn nothing_is_saved_where_there_is_nothing_to_find() {
    let mut rng = Mulberry::new(3);
    let mixed_up = shuffled(Rule::new(150, 8, 6).speak(20_000, &mut rng), &mut rng);
    for bits in [coin_flips(20_000, &mut rng), mixed_up] {
        let saving = ContextTree::new(16).read(&bits).saving();
        assert!(saving < 0.002, "saved {saving}");
    }
}
