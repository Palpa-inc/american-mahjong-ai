//! Any5 that looks ahead in the Charleston. Before each pass it deals the hidden tiles again and again, carries its best
//! eight passes to the end of the Charleston in each of those worlds, and lets a critic say what the rack is then worth.
//! It gives other tiles than any4 would only when the critic is clearly for them. Everything after the Charleston is any5.
//!
//! The critic is a network of student.rs that sees all four racks of an imagined world. It never sees the real ones.
use crate::{any4::{fast::Table, packet::indices, Any4}, any5::Any5, bot::*, card::*, game::*, student::*};
use std::{cell::RefCell, collections::HashMap};

/// How many worlds a pass is tried in at most.
const WORLDS: usize = 128;

/// The seat's view after the Charleston with the other three racks laid open: what they hold where the table shows their sets and
/// discards (both still empty), and how near they are to each way where it says what they may hold.
fn open(g: &Game, seat: usize, t: &Tuning) -> View {
    let mut v = view(g, seat, &g.bot(seat, None, t), None);
    for r in 1..4 {
        let held = count(&g.hands[(seat + r) % 4]);
        for f in 0..FACES { let x = &mut v.tile[f * TILE + 6 + (r - 1) * 4..][..4]; x[0] = held[f] as f32 / 4.0; for k in 0..3 { x[1 + k] = (held[f] > k as i8) as u8 as f32 } }
        let (hand, all) = (Levels::of(&held), Levels::of(&stock()));
        let far: Vec<i32> = g.card.closed.lines.iter().flatten().map(|p| if p.reachable(&all) { p.distance(&hand) } else { 99 }).collect();
        let near = far.iter().copied().min().unwrap_or(99);
        for (n, &d) in far.iter().enumerate() { v.way[n * WAY + 6 + r] = if d < 99 { 0.5f32.powi(d - near) } else { 0.0 } }
        v.table[3 + r] = near.min(14) as f32 / 7.0;
    }
    v
}

/// The rest of a Charleston of four any5, the same as `charleston_step` until the end, for the many times `Any7` needs it.
struct Ahead<'a> { card: &'a Card, all: Levels, above: i32, tables: Vec<Option<Table<'a>>>, known: HashMap<(u8, [u8; 15]), Vec<usize>> }
impl<'a> Ahead<'a> {
    fn new(card: &'a Card, any4: &'a Any4, from: u8) -> Self {
        assert!(any4.tuning().open);
        let tables = (0..8).map(|s| (s >= from && s != 3).then(|| Table::new(any4, card, s))).collect();
        Ahead { card, all: Levels::of(&stock()), above: any4.tuning().second_above, tables, known: HashMap::new() }
    }
    /// How many tiles the nearest way lacks.
    fn best(&self, rack: &[u8]) -> i32 {
        let hand = Levels::of(&count(rack));
        self.card.closed.lines.iter().flatten().filter(|p| p.reachable(&self.all)).map(|p| p.distance(&hand)).min().unwrap_or(14)
    }
    fn pass(&mut self, rack: &[u8], stage: u8, n: usize) -> Vec<usize> {
        let mut key = [n as u8; 15];
        key[..rack.len()].copy_from_slice(rack);
        if rack.len() < 14 { key[13] = 99 }
        let table = self.tables[stage as usize].as_ref().unwrap();
        self.known.entry((stage, key)).or_insert_with(|| table.pass(rack, n)).clone()
    }
    fn exchange(&mut self, hands: &mut [Vec<u8>; 4], stage: u8, offset: usize, counts: [usize; 4], mut first: Option<(usize, &Vec<usize>)>) {
        let mut packets: [Vec<u8>; 4] = Default::default();
        for seat in 0..4 {
            let picks = match first.take_if(|f| f.0 == seat) { Some(f) => f.1.clone(), None => self.pass(&hands[seat], stage, counts[seat]) };
            packets[seat] = picks.iter().map(|&i| hands[seat][i]).collect();
            for &i in picks.iter().rev() { hands[seat].remove(i); }
        }
        for seat in 0..4 { hands[(seat + offset) % 4].extend(&packets[seat]) }
    }
    /// To the end, when the seat passes these tiles now.
    fn finish(&mut self, hands: &mut [Vec<u8>; 4], mut stage: u8, seat: usize, tiles: &Vec<usize>) {
        let mut first = Some((seat, tiles));
        while stage < 8 {
            let mut next = stage + 1;
            match stage {
                0..=2 => self.exchange(hands, stage, stage as usize + 1, [3; 4], first.take()),
                4..=6 => self.exchange(hands, stage, 7 - stage as usize, [3; 4], first.take()),
                3 => if hands.iter().any(|h| self.best(h) <= self.above) { next = 7 },
                _ => {
                    let wish = [0, 1, 3].map(|s| (self.best(&hands[s]) - 2).clamp(0, 3) as usize);
                    let side = wish[1].min(wish[2]);
                    self.exchange(hands, stage, 2, [wish[0], side, wish[0], side], None);
                }
            }
            stage = next;
        }
    }
}

