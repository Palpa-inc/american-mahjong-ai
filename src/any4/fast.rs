//! any4's Charleston passes over and over on one closed card, the same tiles as `packet`, about ten times as fast.
//!
//! A way's chance is 1 / (1 + e^-x), and x is a sum over its tiles plus a part that hangs only on how many tiles and naturals are
//! missing. So e^-x is a product of numbers made once. And a way only sees the tiles it needs: what passing a and b does to it
//! beyond a alone and b alone is kept once for a, b, and every group of tiles adds up its parts.
//! The sums are rounded in another order, so groups too close to call are scored again as `packets` does.
use super::{features::*, packet::indices, Any4, Profile};
use crate::card::*;

const SIDE: usize = 16;
/// Scores are logarithms; the two ways to add differ by less than a hundredth of this (see the test).
const CLOSE: f64 = 1e-4;

#[derive(Clone, Copy, Default)]
struct Part { face: u8, total: i8, at: [f64; 15], left: [u8; 15] }
struct Way { line: usize, from: usize, to: usize, points: f64, forced: f32 }

/// What does not change while the card, the jokers of no rack and the step of the Charleston stay the same.
pub struct Table<'a> {
    any4: &'a Any4, card: &'a Card, ctx: Context,
    ways: Vec<Way>, parts: Vec<Part>,
    /// e^-x of what hangs on the missing tiles, for every count of jokers, open and concealed.
    tail: Vec<[[f64; SIDE * SIDE]; 2]>,
    common: Vec<[f32; FACES]>,
    /// What a tile costs, two different ones together, and two of a kind, as factors.
    cost: [f64; FACES], both: Vec<[f64; FACES]>, twins: f64,
}

