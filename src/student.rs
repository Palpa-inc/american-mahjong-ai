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
    let mut left = p.groups.clone();
    open.iter().all(|e| left.iter().position(|g| *g == (e.face, e.kind)).map(|i| left.swap_remove(i)).is_some())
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
    let ways = ways(bot.card);
    let mut way = vec![0.0; ways.len() * WAY];
    let mut near = 99;
    let mut distance = vec![0; ways.len()];
    for (n, (l, p)) in ways.iter().enumerate() {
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
        let mine = fits(bot.card, *l, p, &g.exposures[seat]) && short == 0 && wild <= jokers + unseen[JOKER] as i32;
        distance[n] = if mine { d } else { 99 };
        near = near.min(distance[n]);
        x[0] = natural as f32 / 7.0;
        x[1] = d as f32 / 7.0;
        x[2] = mine as i32 as f32;
        x[4] = live;
        x[5] = bot.card.lines[*l].points as f32 / 50.0;
        x[6] = bot.card.lines[*l].concealed as i32 as f32;
        for r in 1..4 {
            let open = &g.exposures[(seat + r) % 4];
            // Could the opponent still hold it?
            let mut spare = unseen;
            for e in open { spare[e.face as usize] += e.kind as i8 }
            let holds = |spare: &Counts| {
                let lack: i32 = p.slots.iter().map(|s| (s.total - spare[s.face as usize]).max(0) as i32).sum();
                lack <= unseen[JOKER] as i32 && p.slots.iter().all(|s| s.natural <= spare[s.face as usize])
            };
            // The last tile may be one the seat throws.
            let fed = || bot.t.reach && offered.is_none() && p.slots.iter().map(|s| s.face as usize)
                .filter(|&f| bot.held[f] > 0).any(|f| { let mut s = spare; s[f] += 1; holds(&s) });
            let can = fits(bot.card, *l, p, open) && (holds(&spare) || fed());
            x[6 + r] = can as i32 as f32;
        }
        x[10] = bot.card.lines[*l].has_set as i32 as f32;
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
/// z += x * weights
fn add<const D: usize>(z: &mut Wide<D>, x: &[f32], weights: &[f32]) {
    let mut sum = *z;
    for (v, row) in x.iter().zip(weights.chunks_exact(D)) {
        let row: &Wide<D> = row.try_into().unwrap();
        for k in 0..D { sum[k] += v * row[k] }
    }
    *z = sum;
}
fn more<const D: usize>(z: &mut Wide<D>, by: f32, x: &Wide<D>) { for k in 0..D { z[k] += by * x[k] } }
fn relu<const D: usize>(mut z: Wide<D>) -> Wide<D> { for v in &mut z { *v = v.max(0.0) } z }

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
    fn outputs(&self, card: &Card, v: &View, faces: impl Iterator<Item = usize>) -> Vec<Vec<f32>> {
        match self.layers[0].outputs {
            64 => self.run::<64>(card, v, faces),
            96 => self.run::<96>(card, v, faces),
            _ => self.run::<128>(card, v, faces),
        }
    }
    fn run<const D: usize>(&self, card: &Card, v: &View, faces: impl Iterator<Item = usize>) -> Vec<Vec<f32>> {
        let [_, _, _, mix, mix2, out, _] = &self.layers[..] else { unreachable!() };
        self.encode::<D>(card, v, faces, |parts| {
            let mut y: Wide<D> = relu(mix.wide(parts));
            let z: Wide<D> = relu(mix2.wide(&[&y]));
            more(&mut y, 1.0, &z);
            out.small(&y)
        })
    }

    /// Inputs to the three trainable action layers, in the exact inference order.
    pub fn head_inputs(&self, card: &Card, v: &View, faces: &[usize]) -> Vec<Vec<f32>> {
        assert_eq!(self.layers[0].outputs, 96);
        self.encode::<96>(card, v, faces.iter().copied(), |parts| parts.concat())
    }

    fn encode<const D: usize>(&self, card: &Card, v: &View, faces: impl Iterator<Item = usize>,
                              project: impl Fn(&[&[f32]]) -> Vec<f32>) -> Vec<Vec<f32>> {
        let [tile, way, way2, _, _, _, whole] = &self.layers[..] else { unreachable!() };
        let h: [Wide<D>; FACES] = std::array::from_fn(|f| relu(tile.wide(&[&v.tile[f * TILE..][..TILE], &v.table])));
        let mut sum = [0.0; D];
        for x in &h { more(&mut sum, 1.0 / FACES as f32, x) }
        // A way's first layer adds up its tiles, so each tile goes through that part of it only once.
        let part = |x: &Wide<D>, from: usize| { let mut z = [0.0; D]; add(&mut z, x, &way.weights[from * D..]); z };
        let through: [[Wide<D>; 2]; FACES] = std::array::from_fn(|f| [part(&h[f], WAY), part(&h[f], WAY + D)]);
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
                more(&mut z, t, &through[s.face as usize][0]);
                if m > 0.0 { more(&mut z, m, &through[s.face as usize][1]) }
            }
            let mut z = relu(way2.wide(&[&relu(z)]));
            // Half of the numbers speak for the seat's own near ways, half for what opponents may hold.
            let theirs = (x[7] + x[8] + x[9]) / 16.0;
            for k in 0..D { z[k] *= if k < D / 2 { x[3] } else { theirs } }
            more(&mut pool, 1.0, &z);
            for s in &p.slots {
                let (t, m) = share(s);
                more(&mut need[s.face as usize], t, &z);
                if m > 0.0 { more(&mut lack[s.face as usize], m, &z) }
            }
        }
        let g: Wide<D> = relu(whole.wide(&[&sum, &pool, &v.table]));
        faces.map(|f| project(&[&h[f], &need[f], &lack[f], &g])).collect()
    }

    /// Every face that can go, with its score.
    pub fn discards(&self, card: &Card, v: &View) -> Vec<(usize, f32)> {
        let held: Vec<usize> = (0..FACES).filter(|&f| v.held[f] > 0).collect();
        let s = self.outputs(card, v, held.iter().copied());
        held.into_iter().zip(s).map(|(f, o)| (f, o[0])).collect()
    }
    /// Passing first, then every legal call, with their scores.
    pub fn answers(&self, bot: &Bot, v: &View, face: usize) -> Vec<(Option<Claim>, f32)> {
        let s = &self.outputs(bot.card, v, std::iter::once(face))[0];
        std::iter::once(None).chain(bot.exposures(face).into_iter().map(|c| Some(c.0))).map(|c| (c, s[answer(c)])).collect()
    }

    pub fn discard(&self, g: &Game, bot: &Bot) -> usize {
        let best = top(&self.discards(bot.card, &view(g, g.turn, bot, None)));
        bot.rack.iter().position(|&t| t as usize == best).unwrap()
    }

    /// Not asked when the tile wins.
    pub fn claim(&self, g: &Game, seat: usize, bot: &Bot, face: usize) -> Option<Claim> {
        if bot.exposures(face).is_empty() { return None }
        top(&self.answers(bot, &view(g, seat, bot, Some(face)), face))
    }
}

/// The option with the best score, the first of equal ones.
pub fn top<T: Copy>(options: &[(T, f32)]) -> T { options.iter().rev().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0 }

/// 0 to pass, 1, 2, 3 to expose three, four, five.
pub fn answer(c: Option<Claim>) -> usize { match c { Some(Claim::Expose { kind, .. }) => kind as usize - 2, _ => 0 } }
