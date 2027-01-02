//! A player that needs no rule: one network looks at the tiles, the table and the 127 ways to fill the
//! card, and scores every face as a discard. A second one of the same shape answers calls: pass, or
//! expose three, four or five. Trained by self-play on made-up cards.
//!
//! Tiles and card ways exchange what they know: tile -> way -> tile, over the tiles each way needs.
use crate::bot::*;
use crate::card::*;
use crate::game::*;

/// Numbers per face, per way, and about the whole table.
pub const TILE: usize = 36;
pub const WAY: usize = 12;
pub const TABLE: usize = 10;

pub struct View { pub tile: Vec<f32>, pub way: Vec<f32>, pub table: Vec<f32>, pub have: Counts, pub held: Counts }

fn fits(card: &Card, line: usize, p: &Assignment, open: &[Exposure]) -> bool {
    if open.is_empty() { return true }
    if card.lines[line].concealed { return false }
    // Only repeated groups need a multiplicity check. Never allocate a
    // copy of every assignment's groups for each opponent.
    open.iter().enumerate().all(|(i, e)| {
        let group = (e.face, e.kind);
        let copies = open[..i].iter().filter(|x| (x.face, x.kind) == group).count();
        p.groups.iter().filter(|&&g| g == group).nth(copies).is_some()
    })
}

// One offered tile can cover at most one missing natural and reduce
// the total shortfall by one. Each face occurs in exactly one slot.
fn can_supply(p: &Assignment, spare: &Counts, held: &Counts, may_offer: bool) -> bool {
    let mut missing = 0i32;
    let mut needs_natural = false;
    let mut can_help = false;
    for s in &p.slots {
        let f = s.face as usize;
        let have = spare[f];
        if s.natural > have {
            if !may_offer || needs_natural || held[f] == 0 || s.natural > have+1 { return false }
            needs_natural = true;
        }
        if s.total > have {
            missing += (s.total-have) as i32;
            can_help |= held[f] > 0;
        }
    }
    missing <= spare[JOKER] as i32 + i32::from(may_offer && can_help)
}

/// The ways of the card in a fixed order, with their line.
pub fn ways(card: &Card) -> Vec<(usize, &Assignment)> {
    card.closed.lines.iter().enumerate().flat_map(|(l, ps)| ps.iter().map(move |p| (l, p))).collect()
}