pub struct Any7 {
    base: Any5, critic: Student, worlds: usize,
    /// Goes through the rules move by move, to check the quick way.
    pub plain: bool,
}
impl Default for Any7 { fn default() -> Self { Any7::new(WORLDS) } }
impl Any7 {
    pub fn new(worlds: usize) -> Any7 { Any7 { base: Any5::default(), critic: Student::read(include_bytes!("../nets/any7-critic.net")), worlds, plain: false } }

    /// any4's best eight groups of three, best first.
    fn options(&self, g: &Game, seat: usize, bot: &Bot) -> Vec<Vec<usize>> {
        let mut o = self.base.0.packets(g, seat, bot, 3);
        o.sort_by(|a, b| b.1.total_cmp(&a.1));
        o.iter().take(8).map(|o| indices(o.0).collect()).collect()
    }

    fn think(&self, g: &Game, seat: usize, bot: &Bot) -> Vec<usize> {
        let options = self.options(g, seat, bot);
        // Only what the seat knows decides the draw.
        let mut rng = Rng(bot.held.iter().fold(g.stage as u64 + 0x7117, |h, &n| h.wrapping_mul(0x100000001B3) ^ n as u64));
        let mut gains: Vec<Vec<f32>> = vec![vec![]; options.len()];
        let mut left: Vec<usize> = (1..options.len()).collect();
        // The mean and its standard error.
        let about = |v: &Vec<f32>| { let n = v.len() as f32; let m = v.iter().sum::<f32>() / n; (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / n / n).sqrt()) };
        let mut ahead = Ahead::new(&g.card, &self.base.0, g.stage);
        for n in 0..self.worlds {
            // Those that fall behind drop out, so that the time goes to the close ones.
            if n >= 16 && n % 16 == 0 {
                left.retain(|&o| { let (m, e) = about(&gains[o]); m > if n >= self.worlds / 2 { 0.0 } else { -e } });
                left.sort_by(|&a, &b| about(&gains[b]).0.total_cmp(&about(&gains[a]).0));
                left.truncate(if n >= self.worlds / 2 { 2 } else if n >= self.worlds / 4 { 3 } else { 5 });
                if left.is_empty() { break }
            }
            let mut world = g.clone();
            world.redeal(seat, &mut rng);
            ahead.known.clear();
            let mut play = |o: usize| {
                let mut w = world.clone();
                if self.plain {
                    let once = Once { then: &self.base, tiles: RefCell::new(Some(options[o].clone())) };
                    let mut players: Players = [&self.base; 4];
                    players[seat] = &once;
                    while w.stage < 8 { w.charleston_step(&players) }
                } else {
                    ahead.finish(&mut w.hands, g.stage, seat, &options[o]);
                }
                self.critic.mean(&g.card, &open(&w, seat, self.tuning()))
            };
            let base = play(0);
            for &o in &left { gains[o].push(play(o) - base) }
        }
        let clear = |o: &usize| { let (m, e) = about(&gains[*o]); m > 2.0 * e };
        let best = left.iter().copied().filter(clear).max_by(|&a, &b| about(&gains[a]).0.total_cmp(&about(&gains[b]).0));
        options[best.unwrap_or(0)].clone()
    }
}

/// any5 that gives these tiles first.
struct Once<'a> { then: &'a Any5, tiles: RefCell<Option<Vec<usize>>> }
impl Player for Once<'_> {
    fn tuning(&self) -> &Tuning { self.then.tuning() }
    fn pass(&self, g: &Game, s: usize, bot: &Bot, n: usize) -> Vec<usize> { self.tiles.take().unwrap_or_else(|| self.then.pass(g, s, bot, n)) }
}

impl Player for Any7 {
    fn pure_claims(&self) -> bool { true }
    fn tuning(&self) -> &Tuning { self.base.tuning() }
    fn pass(&self, g: &Game, seat: usize, bot: &Bot, n: usize) -> Vec<usize> { if n == 3 && g.stage < 7 { self.think(g, seat, bot) } else { self.base.pass(g, seat, bot, n) } }
    fn discard(&self, g: &Game, bot: &Bot, p: &Players) -> usize { self.base.discard(g, bot, p) }
    fn claim(&self, g: &Game, s: usize, bot: &Bot, p: &Players) -> Option<Claim> { self.base.claim(g, s, bot, p) }
}
