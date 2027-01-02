//! Any4 with both neural policies fine-tuned on paired terminal payouts.
//! Passes, legal masks, swaps and search use the same code as the baseline.
use crate::{any2::Any2, any4::Any4, bot::*, game::*};

pub struct Any5(pub(crate) Any4);

impl Any5 {
    /// The two neural policies alone, e.g. for ranking an opening discard.
    pub fn policy() -> Any2 {
        Any2::with_networks(
            include_bytes!("../nets/any5-discard.net"),
            include_bytes!("../nets/any5-call.net"),
        )
    }
}
impl Default for Any5 {
    fn default() -> Self {
        Self(Any4::with_policy(Self::policy()))
    }
}
impl Player for Any5 {
    fn pure_claims(&self) -> bool { true }
    fn tuning(&self) -> &Tuning {
        self.0.tuning()
    }
    fn pass(&self, g: &Game, seat: usize, b: &Bot, n: usize) -> Vec<usize> {
        self.0.pass(g, seat, b, n)
    }
    fn discard(&self, g: &Game, b: &Bot, p: &Players) -> usize {
        self.0.discard(g, b, p)
    }
    fn claim(&self, g: &Game, seat: usize, b: &Bot, p: &Players) -> Option<Claim> {
        self.0.claim(g, seat, b, p)
    }
}
