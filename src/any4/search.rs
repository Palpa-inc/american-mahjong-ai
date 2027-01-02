//! The root sees its own rack, public history and wall length. Each simulated
//! table rebuilds the entire hidden pool from stock. Alternatives on the same
//! table face the same draws and use the same continuation policy.
use super::{features::*, Any4};
use crate::{bot::*, card::*, game::*};

struct Belief {
    unseen: Counts,
    odds: [[f32; FACES]; 4],
    size: [usize; 4],
}
impl Belief {
    fn new(g: &Game, b: &Bot, model: &[f32]) -> Self {
        let unseen = std::array::from_fn(|f| b.supply[f] - b.held[f]);
        let mut odds = [[0.; FACES]; 4];
        let mut size = [0; 4];
        for s in 0..4 {
            if s == g.turn {
                continue;
            }
            let inputs = membership(g, s, &unseen);
            size[s] = 13
                - g.exposures[s]
                    .iter()
                    .map(|e| e.kind as usize)
                    .sum::<usize>();
            for f in 0..FACES {
                // Softened odds for sampling without replacement. Exact seat
                // sizes supply the constraint missing from independent logits.
                odds[s][f] = (logit(model, &inputs[f]) * 0.84).clamp(-7., 5.).exp();
            }
        }
        Self { unseen, odds, size }
    }

    fn sample(&self, g: &Game, b: &Bot, rng: &mut Rng) -> Game {
        let mut left = self.unseen;
        let mut hands: [Vec<u8>; 4] = std::array::from_fn(|_| Vec::with_capacity(14));
        hands[g.turn].extend_from_slice(b.rack);
        let mut order = [(g.turn + 1) % 4, (g.turn + 2) % 4, (g.turn + 3) % 4];
        rng.shuffle(&mut order);
        // Interleave opponents to avoid giving the first rack all contested tiles.
        for k in 0..13 {
            for &s in &order {
                if k >= self.size[s] {
                    continue;
                }
                let weights = &self.odds[s];
                let total: f32 = left.iter().zip(weights).map(|(&n, &w)| n as f32 * w).sum();
                let mut needle = rng.unit() as f32 * total;
                let mut take = 0;
                for f in 0..FACES {
                    if left[f] == 0 {
                        continue;
                    }
                    take = f;
                    needle -= weights[f] * left[f] as f32;
                    if needle <= 0. {
                        break;
                    }
                }
                hands[s].push(take as u8);
                left[take] -= 1;
            }
        }
        let mut wall = Vec::with_capacity(g.wall.len());
        for (f, n) in left.into_iter().enumerate() {
            wall.extend(std::iter::repeat_n(f as u8, n as usize));
        }
        debug_assert_eq!(wall.len(), g.wall.len());
        rng.shuffle(&mut wall);
        Game {
            history: None,
            card: g.card.clone(),
            hands,
            exposures: g.exposures.clone(),
            layouts: g.layouts.clone(),
            commitments: [None; 4],
            styles: std::array::from_fn(|_| rng.next()),
            discards: g.discards.clone(),
            wall,
            turn: g.turn,
            from: g.from,
            result: None,
            calls: g.calls,
            stage: 8,
        }
    }
}

// A cheap, non-recursive rollout policy. The engine handles the calls, swaps,
// wins, priorities and settlement. Keep the tiles shared by the best live ways.
struct Continuation(Tuning);
impl Player for Continuation {
    fn pure_claims(&self) -> bool { true }
    fn tuning(&self) -> &Tuning {
        &self.0
    }
    fn discard(&self, g: &Game, b: &Bot, _: &Players) -> usize {
        if b.wall == 0 && b.held[JOKER] > 0 {
            return b.rack.iter().position(|&x| x as usize == JOKER).unwrap();
        }
        let hand = Levels::of(&b.held);
        let stock = Levels::of(&b.supply);
        let mut keep = [0f32; FACES];
        for (l, ps) in b.layout.lines.iter().enumerate() {
            for p in ps {
                let d = p.distance(&hand);
                if d > b.best + 1 || !p.reachable(&stock) {
                    continue;
                }
                let w = b.card.lines[l].points as f32 * if d == b.best { 1. } else { 0.08 };
                for x in &p.slots {
                    let f = x.face as usize;
                    if b.held[f] <= x.total {
                        keep[f] += w;
                    }
                }
                if p.total.missing(&hand) - hand.jokers >= p.natural.missing(&hand) {
                    keep[JOKER] += w;
                }
            }
        }
        for (i, &(_, f)) in g.discards.iter().rev().take(12).enumerate() {
            keep[f as usize] -= 1. / (1. + i as f32);
        }
        for (s, e) in g.exposures.iter().enumerate() {
            if s != g.turn {
                for a in e {
                    keep[a.face as usize] += 1.5;
                }
            }
        }
        b.rack
            .iter()
            .enumerate()
            .min_by(|(_, x), (_, y)| keep[**x as usize].total_cmp(&keep[**y as usize]))
            .unwrap()
            .0
    }
}

