//! Joint optimization of up to three tiles. An assignment is indifferent to
//! tiles outside it, so overlapping packets can share one model evaluation.
use super::{features::*, Any4, Profile};
use crate::{bot::*, card::*, game::*};

fn packets(rack: &[u8], start: usize, left: usize, mask: usize, out: &mut Vec<(usize, f32)>) {
    if left == 0 {
        out.push((mask, 0.));
        return;
    }
    // For k copies of any face always take its first k physical indices.
    // Copies separated by another face must also obey this convention.
    let mut seen = 1u64 << JOKER;
    for (i, &f) in rack[..start].iter().enumerate() {
        if mask & (1 << i) == 0 {
            seen |= 1 << f;
        }
    }
    for i in start..=rack.len() - left {
        let bit = 1u64 << rack[i];
        if seen & bit == 0 {
            seen |= bit;
            packets(rack, i + 1, left - 1, mask | 1 << i, out)
        }
    }
}

pub fn indices(mut bits: usize) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if bits == 0 {
            return None;
        }
        let i = bits.trailing_zeros();
        bits &= bits - 1;
        Some(i as usize)
    })
}
impl Any4 {
    pub(super) fn packet(&self, g: &Game, seat: usize, b: &Bot, n: usize) -> Vec<usize> {
        if n == 0 {
            return vec![];
        }
        let (mut best, mut chosen) = (f32::NEG_INFINITY, 0);
        for (mask, score) in self.packets(g, seat, b, n) {
            if score > best {
                best = score;
                chosen = mask
            }
        }
        indices(chosen).collect()
    }

    /// Every group of n tiles that can go, as a mask over the rack, with its score.
    pub fn packets(&self, g: &Game, seat: usize, b: &Bot, n: usize) -> Vec<(usize, f32)> {
        let ctx = Context::new(b.layout, g.stage);
        let mut options = Vec::with_capacity(364);
        packets(b.rack, 0, n, 0, &mut options);
        let mut position = [0usize; FACES];
        for (i, &f) in b.rack.iter().enumerate() {
            position[f as usize] |= 1 << i;
        }
        let mut memo = vec![(0usize, 0f32); 1 << b.rack.len()];
        let mut ticket = 0usize;
        let mut common = [[0f32; FACES]; FACES];
        for (l, ways) in b.layout.lines.iter().enumerate() {
            for p in ways {
                let mut mask = 0;
                for s in &p.slots {
                    let f = s.face as usize;
                    mask |= position[f];
                    if position[f] == 0 {
                        continue;
                    }
                    for t in &p.slots {
                        common[f][t.face as usize] += 1.;
                    }
                }
                if mask == 0 {
                    continue;
                }
                ticket += 1;
                for (pick, score) in &mut options {
                    let sub = *pick & mask;
                    if memo[sub].0 != ticket {
                        let mut kept = b.held;
                        for i in indices(sub) {
                            kept[b.rack[i] as usize] -= 1;
                        }
                        let features = ctx.features(p, &b.card.lines[l], &kept);
                        let q = sigmoid(logit(&self.weights, &features));
                        let value = match self.profile {
                            Profile::Focused => q * q.sqrt(),
                            Profile::Broad => q.sqrt(),
                            _ => q,
                        };
                        memo[sub] = (ticket, value);
                    }
                    *score += memo[sub].1;
                }
            }
        }
        let mut cost = [0f32; FACES];
        if matches!(self.profile, Profile::Hybrid | Profile::Broad) {
            let policy = self.base.scores(g, seat, b);
            let best = policy
                .iter()
                .filter(|(f, _)| *f != JOKER)
                .map(|p| p.1)
                .fold(f32::MIN, f32::max);
            for (f, s) in policy {
                cost[f] = (best - s).clamp(0., 20.);
            }
        }
        // Combine the learned value with a soft cost for helping the recipient.
        let (feed, prior) = match self.profile {
            Profile::Value => (0.04, 0.),
            Profile::Focused => (0.09, 0.),
            Profile::Hybrid => (0.06, 0.041),
            Profile::Broad => (0.035, 0.015),
        };
        for (mask, value) in &mut options {
            let mut score = value.max(1.0e-12).ln();
            for i in indices(*mask) {
                let f = b.rack[i] as usize;
                score -= feed * ctx.demand[f] + prior * cost[f];
                for j in indices(*mask & ((1 << i) - 1)) {
                    let t = b.rack[j] as usize;
                    if f == t {
                        score -= feed * 1.5
                    } else {
                        score -= feed * (common[f][t] * 8. / ctx.ways).min(1.);
                    }
                }
            }
            *value = score;
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_distinct_packets_are_present_once_and_jokers_stay() {
        let mut all = vec![];
        packets(&[1, 2, 2, 3, 35, 1], 0, 3, 0, &mut all);
        let rack = [1, 2, 2, 3, 35, 1];
        let mut tiles: Vec<Vec<u8>> = all
            .into_iter()
            .map(|(m, _)| {
                let mut v: Vec<_> = indices(m).map(|i| rack[i]).collect();
                v.sort_unstable();
                v
            })
            .collect();
        tiles.sort_unstable();
        assert_eq!(
            tiles,
            vec![
                vec![1, 1, 2],
                vec![1, 1, 3],
                vec![1, 2, 2],
                vec![1, 2, 3],
                vec![2, 2, 3]
            ]
        );
        let mut full = vec![];
        packets(&(0..14).collect::<Vec<u8>>(), 0, 3, 0, &mut full);
        assert_eq!(full.len(), 364);
    }
}
