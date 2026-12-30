//! A challenger using Any2's frozen networks. During the Charleston, rescore
//! the remaining rack after every pick, taking the recipient's card into account.
use crate::any2::Any2;
use crate::bot::{Bot, Claim, Tuning};
use crate::card::{stock, Layout, Levels, FACES, JOKER};
use crate::game::{Game, Player, Players};
use crate::student::top;

#[derive(Default)]
pub struct Any3 {
    base: Any2,
}

/// Count how often tiles occur alone and together on this card. Use concrete
/// suit assignments, so a dot does not help a group requiring a bam.
struct Demand {
    copies: [f32; FACES],
    together: [[f32; FACES]; FACES],
    scale: f32,
    joker_heavy: bool,
}

impl Demand {
    fn of(layout: &Layout) -> Self {
        let mut copies = [0.; FACES];
        let mut together = [[0.; FACES]; FACES];
        let mut ways = 0;
        let mut mandatory = 0;
        for p in layout.lines.iter().flatten() {
            ways += 1;
            for x in &p.slots {
                let f = x.face as usize;
                copies[f] += x.total as f32;
                mandatory += (x.total - stock()[f]).max(0) as usize;
                for y in &p.slots {
                    together[f][y.face as usize] += (x.total * y.total) as f32;
                }
            }
        }
        let scale = (FACES - 1) as f32 / copies.iter().sum::<f32>().max(1.);
        Self {
            copies,
            together,
            scale,
            // The discard network scores a partial rack without explicitly
            // modelling how many jokers the finished groups must consume.
            joker_heavy: ways > 0 && mandatory * 2 >= ways,
        }
    }

    /// Soft penalties in network score units. Repeated tiles and combinations
    /// that go together on many lines make particularly helpful packets.
    fn penalty(&self, f: usize, packet: &[usize]) -> f32 {
        let mut loss = 2. * (self.copies[f] * self.scale).sqrt();
        for &q in packet {
            let overlap = if f == q {
                1.
            } else {
                self.together[f][q] / (self.copies[f] + self.copies[q] + 1.)
            };
            loss += 3. * overlap;
        }
        loss
    }
}

impl Player for Any3 {
    fn tuning(&self) -> &Tuning {
        self.base.tuning()
    }

    fn pass(&self, game: &Game, seat: usize, bot: &Bot, count: usize) -> Vec<usize> {
        if count == 0 {
            return vec![];
        }
        let demand = Demand::of(bot.layout);
        // If even the full natural stock leaves at least half a joker missing
        // per assignment on average, prefer the original completion odds.
        if demand.joker_heavy {
            return bot.pass(count);
        }
        let mut indices: Vec<_> = (0..bot.rack.len()).collect();
        let mut rack = bot.rack.to_vec();
        let mut supply = bot.supply;
        let mut packet = Vec::with_capacity(count);
        let mut picks = Vec::with_capacity(count);
        for step in 0..count {
            // Remove sent tiles from both counts: they are known to be in the
            // packet and cannot be drawn by this player during selection.
            let remaining;
            let current = if step == 0 {
                bot
            } else {
                remaining = Bot::new(
                    bot.card, bot.layout, &rack, supply, 0, false, None, bot.wall, bot.t,
                );
                &remaining
            };
            let mut scores = self.base.scores(game, seat, current);
            scores.retain(|&(f, _)| f != JOKER);
            // A tile absent from every line helps neither player. This matters
            // on small cards where the network has little evidence to rank it.
            if scores.iter().any(|&(f, _)| demand.copies[f] == 0.) {
                scores.retain(|&(f, _)| demand.copies[f] == 0.);
            }
            for (f, score) in &mut scores {
                *score -= demand.penalty(*f, &packet);
            }
            let f = top(&scores);
            let i = rack.iter().position(|&x| x as usize == f).unwrap();
            packet.push(f);
            picks.push(indices.remove(i));
            rack.remove(i);
            supply[f] -= 1;
        }
        picks.sort_unstable();
        picks
    }

    fn discard(&self, g: &Game, bot: &Bot, players: &Players) -> usize {
        if bot.wall == 0 {
            // No more draws. A discarded joker cannot be called, so this
            // guarantees a wall game instead of risking a last-tile loss.
            if let Some(index) = bot.rack.iter().position(|&f| f as usize == JOKER) {
                return index;
            }
            let danger = possible_wins(g, bot);
            let mut scores = self.base.scores(g, g.turn, bot);
            if scores.iter().any(|&(f, _)| danger & (1 << f) == 0) {
                scores.retain(|&(f, _)| danger & (1 << f) == 0);
            }
            let face = top(&scores);
            return bot.rack.iter().position(|&f| f as usize == face).unwrap();
        }
        self.base.discard(g, bot, players)
    }

    fn claim(&self, g: &Game, seat: usize, bot: &Bot, players: &Players) -> Option<Claim> {
        self.base.claim(g, seat, bot, players)
    }
}

/// Conservative union of possible winning discards. Give each opponent the
/// whole unseen pool in turn, including the option of receiving our last copy.
fn possible_wins(g: &Game, bot: &Bot) -> u64 {
    let unseen = Levels::of(&std::array::from_fn(|f| bot.supply[f] - bot.held[f]));
    let mut danger = 0;
    for (seat, layout) in g.layouts.iter().enumerate() {
        if seat == g.turn {
            continue;
        }
        for p in layout.lines.iter().flatten() {
            danger |= match p.distance(&unseen) {
                0 => p.total.at[0],
                1 => p.improving(&unseen) & p.total.at[0],
                _ => 0,
            };
        }
    }
    danger
}
