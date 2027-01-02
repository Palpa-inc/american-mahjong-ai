//! Your own bot against any8: cargo run --release --example my_bot
//! `Player` has defaults for everything, so write only the decisions you want to make.
use any2::{any8::Any8, bot::*, card::*, game::*};
use rayon::prelude::*;
use std::sync::Arc;

struct Mine(Tuning);
impl Player for Mine {
    fn tuning(&self) -> &Tuning { &self.0 }
    /// Which position of `bot.rack` to throw. This one throws the first tile that isn't a joker.
    fn discard(&self, _: &Game, bot: &Bot, _: &Players) -> usize { bot.rack.iter().position(|&t| t as usize != JOKER).unwrap_or(0) }
}

fn main() {
    let (mine, ai) = (Mine(Tuning::default()), Any8::default());
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let hands: Vec<[i32; 4]> = (1..=100u64).into_par_iter().map(|deal| {
        let end = play(&card, deal, &[&mine, &ai, &ai, &ai]).result.unwrap();
        std::array::from_fn(|s| end.money(s))
    }).collect();
    let money: [i32; 4] = std::array::from_fn(|s| hands.iter().map(|h| h[s]).sum());
    println!("After 100 hands: you {}, the three AIs {:?}", money[0], &money[1..]);
}
