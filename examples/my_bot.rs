//! Your own bot against any5: cargo run --release --example my_bot
//! `Player` has defaults for everything, so write only the decisions you want to make.
use any2::{any5::Any5, bot::*, card::*, game::*};
use std::sync::Arc;

struct Mine(Tuning);
impl Player for Mine {
    fn tuning(&self) -> &Tuning { &self.0 }
    /// Which position of `bot.rack` to throw. This one throws the first tile that isn't a joker.
    fn discard(&self, _: &Game, bot: &Bot, _: &Players) -> usize { bot.rack.iter().position(|&t| t as usize != JOKER).unwrap_or(0) }
}

fn main() {
    let (mine, ai) = (Mine(Tuning::default()), Any5::default());
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let mut money = [0; 4];
    for deal in 1..=100 {
        let g = play(&card, deal, &[&mine, &ai, &ai, &ai]);
        for s in 0..4 { money[s] += g.result.unwrap().money(s) }
    }
    println!("After 100 hands: you {}, the three AIs {:?}", money[0], &money[1..]);
}
