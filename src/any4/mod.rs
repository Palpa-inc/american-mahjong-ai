//! Learned Charleston packet values, belief sampling and paired lookahead.
#[doc(hidden)]
pub mod features;
pub mod fast;
pub mod packet;
mod search;
use crate::{any2::Any2, bot::*, game::*};
use features::WEIGHTS;
pub use search::Decision;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    Value,
    Focused,
    Hybrid,
    Broad,
}
pub struct Any4 {
    base: Any2,
    weights: [f32; WEIGHTS],
    profile: Profile,
    worlds: usize,
}

impl Any4 {
    pub fn base(&self) -> &Any2 { &self.base }
    /// Keep the selected Charleston model and search settings fixed while
    /// comparing alternative discard and call networks.
    pub fn with_policy(base: Any2) -> Self {
        Self {
            base,
            ..Self::default()
        }
    }
    pub fn new(profile: Profile, worlds: usize) -> Self {
        Self::from_weights(profile, worlds, include_str!("../../nets/round2.txt"))
    }
    pub fn from_weights(profile: Profile, worlds: usize, text: &str) -> Self {
        let weights: [f32; WEIGHTS] = text
            .split_whitespace()
            .map(|x| x.parse::<f32>().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .expect("invalid model");
        assert!(weights.iter().all(|x| x.is_finite()));
        Self {
            base: Any2::default(),
            weights,
            profile,
            worlds,
        }
    }
}
impl Default for Any4 {
    fn default() -> Self {
        Self::new(Profile::Value, 8)
    }
}
impl Player for Any4 {
    fn pure_claims(&self) -> bool { true }
    fn tuning(&self) -> &Tuning {
        self.base.tuning()
    }
    fn pass(&self, g: &Game, seat: usize, b: &Bot, n: usize) -> Vec<usize> {
        self.packet(g, seat, b, n)
    }
    fn discard(&self, g: &Game, b: &Bot, p: &Players) -> usize {
        self.decision(g, b, p).index
    }
    fn claim(&self, g: &Game, seat: usize, b: &Bot, p: &Players) -> Option<Claim> {
        self.base.claim(g, seat, b, p)
    }
}
