//! The newest AI, the one on the web page: any7's Charleston, then any6's play.
use crate::{any6::Any6, any7::Any7, bot::*, game::*};

#[derive(Default)]
pub struct Any8 { passes: Any7, rest: Any6 }
impl Player for Any8 {
    fn pure_claims(&self) -> bool { true }
    fn needs_history(&self) -> bool { true }
    fn tuning(&self) -> &Tuning { self.rest.tuning() }
    fn pass(&self, g: &Game, seat: usize, bot: &Bot, n: usize) -> Vec<usize> { self.passes.pass(g, seat, bot, n) }
    fn discard(&self, g: &Game, bot: &Bot, p: &Players) -> usize { self.rest.discard(g, bot, p) }
    fn claim(&self, g: &Game, s: usize, bot: &Bot, p: &Players) -> Option<Claim> { self.rest.claim(g, s, bot, p) }
}
