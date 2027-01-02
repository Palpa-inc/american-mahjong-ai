//! Any5 with a defense for the end of the wall: how likely each discard is to be the tile an opponent
//! needs, from the public log alone. The same network is shared across seats, tiles and cards.
//! Simulated continuations still use Any5's own policy.
use crate::{any5::Any5, bot::*, card::*, game::*};
const N: usize = 40;
type X = [f32; N];
#[derive(Default, Clone)]
struct History {
    // Keep claimed discards too. Only the last successful public call by
    // each seat and the observed discard order are needed at inference.
    events: Vec<(usize, usize)>,
    call: [usize; 4],
}

impl History {
    fn from_events(log: &[PublicEvent]) -> Self {
        let mut h = Self::default();
        for &PublicEvent([kind, s, _, face, _, _]) in log {
            match kind {
                0 => h.events.push((s as usize, face as usize)),
                2 => h.call[s as usize] = h.events.len(),
                _ => {}
            }
        }
        h
    }
}
fn rec(t: usize) -> f32 {
    1. / (1. + t as f32 * 0.25)
}
// Enumerate assignments compatible with exposures and the entire unknown
// stock. No concealed opponent rack or actual wall face is read here.
fn inputs(g: &Game, h: &History, op: usize, held: &Counts) -> [X; FACES] {
    let supply = g.supply();
    let unseen: Counts = std::array::from_fn(|f| supply[f] - held[f]);
    let l = Levels::of(&unseen);
    let (mut own, mut seen, mut after, mut turns) =
        ([0f32; FACES], [0f32; FACES], [0f32; FACES], 0usize);
    let mut n = [0f32; FACES];
    let mut nt = [0f32; FACES];
    let mut post = 0;
    for (i, &(s, f)) in h.events.iter().enumerate().rev() {
        nt[f] += 1.;
        if seen[f] == 0. {
            seen[f] = rec(turns);
        }
        if s == op {
            n[f] += 1.;
            if own[f] == 0. {
                own[f] = rec(turns);
            }
            if h.call[op] > 0 && i >= h.call[op] {
                after[f] = 1.;
                post += 1;
            }
            turns += 1;
        }
    }
    let e = &g.exposures[op];
    let mut xs = [[0f32; N]; FACES];
    let mut compatible = 0.;
    let mut ready = 0.;
    let mut relevance = 0.;
    for (id, ps) in g.layouts[op].lines.iter().enumerate() {
        for p in ps {
            let d = p.distance(&l);
            if d > 1 {
                continue;
            }
            let wait = if d == 0 {
                p.total.at[0]
            } else {
                p.improving(&l) & p.total.at[0]
            };
            if wait == 0 {
                continue;
            }
            compatible += 1.;
            ready += (d == 0) as u8 as f32;
            let mut dropped = 0.;
            let mut fresh = 0.;
            let mut late = 0.;
            let mut scarcity = 0.;
            for q in &p.slots {
                let f = q.face as usize;
                dropped += n[f];
                fresh += own[f];
                late += after[f];
                scarcity += (q.total - unseen[f]).max(0) as f32;
            }
            let weight = 1. / (1. + dropped + scarcity);
            relevance += weight;
            for q in &p.slots {
                let f = q.face as usize;
                if held[f] == 0 || wait >> f & 1 == 0 {
                    continue;
                }
                let x = &mut xs[f];
                x[0] += 1.;
                x[1] += weight;
                x[2] += 1. / wait.count_ones() as f32;
                x[3] += (d == 1) as u8 as f32;
                x[4] += (q.natural > 0) as u8 as f32;
                x[5] += (q.total == 2) as u8 as f32;
                x[6] += q.total as f32;
                x[7] += g.card.lines[id].points as f32;
                x[8] += dropped;
                x[9] += scarcity;
                x[10] = x[10].max(weight);
                x[11] += g.card.lines[id].concealed as u8 as f32;
                x[24] += fresh;
                x[25] += late;
                x[26] = x[26].max(weight / (1. + fresh + late));
                x[27] += weight / (1. + fresh + late);
            }
        }
    }
    for f in 0..JOKER {
        let x = &mut xs[f];
        if x[0] == 0. {
            continue;
        }
        for i in [3, 4, 5, 6, 7, 8, 9, 11, 24, 25] {
            x[i] /= x[0];
        }
        x[12] = x[0] / compatible;
        x[13] = x[1] / relevance;
        x[14] = compatible;
        x[15] = ready;
        x[16] = unseen[f] as f32;
        x[17] = unseen[JOKER] as f32;
        x[18] = g.wall.len() as f32;
        x[19] = e.len() as f32;
        x[20] = e.iter().map(|v| v.kind as f32).sum();
        x[21] = e.iter().map(|v| v.jokers as f32).sum();
        x[22] = held[f] as f32;
        x[23] = (f == FLOWER) as u8 as f32;
        x[28] = n[f];
        x[29] = nt[f];
        x[30] = own[f];
        x[31] = seen[f];
        x[32] = after[f];
        x[33] = post as f32;
        x[34] = if h.call[op] > 0 {
            rec(h.events.len() - h.call[op])
        } else {
            0.
        };
        x[35] = (turns as f32) / (h.events.len().max(1) as f32);
        x[36] = (seen[f] == 1.) as u8 as f32;
        x[37] = own.iter().sum();
        x[38] = after.iter().sum();
        x[39] = h
            .events
            .iter()
            .rev()
            .take(6)
            .filter(|&&(s, _)| s == op)
            .count() as f32;
        for i in [0, 1, 2, 14, 15, 27] {
            x[i] = x[i].ln_1p();
        }
    }
    xs
}
struct Net(Vec<f32>);
fn linear<const I: usize, const O: usize>(x: &[f32; I], w: &[f32]) -> [f32; O] {
    let mut y: [f32; O] = w[I * O..I * O + O].try_into().unwrap();
    for (k, &v) in x.iter().enumerate() {
        for j in 0..O {
            y[j] += v * w[k * O + j];
        }
    }
    y
}
impl Net {
    fn load(bytes: &[u8; 7748]) -> Self {
        let net = Self(
            bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                .collect(),
        );
        assert!(net.0.iter().all(|v| v.is_finite()));
        net
    }
    fn prob(&self, x: &X) -> f32 {
        let w = &self.0;
        let v: [f32; N] = std::array::from_fn(|i| (x[i] - w[i]) * w[i + N]);
        let h = linear::<N, 32>(&v, &w[2 * N..]).map(|v| v.max(0.));
        let z = linear::<32, 16>(&h, &w[2 * N + 32 * (N + 1)..]).map(|v| v.max(0.));
        let y = linear::<16, 1>(&z, &w[w.len() - 17..])[0];
        1. / (1. + (-y).exp())
    }
}
#[derive(PartialEq, Debug)]
struct Root {
    risk: [f32; FACES],
    scores: Vec<(usize, f32)>,
    orig: usize,
    distance: i32,
}
impl Root {
    fn new(g: &Game, h: &History, a: &Any5, i: usize, net: &Net) -> Self {
        let b = g.bot(g.turn, None, a.tuning());
        let mut risk = [0.; FACES];
        let mut alive = [1.; FACES];
        for j in 1..4 {
            let xx = inputs(g, h, (g.turn + j) % 4, &b.held);
            for (f, x) in xx.iter().enumerate() {
                if x[0] == 0. {
                    continue;
                }
                let p = net.prob(x);
                // Estimate immediate payment, discounting wins preempted by a closer seat.
                // Line price is an approximation; evaluation uses full settlement.
                risk[f] += alive[f] * p * 2. * x[7];
                alive[f] *= 1. - p;
            }
        }
        Self {
            risk,
            scores: a.0.base().scores(g, g.turn, &b),
            orig: b.rack[i] as usize,
            distance: b.best,
        }
    }
    fn pick(&self, g: &Game, i: usize, beta: f32) -> usize {
        let wall = g.wall.len();
        if beta == 0. || self.orig == JOKER || self.risk[self.orig] == 0. {
            return i;
        }
        let top = self
            .scores
            .iter()
            .map(|v| v.1)
            .fold(f32::NEG_INFINITY, f32::max);
        // Protect the existing eight-world decision. Charge for sacrificing
        // attack, less when we are far from a win with very few draws left.
        let urgency = if wall == 0 {
            0.
        } else if self.distance >= 2 && wall <= 6 {
            0.25
        } else if self.distance >= 3 && wall <= 14 {
            0.5
        } else {
            1.
        };
        let mut best = 0.;
        let mut idx = i;
        for &(f, score) in &self.scores {
            if f == self.orig || (f == JOKER && wall > 3) {
                continue;
            }
            let delta =
                beta * (self.risk[self.orig] - self.risk[f]) - urgency * (top - score + 0.65);
            if delta > best {
                best = delta;
                idx = g.hands[g.turn]
                    .iter()
                    .position(|&q| q as usize == f)
                    .unwrap();
            }
        }
        idx
    }
}