/// `offered`: the discard the seat may call.
pub fn view(g: &Game, seat: usize, bot: &Bot, offered: Option<usize>) -> View {
    let mut tile = vec![0.0; FACES * TILE];
    let mut have = bot.held;                       // held and exposed
    let mut unseen = [0i8; FACES];
    for f in 0..FACES {
        let x = &mut tile[f * TILE..][..TILE];
        unseen[f] = bot.supply[f] - bot.held[f];
        x[0] = bot.held[f] as f32 / 4.0;
        for k in 0..4 { x[1 + k] = (bot.held[f] > k as i8) as i32 as f32 }
        x[5] = unseen[f] as f32 / 4.0;
        match f { 0..=26 => x[21 + f % 9] = 1.0, 27 | 29 => x[30] = 1.0, 28 | 30 => x[31] = 1.0, 31..=33 => x[32] = 1.0, FLOWER => x[33] = 1.0, _ => x[34] = 1.0 }
    }
    if let Some(f) = offered { tile[f * TILE + 35] = 1.0 }
    for r in 1..4 {
        let o = (seat + r) % 4;
        let at = 6 + (r - 1) * 4;
        for e in &g.exposures[o] {
            tile[e.face as usize * TILE + at] = e.kind as f32 / 4.0;
            tile[e.face as usize * TILE + at + 1] = e.jokers as f32 / 2.0;
        }
        for (own, &(_, f)) in g.discards.iter().rev().filter(|d| d.0 as usize == o).enumerate() {
            let x = &mut tile[f as usize * TILE..][..TILE];
            x[at + 2] += 0.5;
            if x[at + 3] == 0.0 { x[at + 3] = 1.0 / (1.0 + own as f32) }
        }
    }
    for (age, &(s, f)) in g.discards.iter().rev().enumerate() {
        let x = &mut tile[f as usize * TILE..][..TILE];
        if x[18] == 0.0 { x[18] = 1.0 / (1.0 + age as f32 / 3.0) }
        if s as usize == seat { x[20] += 0.5 }
    }
    for e in &g.exposures[seat] {
        tile[e.face as usize * TILE + 19] = e.kind as f32 / 4.0;
        have[e.face as usize] += e.kind as i8;
    }
    let jokers = bot.held[JOKER] as i32;
    let count: usize = bot.card.closed.lines.iter().map(Vec::len).sum();
    // Opponents with no exposure have the same unseen pool. These counts
    // do not depend on the assignment currently being evaluated.
    let mut spare = [unseen; 3];
    for r in 1..4 {
        for e in &g.exposures[(seat+r)%4] { spare[r-1][e.face as usize] += e.kind as i8 }
    }
    let mut way = vec![0.0; count * WAY];
    let mut near = 99;
    let mut distance = vec![0; count];
    let all = bot.card.closed.lines.iter().enumerate().flat_map(|(l, ps)| ps.iter().map(move |p| (l, p)));
    for (n, (l, p)) in all.enumerate() {
        let x = &mut way[n * WAY..][..WAY];
        let (mut natural, mut total, mut short, mut wild) = (0, 0, 0, 0);
        let mut live = 1.0f32;
        for s in &p.slots {
            let f = s.face as usize;
            let (a, b) = ((s.natural - have[f]).max(0) as i32, (s.total - have[f]).max(0) as i32);
            natural += a;
            total += b;
            short += (a - unseen[f] as i32).max(0);
            wild += (b - unseen[f] as i32).max(0);
            if a > 0 { live *= unseen[f].max(0) as f32 / 4.0 }
        }
        let d = natural.max(total - jokers);
        let mine = fits(bot.card, l, p, &g.exposures[seat]) && short == 0 && wild <= jokers + unseen[JOKER] as i32;
        distance[n] = if mine { d } else { 99 };
        near = near.min(distance[n]);
        x[0] = natural as f32 / 7.0;
        x[1] = d as f32 / 7.0;
        x[2] = mine as i32 as f32;
        x[4] = live;
        x[5] = bot.card.lines[l].points as f32 / 50.0;
        x[6] = bot.card.lines[l].concealed as i32 as f32;
        let mut closed = None;
        for r in 1..4 {
            let open = &g.exposures[(seat + r) % 4];
            let possible = || can_supply(p, &spare[r-1], &bot.held, bot.t.reach && offered.is_none());
            let can = if open.is_empty() { *closed.get_or_insert_with(possible) }
                      else { fits(bot.card, l, p, open) && possible() };
            x[6 + r] = can as i32 as f32;
        }
        x[10] = bot.card.lines[l].has_set as i32 as f32;
        x[11] = (total - natural) as f32 / 7.0;
    }
    for (n, &d) in distance.iter().enumerate() { if d < 99 { way[n * WAY + 3] = 0.5f32.powi(d - near) } }
    let mut table = vec![0.0; TABLE];
    table[0] = g.wall.len() as f32 / 99.0;
    table[1] = jokers as f32 / 4.0;
    table[2] = unseen[JOKER] as f32 / 8.0;
    for r in 0..4 { table[3 + r] = g.exposures[(seat + r) % 4].len() as f32 / 3.0 }
    table[7] = near.min(14) as f32 / 7.0;
    table[8] = (seat == 0) as i32 as f32;
    table[9] = 1.0;
    View { tile, way, table, have, held: bot.held }
}

/// The numbers of a hidden layer. Their count is known to the compiler, so that it can keep them in registers.
type Wide<const D: usize> = [f32; D];