// Short-horizon residual payout estimate. A final draw may already have
// completed the rack even though choose() hasn't settled that turn yet.
fn value(g: &Game, seat: usize) -> f32 {
    if let Some(result) = g.result {
        return result.money(seat) as f32;
    }
    let supply = g.supply();
    let remaining = Levels::of(&supply);
    let mut utility = 0.;
    for s in 0..4 {
        let held = count(&g.hands[s]);
        let h = Levels::of(&held);
        let mut best = 0f32;
        for (i, ps) in g.layouts[s].lines.iter().enumerate() {
            for p in ps {
                let d = p.distance(&h);
                if d > 3 || !p.reachable(&remaining) {
                    continue;
                }
                if d == 0 && s == g.turn {
                    let (l, jokerless) = g.best_line(s, &h).unwrap();
                    return Outcome::Win(Win {
                        seat: s,
                        line: l,
                        from: g.from,
                        jokerless,
                        points: g.card.lines[l].points,
                    })
                    .money(seat) as f32;
                }
                let mut mask = p.improving(&h);
                let mut outs = 0.;
                while mask != 0 {
                    let f = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    outs += (supply[f] - held[f]) as f32 * if f == JOKER { 0.45 } else { 1. };
                }
                let live = outs * g.wall.len() as f32 / (g.wall.len() + 30) as f32;
                let chance = match d {
                    1 => (live * 0.46).min(0.9),
                    2 => (live * 0.07).min(0.45),
                    _ => (live * 0.012).min(0.12),
                };
                best = best.max(chance * g.card.lines[i].points as f32);
            }
        }
        utility += best * if seat == s { 4.5 } else { -1.5 };
    }
    utility
}
fn rollout(mut g: Game, idx: usize, players: &Players) -> f32 {
    let seat = g.turn;
    g.after_discard(idx, players);
    for _ in 0..7 {
        if g.result.is_some() {
            break;
        }
        g.step(players);
    }
    value(&g, seat)
}

fn public_seed(g: &Game, b: &Bot) -> u64 {
    let mut r = Rng(239803 + g.turn as u64);
    for &n in &b.held {
        r.0 = Rng(r.0 ^ n as u64).next();
    }
    for &(s, t) in &g.discards {
        r.0 = Rng(r.0 ^ (s as u64 * 64 + t as u64)).next();
    }
    r.0
}

/// A decision record for auditing how often simulations affect play.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Decision {
    pub index: usize,
    pub prior_index: usize,
    pub comparisons: usize,
    pub gain: f32,
    pub standard_error: f32,
}
impl Decision {
    fn direct(i: usize) -> Self {
        Self {
            index: i,
            prior_index: i,
            comparisons: 0,
            gain: 0.,
            standard_error: 0.,
        }
    }
}

