use any2::{any7::Any7, any8::Any8, card::*, game::*};
use std::sync::Arc;

fn same_hands(card: Card, rows: &str) {
    let (ai, card) = (Any8::default(), Arc::new(card));
    for row in rows.lines() {
        let (seed, moves) = row.split_once(' ').unwrap();
        let g = play(&card, seed.parse().unwrap(), &[&ai; 4]);
        let d: Vec<String> = g.discards.iter().map(|(s, f)| format!("{s}:{f}")).collect();
        assert_eq!(d.join(","), moves, "deal {seed}");
    }
}

/// The hands played by the engine the numbers in ANY8.md were measured with.
#[test]
fn plays_the_hands_we_measured() {
    same_hands(Card::new(&PAI_CLASSIC), include_str!("any8-hands.txt"));
    same_hands(include_str!("../cards/new1.txt").parse().unwrap(), include_str!("any8-new1-hands.txt"));
}

/// Runs `check` at every pass of every seat of a few Charlestons.
fn each_pass(seeds: std::ops::Range<u64>, ai: &Any7, check: impl Fn(&Game, usize, Vec<usize>)) {
    let card = Arc::new(include_str!("../cards/new4.txt").parse::<Card>().unwrap());
    for seed in seeds {
        let mut g = Game::deal(&card, seed);
        while g.stage < 7 {
            if g.stage != 3 { for s in 0..4 { check(&g, s, ai.pass(&g, s, &g.bot(s, None, ai.tuning()), 3)) } }
            g.charleston_step(&[ai; 4]);
        }
    }
}

/// It may look at imagined racks only: with the hidden tiles dealt again it has to pass the same.
#[test]
fn passes_do_not_know_the_hidden_tiles() {
    let ai = Any7::new(32);
    each_pass(70..73, &ai, |g, s, picks| {
        let mut other = g.clone();
        other.redeal(s, &mut Rng(311));
        assert_eq!(picks, ai.pass(&other, s, &other.bot(s, None, ai.tuning()), 3));
    });
}

#[test]
fn the_quick_look_takes_the_same_tiles_as_the_rules() {
    let (ai, mut plain) = (Any7::new(32), Any7::new(32));
    plain.plain = true;
    each_pass(80..82, &ai, |g, s, picks| assert_eq!(picks, plain.pass(g, s, &g.bot(s, None, plain.tuning()), 3)));
}

/// Everyone chooses before a tile moves, so nobody can count what an earlier seat has just put down.
#[test]
fn every_seat_still_holds_its_tiles_when_the_others_choose() {
    struct Watch(any2::any5::Any5);
    impl Player for Watch {
        fn tuning(&self) -> &any2::bot::Tuning { self.0.tuning() }
        fn pass(&self, g: &Game, s: usize, b: &any2::bot::Bot, n: usize) -> Vec<usize> {
            assert_eq!(g.hands.each_ref().map(Vec::len), [14, 13, 13, 13]);
            self.0.pass(g, s, b, n)
        }
    }
    let ai = Watch(Default::default());
    Game::deal(&Arc::new(Card::new(&PAI_CLASSIC)), 5).charleston(&[&ai; 4]);
}