#[derive(Clone)]
struct Dense { inputs: usize, outputs: usize, weights: Vec<f32>, bias: Vec<f32> }
impl Dense {
    /// The inputs are given in parts, one after the other.
    fn wide<const D: usize>(&self, parts: &[&[f32]]) -> Wide<D> {
        let mut z: Wide<D> = self.bias[..].try_into().unwrap();
        let mut at = 0;
        for x in parts { add(&mut z, x, &self.weights[at * D..]); at += x.len() }
        assert!(at == self.inputs);
        z
    }
    fn small<const D: usize>(&self, x: &Wide<D>) -> Vec<f32> {
        (0..self.outputs).map(|o| self.bias[o] + x.iter().enumerate().map(|(i, v)| v * self.weights[i * self.outputs + o]).sum::<f32>()).collect()
    }
}
fn add<const D: usize>(z: &mut Wide<D>, x: &[f32], weights: &[f32]) {
    add_columns::<D, D>(z, x, weights, 0)
}

/// Rows of zero activations are left out and the others added four at a time, in their order, so that the sums stay in
/// registers. A subrange of the output columns can be evaluated without repacking the matrix.
fn add_columns<const STRIDE: usize, const D: usize>(
    z: &mut Wide<D>, x: &[f32], weights: &[f32], start: usize,
) {
    debug_assert!(start + D <= STRIDE);
    let rows = &weights[..x.len() * STRIDE];
    let row = |i: usize| -> &Wide<D> { rows[i * STRIDE + start..][..D].try_into().unwrap() };
    for (block, group) in x.chunks(128).enumerate() {
        let (mut at, mut n) = ([0u8; 128], 0);
        for (i, &v) in group.iter().enumerate() { at[n & 127] = i as u8; n += (v != 0.0) as usize }
        let mut four = at[..n].chunks_exact(4);
        for c in &mut four {
            let [i, j, k, l] = [c[0] as usize, c[1] as usize, c[2] as usize, c[3] as usize];
            let (a, b, c, d) = (row(block * 128 + i), row(block * 128 + j), row(block * 128 + k), row(block * 128 + l));
            let (i, j, k, l) = (group[i], group[j], group[k], group[l]);
            for m in 0..D { z[m] = z[m] + i * a[m] + j * b[m] + k * c[m] + l * d[m] }
        }
        for &i in four.remainder() {
            let (v, r) = (group[i as usize], row(block * 128 + i as usize));
            for m in 0..D { z[m] += v * r[m] }
        }
    }
}

// A zero gate erases that half of the assignment embedding. Run
// the same ordered sum only for the half that can reach an output.
fn pooled<const D: usize, const HALF: usize>(layer: &Dense, input: &Wide<D>, mine: f32, theirs: f32) -> Wide<D> {
    debug_assert_eq!(D, 2 * HALF);
    if mine != 0. && theirs != 0. {
        let mut z = relu(layer.wide::<D>(&[input]));
        for k in 0..D { z[k] *= if k < HALF { mine } else { theirs } }
        return z
    }
    let start = if mine == 0. { HALF } else { 0 };
    let gate = if mine == 0. { theirs } else { mine };
    let mut sum: Wide<HALF> = layer.bias[start..start + HALF].try_into().unwrap();
    add_columns::<D, HALF>(&mut sum, input, &layer.weights, start);
    let mut z = [0.; D];
    for k in 0..HALF { z[start + k] = sum[k].max(0.) * gate }
    z
}

fn more<const D: usize>(z: &mut Wide<D>, by: f32, x: &Wide<D>) { for k in 0..D { z[k] += by * x[k] } }
fn relu<const D: usize>(mut z: Wide<D>) -> Wide<D> { for v in &mut z { *v = v.max(0.0) } z }

#[derive(Clone)]
pub struct Student { layers: Vec<Dense> }

