//! The released player has to choose what the one we measured chose.
use any2::{any2::Any2, card::*, game::*};
use std::sync::Arc;

#[test]
fn plays_the_hands_we_measured() {
    let ai = Any2::default();
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    for row in include_str!("any2-hands.txt").lines() {
        let (seed, moves) = row.split_once(' ').unwrap();
        let g = play(&card, seed.parse().unwrap(), &[&ai; 4]);
        let d: Vec<String> = g.discards.iter().map(|(s, f)| format!("{s}:{f}")).collect();
        assert_eq!(d.join(","), moves, "deal {seed}");
    }
}