impl Any4 {
    /// Per-copy marginals before sampling with physical rack constraints.
    /// The acting seat's entry is left at zero.
    pub fn forecast(&self, g: &Game, b: &Bot) -> [[f32; FACES]; 4] {
        let unseen = std::array::from_fn(|f| b.supply[f] - b.held[f]);
        std::array::from_fn(|s| {
            if s == g.turn {
                return [0.; FACES];
            }
            let features = membership(g, s, &unseen);
            std::array::from_fn(|f| {
                if unseen[f] == 0 {
                    0.
                } else {
                    sigmoid(logit(&self.weights[OFFSET..], &features[f]))
                }
            })
        })
    }
    pub fn decision(&self, g: &Game, b: &Bot, players: &Players) -> Decision {
        if b.wall == 0 && b.held[JOKER] > 0 {
            return Decision::direct(b.rack.iter().position(|&x| x as usize == JOKER).unwrap());
        }
        if self.worlds == 0
            || b.wall == 0
            || b.wall > 24
            || (b.best > 2
                && b.wall > 9
                && !g
                    .exposures
                    .iter()
                    .enumerate()
                    .any(|(s, e)| s != g.turn && e.len() >= 2))
        {
            return Decision::direct(self.base.discard(g, b, players));
        }
        let mut options = self.base.scores(g, g.turn, b);
        options.sort_by(|a, b| b.1.total_cmp(&a.1));
        let index = |n: usize| {
            b.rack
                .iter()
                .position(|&x| x as usize == options[n].0)
                .unwrap()
        };
        let first = index(0);
        if options.len() == 1 || options[0].1 - options[1].1 > 2.5 {
            return Decision::direct(first);
        }
        let second = index(1);
        let belief = Belief::new(g, b, &self.weights[OFFSET..]);
        let mut rng = Rng(public_seed(g, b));
        let then = Continuation(*self.tuning());
        let pl: Players = [&then; 4];
        let (mut sum, mut sq) = (0., 0.);
        for _ in 0..self.worlds {
            let world = belief.sample(g, b, &mut rng);
            let a = rollout(world.clone(), first, &pl);
            let diff = rollout(world, second, &pl) - a;
            sum += diff;
            sq += diff * diff;
        }
        let n = self.worlds as f32;
        let mean = sum / n;
        let se = ((sq / n - mean * mean).max(0.) / (n - 1.).max(1.)).sqrt();
        let prior = options[0].1 - options[1].1;
        let index = if mean > 0.25 + prior * 0.7 + 0.85 * se {
            second
        } else {
            first
        };
        Decision {
            index,
            prior_index: first,
            comparisons: self.worlds,
            gain: mean,
            standard_error: se,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn samples_preserve_the_stock_and_do_not_read_hidden_locations() {
        let card = Arc::new(Card::new(&PAI_CLASSIC));
        let ai = Any4::default();
        let pl: Players = [&ai; 4];
        let mut exposed = false;
        let mut searched = 0;
        let mut sampled = 0;
        for seed in 3..12 {
            let mut g = Game::deal(&card, seed);
            g.charleston(&pl);
            while g.result.is_none() {
                let Some(i) = g.choose(&pl) else { break };
                if g.wall.len() <= 24 {
                    let b = g.bot(g.turn, None, ai.tuning());
                    let mut changed = g.clone();
                    changed.redeal(g.turn, &mut Rng(31));
                    let other = changed.bot(changed.turn, None, ai.tuning());
                    let d = ai.decision(&g, &b, &pl);
                    assert_eq!(d.index, i);
                    assert_eq!(d, ai.decision(&changed, &other, &pl));
                    assert_eq!(ai.forecast(&g, &b), ai.forecast(&changed, &other));
                    if d.comparisons > 0 {
                        assert_eq!(d.comparisons, 8);
                        searched += 1;
                    }
                    let belief = Belief::new(&g, &b, &ai.weights[OFFSET..]);
                    let m = belief.sample(&g, &b, &mut Rng(99));
                    let alt = Belief::new(&changed, &other, &ai.weights[OFFSET..]).sample(
                        &changed,
                        &other,
                        &mut Rng(99),
                    );
                    assert_eq!(m.hands, alt.hands);
                    assert_eq!(m.wall, alt.wall);
                    assert_eq!(m.hands[g.turn], g.hands[g.turn]);
                    assert_eq!(m.wall.len(), g.wall.len());
                    assert_eq!(
                        m.hands.each_ref().map(Vec::len),
                        g.hands.each_ref().map(Vec::len)
                    );
                    let mut supply = m.supply();
                    for &tile in m.hands.iter().flatten().chain(m.wall.iter()) {
                        supply[tile as usize] -= 1;
                    }
                    assert_eq!(supply, [0; FACES]);
                    exposed |= g.calls > 0;
                    sampled += 1;
                }
                g.after_discard(i, &pl);
            }
        }
        assert!(exposed && sampled > 0 && searched > 0);
    }
}