impl Student {
    pub fn load(path: &str) -> Student {
        Self::read(&std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}")))
    }
    pub fn read(raw: &[u8]) -> Student {
        let v: Vec<f32> = raw.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let (mut at, mut layers) = (1, vec![]);
        for _ in 0..v[0] as usize {
            let (i, o) = (v[at] as usize, v[at + 1] as usize);
            at += 2;
            layers.push(Dense { inputs: i, outputs: o, weights: v[at..at + i * o].to_vec(), bias: v[at + i * o..at + i * o + o].to_vec() });
            at += i * o + o;
        }
        assert!(layers.len() == 7 && layers[0].inputs == TILE + TABLE, "another kind of network");
        assert!([64, 96, 128].contains(&layers[0].outputs), "not 64, 96 or 128 wide");
        Student { layers }
    }

    /// The same sums, at the faces asked for.
    fn outputs(&self, card: &Card, v: &View, faces: impl Iterator<Item = usize> + Clone) -> Vec<Vec<f32>> {
        match self.layers[0].outputs {
            64 => self.run::<64, 32>(card, v, faces),
            96 => self.run::<96, 48>(card, v, faces),
            _ => self.run::<128, 64>(card, v, faces),
        }
    }
    fn run<const D: usize, const HALF: usize>(&self, card: &Card, v: &View, faces: impl Iterator<Item = usize> + Clone) -> Vec<Vec<f32>> {
        let [_, _, _, mix, mix2, out, _] = &self.layers[..] else { unreachable!() };
        self.encode::<D, HALF>(card, v, faces, |parts| {
            let mut y: Wide<D> = relu(mix.wide(parts));
            let z: Wide<D> = relu(mix2.wide(&[&y]));
            more(&mut y, 1.0, &z);
            out.small(&y)
        })
    }

    /// Inputs to the three trainable action layers, in the exact inference order.
    pub fn head_inputs(&self, card: &Card, v: &View, faces: &[usize]) -> Vec<Vec<f32>> {
        assert_eq!(self.layers[0].outputs, 96);
        self.encode::<96, 48>(card, v, faces.iter().copied(), |parts| parts.concat())
    }

