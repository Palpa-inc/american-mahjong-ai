//! The AI. One network picks every discard and one answers every call. The Charleston, joker swaps and winning
//! follow the rules in bot.rs.
use crate::bot::*;
use crate::game::*;
use crate::student::*;

pub struct Any2 { tuning: Tuning, discard: Student, call: Student }

impl Default for Any2 {
    fn default() -> Any2 {
        let mut tuning = Tuning::default();
        tuning.set("open=1,second_above=6,caution=1.5");
        Any2 { tuning, discard: Student::read(include_bytes!("../nets/any2-discard.net")), call: Student::read(include_bytes!("../nets/any2-call.net")) }
    }
}

impl Any2 {
    /// Every tile the player to move could throw, best first, with how often the AI leans to it (0 to 1).
    pub fn ranked(&self, g: &Game) -> Vec<(usize, f64)> {
        let bot = g.bot(g.turn, None, &self.tuning);
        let s = self.discard.discards(&g.card, &view(g, g.turn, &bot, None));
        let top = s.iter().map(|x| x.1).fold(f32::MIN, f32::max);
        let all: f64 = s.iter().map(|x| ((x.1 - top) as f64).exp()).sum();
        let mut out: Vec<_> = s.into_iter().map(|(f, x)| (f, ((x - top) as f64).exp() / all)).collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        out
    }
}

impl Player for Any2 {
    fn tuning(&self) -> &Tuning { &self.tuning }
    fn discard(&self, g: &Game, bot: &Bot, _: &Players) -> usize { self.discard.discard(g, bot) }
    fn claim(&self, g: &Game, seat: usize, bot: &Bot, _: &Players) -> Option<Claim> {
        let face = g.discards.last()?.1 as usize;
        match bot.claim(face) { win @ Some(Claim::Win { .. }) => win, _ => self.call.claim(g, seat, bot, face) }
    }
}