pub struct Any6 {
    base: Any5,
    danger: Net,
}
impl Default for Any6 {
    fn default() -> Self {
        Self {
            base: Any5::default(),
            danger: Net::load(include_bytes!("../nets/any6-risk.net")),
        }
    }
}
impl Player for Any6 {
    fn pure_claims(&self) -> bool { true }
    fn needs_history(&self) -> bool {
        true
    }
    fn tuning(&self) -> &Tuning {
        self.base.tuning()
    }
    fn pass(&self, g: &Game, s: usize, b: &Bot, n: usize) -> Vec<usize> {
        self.base.pass(g, s, b, n)
    }
    fn claim(&self, g: &Game, s: usize, b: &Bot, p: &Players) -> Option<Claim> {
        self.base.claim(g, s, b, p)
    }
    fn discard(&self, g: &Game, b: &Bot, p: &Players) -> usize {
        let i = self.base.discard(g, b, p);
        if b.wall > 24 || b.rack[i] as usize == JOKER {
            return i;
        }
        // A midgame snapshot without a log cannot reconstruct prior calls.
        let Some(log) = g.history.as_deref() else {
            return i;
        };
        let h = History::from_events(log);
        let r = Root::new(g, &h, &self.base, i, &self.danger);
        r.pick(g, i, 0.25)
    }
}