impl<'a> Table<'a> {
    pub fn new(any4: &'a Any4, card: &'a Card, stage: u8) -> Table<'a> {
        assert!(any4.profile == Profile::Value, "only the profile any5 plays with");
        let ctx = Context::new(&card.closed, stage);
        let w: Vec<f64> = any4.weights[1..=PASS].iter().map(|&x| x as f64).collect();
        let (mut ways, mut parts, mut common) = (vec![], vec![], vec![[0f32; FACES]; FACES]);
        for (line, all) in card.closed.lines.iter().enumerate() {
            for p in all {
                let from = parts.len();
                for s in &p.slots {
                    for t in &p.slots { common[s.face as usize][t.face as usize] += 1. }
                    let f = s.face as usize;
                    let mut part = Part { face: s.face, total: s.total, ..Default::default() };
                    for got in 0..=s.total.min(14) {
                        let (need, exact) = (s.total - got, (s.natural - got).max(0));
                        let demand = ctx.demand[f] as f64;
                        let mut x = 0.;
                        if got >= 2 { x += w[0] }
                        if got >= 3 { x += w[1] }
                        if need == 0 { x += w[2] }
                        if s.natural > 0 && need > 0 { x += w[3] }
                        if s.natural == 2 && got == 1 { x += w[4] }
                        if s.total >= 3 { x += w[5 + need.min(4) as usize] }
                        if s.total == 3 { x += w[10] }
                        x += w[11] * demand * need as f64 / 6. + w[12] * demand * got as f64 / 4.;
                        if f == FLOWER { x += w[13] * need as f64 + w[14] * got as f64 + w[15] * exact as f64 }
                        if f >= 27 && f != FLOWER { x += w[16] * need as f64 / 3. }
                        x += w[23] * got as f64 / 4.;
                        if got > 0 { x += w[24] / 3. }
                        part.at[got as usize] = (-x).exp();
                        part.left[got as usize] = need as u8 * SIDE as u8 + exact as u8;
                    }
                    parts.push(part);
                }
                let forced = p.slots.iter().map(|s| (s.total - stock()[s.face as usize]).max(0) as f32).sum::<f32>();
                let l = &card.lines[line];
                let x = any4.weights[0] as f64 + w[21] * forced as f64 + w[25] * l.concealed as u8 as f64 + w[27] * (l.points as f64 - 25.) / 20.
                    + w[28] * (ctx.ways.ln() as f64 - 5.) + w[29] * ctx.late as f64 + w[31] * ctx.wild as f64;
                ways.push(Way { line, from, to: parts.len(), points: (-x).exp(), forced });
            }
        }
        let late = ctx.late as f64;
        let tail = (0..9).map(|j| std::array::from_fn(|c| std::array::from_fn(|i| {
            let (missing, natural, j, c) = ((i / SIDE) as f64, (i % SIDE) as f64, j as f64, c as f64);
            let d = (missing - j).max(natural);
            let close = (8. - d) / 3.;
            (-(w[17] * close + w[18] * close * close + w[19] * j / 2. + w[20] * natural / 3. + w[26] * c * close + w[30] * late * close
                + w[32] * (j - natural).max(0.) / 2. + if d <= 4. { w[33] } else { 0. }
                + w[34] * (j.min(missing - natural) - j) / 2. + w[35] * natural * close / 3.)).exp()
        }))).collect();
        let cost = std::array::from_fn(|f| (-0.04 * ctx.demand[f] as f64).exp());
        let both = common.iter().map(|x| x.map(|n| (-0.04 * (n as f64 * 8. / ctx.ways as f64).min(1.)).exp())).collect();
        Table { cost, both, twins: (-0.06f64).exp(), any4, card, ctx, ways, parts, tail, common }
    }

    /// The same indices as `packet`, for a seat with nothing exposed.
    pub fn pass(&self, rack: &[u8], n: usize) -> Vec<usize> {
        if n == 0 { return vec![] }
        let options = self.scores(rack, n);
        let top = options.iter().map(|o| o.1).fold(f64::NEG_INFINITY, f64::max);
        let mut near: Vec<usize> = options.iter().filter(|o| o.1 > top * (1. - CLOSE)).map(|o| o.0).collect();
        if let [one] = near[..] { return indices(one).collect() }
        near.sort_unstable_by_key(|&o| order(o));
        let (mut best, mut chosen) = (f32::NEG_INFINITY, 0);
        for mask in near {
            let score = self.exact(rack, mask);
            if score > best { best = score; chosen = mask }
        }
        indices(chosen).collect()
    }

    /// Every group of n tiles that can go with e to its score.
    fn scores(&self, rack: &[u8], n: usize) -> Vec<(usize, f64)> {
        let held = crate::bot::count(rack);
        // The distinct tiles of the rack, and where their copies lie.
        let (mut kinds, mut place, mut number) = ([0u8; 14], [[0usize; 3]; 14], [usize::MAX; FACES]);
        let mut u = 0;
        for (i, &f) in rack.iter().enumerate().filter(|x| *x.1 as usize != JOKER) {
            let f = f as usize;
            if number[f] == usize::MAX { number[f] = u; kinds[u] = f as u8; u += 1 }
            let p = &mut place[number[f]];
            if let Some(free) = p.iter_mut().find(|x| **x == 0) { *free = 1 << i }
        }
        // one[t][k]: k + 1 copies of t go. two[t][k][v]: and one of v. three: one each, t < v < w.
        let (mut none, mut one, mut two, mut three) = (0f64, [[0f64; 3]; 14], [[[0f64; 14]; 2]; 14], [[[0f64; 14]; 14]; 14]);
        let j = held[JOKER] as usize;
        let w = &self.any4.weights;
        let excess: [f64; 15] = std::array::from_fn(|f| (-(w[1 + 22] as f64) * (f as f64 - j as f64).max(0.)).exp());
        // Used again for every way. seen: a tile, how many there are, what k + 1 of them change.
        let (mut x, mut alone, mut pair) = ([0f64; 512], [[0f64; 3]; 14], [[0f64; 14]; 14]);
        let mut seen = [(0usize, 0usize, [(1f64, 0u8); 3]); 14];
        for way in &self.ways {
            let tail = &self.tail[j][self.card.lines[way.line].concealed as usize];
            let (mut base, mut left) = (way.points * excess[way.forced as usize], 0u8);
            let mut m = 0;
            for p in &self.parts[way.from..way.to] {
                let f = p.face as usize;
                let got = held[f].min(p.total) as usize;
                base *= p.at[got];
                left += p.left[got];
                if got == 0 { continue }
                let change = std::array::from_fn(|k| {
                    let now = (held[f] - 1 - k as i8).clamp(0, p.total) as usize;
                    (p.at[now] / p.at[got], p.left[now] - p.left[got])
                });
                seen[m] = (number[f], held[f] as usize, change);
                m += 1;
            }
            if m == 0 { continue }       // as `packets` does
            // The chance for every group that matters to this way: first all of e^-x, then the divisions together, then the sums.
            let mut at = 0;
            let mut put = |by: f64, more: u8| { x[at & 511] = base * by * tail[(left + more) as usize]; at += 1 };
            put(1., 0);
            for (_, copies, c) in &seen[..m] { for k in 0..n.min(*copies) { put(c[k].0, c[k].1) } }
            if n > 1 { for a in 0..m {
                let (_, many, x) = &seen[a];
                for b in 0..a {
                    let (_, also, y) = &seen[b];
                    let (by, more) = (x[0].0 * y[0].0, x[0].1 + y[0].1);
                    put(by, more);
                    if n == 3 {
                        if *many > 1 { put(x[1].0 * y[0].0, x[1].1 + y[0].1) }
                        if *also > 1 { put(x[0].0 * y[1].0, x[0].1 + y[1].1) }
                        for (_, _, r) in &seen[..b] { put(by * r[0].0, more + r[0].1) }
                    }
                }
            } }
            assert!(at <= 512);
            for v in &mut x[..(at + 3) / 4 * 4] { *v = 1. / (1. + *v) }
            let mut at = 0;
            let mut next = || { at += 1; x[(at - 1) & 511] };
            let q = next();
            none += q;
            for (a, (t, copies, _)) in seen[..m].iter().enumerate() { for k in 0..n.min(*copies) {
                alone[a][k] = next() - q;
                one[*t][k] += alone[a][k];
            } }
            if n < 2 { continue }
            for a in 0..m {
                let (t, many, _) = seen[a];
                for b in 0..a {
                    let (v, also, _) = seen[b];
                    let z = next() - q - alone[a][0] - alone[b][0];
                    pair[a][b] = z;
                    two[t][0][v] += z;
                    two[v][0][t] += z;
                    if n == 3 {
                        if many > 1 { two[t][1][v] += next() - q - alone[a][1] - alone[b][0] }
                        if also > 1 { two[v][1][t] += next() - q - alone[a][0] - alone[b][1] }
                        for c in 0..b {
                            let s = seen[c].0;
                            let (low, high) = (t.min(v), t.max(v));
                            let o = if s < low { [s, low, high] } else if s < high { [low, s, high] } else { [low, high, s] };
                            three[o[0]][o[1]][o[2]] += next() - q - alone[a][0] - alone[b][0] - alone[c][0] - z - pair[a][c] - pair[b][c];
                        }
                    }
                }
            }
        }
        // The soft cost for what the group gives away.
        let cost: [f64; 14] = std::array::from_fn(|t| if t < u { self.cost[kinds[t] as usize] } else { 1. });
        let both = |t: usize, v: usize| self.both[kinds[t] as usize][kinds[v] as usize];
        let twins = self.twins;
        let mut out = Vec::with_capacity(364);
        let mut put = |mask: usize, value: f64, cost: f64| out.push((mask, value.max(1e-12) * cost));
        let has = |t: usize, k: usize| place[t][k] != 0;
        for t in 0..u {
            match n {
                1 => put(place[t][0], none + one[t][0], cost[t]),
                2 => {
                    if has(t, 1) { put(place[t][0] | place[t][1], none + one[t][1], cost[t] * cost[t] * twins) }
                    for v in t + 1..u { put(place[t][0] | place[v][0], none + one[t][0] + one[v][0] + two[t][0][v], cost[t] * cost[v] * both(t, v)) }
                }
                _ => {
                    if has(t, 2) { put(place[t][0] | place[t][1] | place[t][2], none + one[t][2], (cost[t] * twins).powi(3)) }
                    if has(t, 1) { for v in (0..u).filter(|&v| v != t) {
                        put(place[t][0] | place[t][1] | place[v][0], none + one[t][1] + one[v][0] + two[t][1][v], cost[t] * cost[t] * cost[v] * twins * both(t, v) * both(t, v))
                    } }
                    for v in t + 1..u {
                        let (x, y) = (none + one[t][0] + one[v][0] + two[t][0][v], cost[t] * cost[v] * both(t, v));
                        for s in v + 1..u {
                            put(place[t][0] | place[v][0] | place[s][0], x + one[s][0] + two[t][0][s] + two[v][0][s] + three[t][v][s], y * cost[s] * both(t, s) * both(v, s))
                        }
                    }
                }
            }
        }
        out
    }

    /// The score of one group, step by step as in `packets`.
    fn exact(&self, rack: &[u8], mask: usize) -> f32 {
        let mut kept = crate::bot::count(rack);
        let held = kept;
        for i in indices(mask) { kept[rack[i] as usize] -= 1 }
        let mut value = 0f32;
        for (l, ways) in self.card.closed.lines.iter().enumerate() {
            for p in ways.iter().filter(|p| p.slots.iter().any(|s| held[s.face as usize] > 0)) {
                value += sigmoid(logit(&self.any4.weights, &self.ctx.features(p, &self.card.lines[l], &kept)));
            }
        }
        let feed = 0.04;
        let mut score = value.max(1.0e-12).ln();
        for i in indices(mask) {
            let f = rack[i] as usize;
            score -= feed * self.ctx.demand[f];
            for j in indices(mask & ((1 << i) - 1)) {
                let t = rack[j] as usize;
                score -= if f == t { feed * 1.5 } else { feed * (self.common[f][t] * 8. / self.ctx.ways).min(1.) };
            }
        }
        score
    }
}
/// `packets` goes through the groups with the lowest places first.
fn order(mask: usize) -> [usize; 3] { let mut i = indices(mask); std::array::from_fn(|_| i.next().unwrap_or(0)) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{any5::Any5, game::*};
    use std::sync::Arc;

    #[test]
    fn the_same_groups_with_the_same_scores() {
        let any4 = Any4::with_policy(Any5::policy());
        let card = Arc::new(Card::new(&PAI_CLASSIC));
        let (mut most, mut ties, mut all) = (0f64, 0, 0);
        for stage in [0u8, 1, 2, 4, 5, 6, 7] {
            let table = Table::new(&any4, &card, stage);
            for seed in 0..60 {
                let mut g = Game::deal(&card, 600 + seed);
                g.stage = stage;
                for seat in 0..4 { for n in 1..4 {
                    let bot = g.bot(seat, None, any4.tuning());
                    let (slow, mut fast) = (any4.packets(&g, seat, &bot, n), table.scores(bot.rack, n));
                    fast.sort_unstable_by_key(|o| order(o.0));
                    for o in &mut fast { o.1 = o.1.ln() }
                    assert_eq!(slow.iter().map(|o| o.0).collect::<Vec<_>>(), fast.iter().map(|o| o.0).collect::<Vec<_>>());
                    for (a, b) in slow.iter().zip(&fast) {
                        most = most.max((a.1 as f64 - b.1).abs());
                        if (a.0 * 7 + seed as usize) % 50 == 0 { assert_eq!(a.1.to_bits(), table.exact(bot.rack, a.0).to_bits()) }
                    }
                    assert_eq!(any4.pass(&g, seat, &bot, n), table.pass(bot.rack, n));
                    let top = fast.iter().map(|o| o.1).fold(f64::MIN, f64::max);
                    ties += (fast.iter().filter(|o| o.1 > top - CLOSE).count() > 1) as u8 as usize;
                    all += 1;
                } }
            }
        }
        println!("largest difference {most:.2e}; {ties} of {all} too close to call");
        assert!(most < CLOSE / 10.);
    }
}