    fn encode<const D: usize, const HALF: usize>(&self, card: &Card, v: &View, faces: impl Iterator<Item = usize> + Clone,
                                                 project: impl Fn(&[&[f32]]) -> Vec<f32>) -> Vec<Vec<f32>> {
        // An assignment contributes to the shared pool even when none
        // of its faces will be scored. Tile-local sums, however, are read
        // only for the requested discards (or the single offered face).
        let wanted_mask = faces.clone().fold(0u64, |mask, f| mask | (1u64 << f));
        let [tile, way, way2, _, _, _, whole] = &self.layers[..] else { unreachable!() };
        // A numeral's three suits share its encoding. Check the entire
        // input row before sharing either of its hidden projections.
        let mut source: [usize; FACES] = std::array::from_fn(|f| f);
        let input = |f: usize| &v.tile[f * TILE..][..TILE];
        let mut h = [[0.0; D]; FACES];
        for f in 0..FACES {
            // Same-rank numerals, matching wind encodings, or dragons.
            let prior = match f {
                9..=26 => 9, 29 | 30 => 2, 32 | 33 => 1, _ => 0,
            };
            if prior != 0 && input(f) == input(f - prior) {
                source[f] = source[f - prior];
            } else if (18..=26).contains(&f) && input(f) == input(f - 18) {
                source[f] = f - 18;
            } else {
                h[f] = relu(tile.wide(&[input(f), &v.table]));
            }
        }
        let mut sum = [0.0; D];
        for &f in &source { more(&mut sum, 1.0 / FACES as f32, &h[f]) }
        // A way's first layer adds up its tiles, so each tile goes through that part of it only once.
        let part = |x: &Wide<D>, from: usize| { let mut z = [0.0; D]; add(&mut z, x, &way.weights[from * D..]); z };
        // Late in a hand only a few assignments can contribute to the pool.
        // Compute each tile projection on first use, once per decision.
        let mut through = [[[0.; D]; 2]; FACES];
        let mut ready = [0u64; 2];
        let (mut need, mut lack) = ([[0.0; D]; FACES], [[0.0; D]; FACES]);
        let mut pool = [0.0; D];
        for (n, p) in card.closed.lines.iter().flatten().enumerate() {
            let x = &v.way[n * WAY..][..WAY];
            if x[3] == 0.0 && x[7] + x[8] + x[9] == 0.0 { continue }
            let mut z: Wide<D> = way.bias[..].try_into().unwrap();
            add(&mut z, x, &way.weights);
            let share = |s: &Slot| (s.total as f32 / 4.0, (s.total - v.have[s.face as usize]).max(0) as f32 / 2.0);
            for s in &p.slots {
                let (t, m) = share(s);
                let f = source[s.face as usize];
                let bit = 1u64 << f;
                if ready[0] & bit == 0 {
                    through[f][0] = part(&h[f], WAY);
                    ready[0] |= bit;
                }
                more(&mut z, t, &through[f][0]);
                if m > 0.0 {
                    if ready[1] & bit == 0 {
                        through[f][1] = part(&h[f], WAY + D);
                        ready[1] |= bit;
                    }
                    more(&mut z, m, &through[f][1])
                }
            }
            // Half of the numbers speak for the seat's own near ways, half for what opponents may hold.
            let theirs = (x[7] + x[8] + x[9]) / 16.0;
            let z = pooled::<D, HALF>(way2, &relu(z), x[3], theirs);
            more(&mut pool, 1.0, &z);
            for s in &p.slots {
                if wanted_mask & (1u64 << s.face) == 0 { continue }
                let (t, m) = share(s);
                more(&mut need[s.face as usize], t, &z);
                if m > 0.0 { more(&mut lack[s.face as usize], m, &z) }
            }
        }
        let g: Wide<D> = relu(whole.wide(&[&sum, &pool, &v.table]));
        faces.map(|f| project(&[&h[source[f]], &need[f], &lack[f], &g])).collect()
    }

    /// The mean over all faces of the first number: one value for the whole hand, for any7's critic.
    pub fn mean(&self, card: &Card, v: &View) -> f32 { self.outputs(card, v, 0..FACES).iter().map(|x| x[0]).sum::<f32>() / FACES as f32 }
    /// Every face that can go, with its score.
    pub fn discards(&self, card: &Card, v: &View) -> Vec<(usize, f32)> {
        let held: Vec<usize> = (0..FACES).filter(|&f| v.held[f] > 0).collect();
        let s = self.outputs(card, v, held.iter().copied());
        held.into_iter().zip(s).map(|(f, o)| (f, o[0])).collect()
    }
    /// Passing first, then every legal call, with their scores.
    pub fn answers(&self, bot: &Bot, v: &View, face: usize) -> Vec<(Option<Claim>, f32)> {
        self.score_claims(bot.card, v, face, bot.exposures(face))
    }

    /// Score legal claims already enumerated by the caller.
    pub fn score_claims(&self, card: &Card, v: &View, face: usize, options: Vec<(Claim, i32)>) -> Vec<(Option<Claim>, f32)> {
        let s = &self.outputs(card, v, std::iter::once(face))[0];
        std::iter::once(None).chain(options.into_iter().map(|c| Some(c.0))).map(|c| (c, s[answer(c)])).collect()
    }

    pub fn discard(&self, g: &Game, bot: &Bot) -> usize {
        let best = top(&self.discards(bot.card, &view(g, g.turn, bot, None)));
        bot.rack.iter().position(|&t| t as usize == best).unwrap()
    }

    /// Not asked when the tile wins.
    pub fn claim(&self, g: &Game, seat: usize, bot: &Bot, face: usize) -> Option<Claim> {
        let options = bot.exposures(face);
        if options.is_empty() { return None }
        top(&self.score_claims(bot.card, &view(g, seat, bot, Some(face)), face, options))
    }
}

/// The option with the best score, the first of equal ones.
pub fn top<T: Copy>(options: &[(T, f32)]) -> T { options.iter().rev().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0 }

/// 0 to pass, 1, 2, 3 to expose three, four, five.
pub fn answer(c: Option<Claim>) -> usize { match c { Some(Claim::Expose { kind, .. }) => kind as usize - 2, _ => 0 } }

#[cfg(test)]
mod availability_tests {
    use super::*;

    // Direct reference: try keeping the pool and offering every held tile.
    fn enumerated(p: &Assignment, pool: &Counts, held: &Counts, offer: bool) -> bool {
        let holds = |s: &Counts| {
            let need: i32 = p.slots.iter().map(|v| (v.total - s[v.face as usize]).max(0) as i32).sum();
            need <= pool[JOKER] as i32 && p.slots.iter().all(|v| v.natural <= s[v.face as usize])
        };
        holds(pool) || (offer && (0..JOKER).filter(|&i| held[i] > 0).any(|i| {
            let mut copy = *pool;
            copy[i] += 1;
            holds(&copy)
        }))
    }

    #[test]
    fn supply_check_matches_one_tile_enumeration() {
        let mut rng = Rng(24010);
        let stock = stock();
        let card = Card::new(&PAI_CLASSIC);
        for (_, p) in ways(&card) {
            for _ in 0..250 {
                let pool = std::array::from_fn(|i| rng.below(stock[i] as u64+1) as i8);
                let held = std::array::from_fn(|i| rng.below((stock[i]-pool[i]) as u64+1) as i8);
                for may_offer in [true, false] {
                    assert_eq!(can_supply(p, &pool, &held, may_offer), enumerated(p, &pool, &held, may_offer));
                }
            }
        }
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    fn check<const D: usize, const H: usize>() {
        // Exercise complete blocks, sparse tails, and both ends of each row.
        let mut rng = Rng(7833);
        let mut value = || (rng.unit() * 2.0 - 1.0) as f32;
        let layer = Dense {
            inputs: D,
            outputs: D,
            weights: (0..D * D).map(|_| value()).collect(),
            bias: (0..D).map(|_| value()).collect(),
        };
        for _ in 0..12 {
            let x: Wide<D> = std::array::from_fn(|_| value().max(0.0));
            for n in [0, 1, 10, 12, 31, 32, 33, D - 1, D] {
                let mut reference: Wide<D> = layer.bias[..].try_into().unwrap();
                for i in 0..n {
                    for j in 0..D {
                        reference[j] += x[i] * layer.weights[i * D + j]
                    }
                }
                let mut dense: Wide<D> = layer.bias[..].try_into().unwrap();
                add(&mut dense, &x[..n], &layer.weights);
                assert_eq!(dense.map(f32::to_bits), reference.map(f32::to_bits));
                for start in [0, H] {
                    let mut half: Wide<H> = layer.bias[start..start + H].try_into().unwrap();
                    add_columns::<D, H>(&mut half, &x[..n], &layer.weights, start);
                    assert_eq!(
                        half.map(f32::to_bits),
                        std::array::from_fn(|j| reference[start + j].to_bits())
                    );
                }
                if n != D {
                    continue;
                }
                for (mine, theirs) in [(0., 0.), (0., 0.125), (0.25, 0.), (0.5, 0.1875)] {
                    let y = pooled::<D, H>(&layer, &x, mine, theirs);
                    for j in 0..D {
                        let expect = reference[j].max(0.) * if j < H { mine } else { theirs };
                        assert_eq!(y[j].to_bits(), expect.to_bits());
                    }
                }
            }
        }
    }

    #[test]
    fn sparse_and_gated_sums_match_dense_rows_bit_for_bit() {
        check::<64, 32>();
        check::<96, 48>();
        check::<128, 64>();
    }
}
