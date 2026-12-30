//! Other people's public American mah jongg bots, rewritten from their source so they can meet ours on the
//! same deals. Each follows its own rules for the Charleston, the discards and the calls. Where our table is
//! stricter than theirs they get the better of it: they never miss a win, never throw a joker they could keep,
//! and never call a set that leaves them without a hand. Second Charleston and courtesy pass follow our rule.
//!
//! - `Coach`: github.com/72tefarie-art/mahjongg-ai-engine (MIT, index.html; its network is not in the repository)
//! - `Tutor`: github.com/JRAdams472/mahjong-tutor (MIT, © 2026 Jason R. Adams, BotBrain.cs "Expert")
//! - `Room`:  github.com/wn-mitch/mahjong-engine (MIT, agent.ts and rulesets/nmjl-2026, a bot without mistakes)
use crate::bot::*;
use crate::card::*;
use crate::game::*;
use std::cmp::Reverse;

#[derive(Clone, Copy, PartialEq)]
pub enum Who { Coach, Tutor, Room }

pub struct Rival { pub who: Who, pub tuning: Tuning, /// Share of its possible calls the Coach makes (0.15, 0.45 and 0.72 in its app).
    pub calls: f64 }

impl Rival {
    /// "coach", "coach:0.72", "tutor", "room"
    pub fn parse(s: &str) -> Option<Rival> {
        let (name, calls) = s.split_once(':').unwrap_or((s, "1"));
        let who = match name { "coach" => Who::Coach, "tutor" => Who::Tutor, "room" => Who::Room, _ => return None };
        Some(Rival { who, tuning: Default::default(), calls: calls.parse().unwrap() })
    }
}

/// The groups still to fill: face, size, and whether jokers may help.
pub fn groups(p: &Assignment) -> impl Iterator<Item = (usize, i32, bool)> + '_ {
    p.slots.iter().filter(|s| s.natural > 0).map(|s| (s.face as usize, s.natural as i32, false))
        .chain(p.groups.iter().map(|&(f, k)| (f as usize, k as i32, true)))
}

/// One line of the card as a bot sees it from a rack.
struct Fit<'a> { line: usize, way: &'a Assignment, away: i32, rank: f64, need: Counts, filled: u64, joker: bool, alive: bool }

/// Coach: a missing tile counts more when two or three of it are gone.
fn coach_fit<'a>(way: &'a Assignment, line: usize, points: i32, held: &Counts, own: &Counts, out: &Counts) -> Option<Fit<'a>> {
    let (mut have, mut jokers, mut away, mut scarce, mut need, mut filled) = (*held, held[JOKER] as i32, 0, 0.0, [0; FACES], 0);
    for (f, size, wild) in groups(way) {
        filled |= 1 << f;
        let got = (have[f] as i32).min(size);
        have[f] -= got as i8;
        let mut short = size - got;
        if short > 0 {
            if ((stock()[f] - out[f] - own[f]) as i32).max(0) + if wild { jokers } else { 0 } < short { return None }
            scarce += short as f64 * match out[f] { 0 | 1 => 0.0, 2 => 1.5, _ => 4.5 };
        }
        if wild { let j = short.min(jokers); jokers -= j; short -= j }
        away += short;
        need[f] += short as i8;
    }
    Some(Fit { line, way, away, rank: away as f64 * 10.0 + scarce - points as f64 / 25.0, need, filled, joker: false, alive: true })
}

/// Tutor: jokers go to the emptiest set first, and a set needs one real tile.
fn tutor_fit<'a>(way: &'a Assignment, line: usize, held: &Counts, pool: &Counts) -> Fit<'a> {
    let (mut have, mut away, mut need, mut filled, mut open) = (*held, 0, [0i8; FACES], 0, vec![]);
    for (f, size, wild) in groups(way) {
        let got = (have[f] as i32).min(size);
        have[f] -= got as i8;
        if got > 0 { filled |= 1 << f }
        away += size - got;
        need[f] += (size - got) as i8;
        if wild { open.push((size - got, got == 0)) }
    }
    open.sort_by_key(|o| Reverse(o.0));
    let (mut jokers, mut used) = (held[JOKER] as i32, 0);
    for (short, bare) in open {
        let j = (short - bare as i32).max(0).min(jokers);
        jokers -= j; used += j; away -= j;
    }
    let alive = (0..JOKER).all(|f| need[f] <= pool[f]);
    Fit { line, way, away, rank: used as f64, need, filled, joker: used > 0, alive }
}

/// Room: jokers fill the first set that has a real tile. `rank` is its completion score.
fn room_fit<'a>(way: &'a Assignment, line: usize, held: &Counts, pool: &Counts) -> Fit<'a> {
    let (mut have, mut jokers, mut away, mut need, mut filled, mut joker) = (*held, held[JOKER] as i32, 0, [0i8; FACES], 0, false);
    for (f, size, wild) in groups(way) {
        let got = (have[f] as i32).min(size);
        have[f] -= got as i8;
        if got > 0 { filled |= 1 << f }
        let mut short = size - got;
        if wild && got > 0 { let j = short.min(jokers); jokers -= j; short -= j; joker |= j > 0 }
        away += short;
        need[f] += short as i8;
    }
    let alive = (0..JOKER).all(|f| need[f] <= pool[f]);
    Fit { line, way, away, rank: if alive { (14 - away) as f64 / 14.0 } else { 0.0 }, need, filled, joker, alive }
}

impl Rival {
    /// The best way to fill every line that is still possible, best line first.
    fn fits<'a>(&self, g: &Game, seat: usize, bot: &Bot<'a>, held: &Counts) -> Vec<Fit<'a>> {
        let mut pool = bot.supply;
        for f in 0..FACES { pool[f] -= bot.held[f] }
        let (mut own, mut out) = (bot.held, [0; FACES]);
        for e in &g.exposures[seat] { own[e.face as usize] += (e.kind - e.jokers) as i8 }
        for &(_, f) in &g.discards { out[f as usize] += 1 }
        let mut fits: Vec<Fit> = bot.layout.lines.iter().enumerate().filter_map(|(l, ways)| {
            let line = &bot.card.lines[l];
            match self.who {
                Who::Coach => ways.iter().filter_map(|w| coach_fit(w, l, line.points, held, &own, &out)).min_by(|a, b| a.rank.total_cmp(&b.rank)),
                Who::Tutor => ways.iter().map(|w| tutor_fit(w, l, held, &pool)).min_by(|a, b| (a.away, a.rank).partial_cmp(&(b.away, b.rank)).unwrap()),
                Who::Room if line.concealed => None,
                Who::Room => ways.iter().map(|w| room_fit(w, l, held, &pool)).min_by(|a, b| b.rank.total_cmp(&a.rank)),
            }
        }).collect();
        match self.who {
            Who::Coach => fits.sort_by(|a, b| a.rank.total_cmp(&b.rank)),
            Who::Tutor => fits.sort_by(|a, b| (a.away, a.rank, -bot.card.lines[a.line].points).partial_cmp(&(b.away, b.rank, -bot.card.lines[b.line].points)).unwrap()),
            Who::Room => fits.sort_by(|a, b| b.rank.total_cmp(&a.rank)),
        }
        fits
    }

    /// Rack positions from the least useful tile up.
    pub fn order(&self, g: &Game, seat: usize, bot: &Bot, passing: bool) -> Vec<usize> {
        let (rack, held) = (bot.rack, &bot.held);
        let fits = self.fits(g, seat, bot, held);
        let mut seen = [0i32; FACES];
        for &(_, f) in &g.discards { seen[f as usize] += 1 }
        let mut score: Vec<(f64, f64, f64)> = match self.who {
            Who::Coach => {
                let mut wanted = [0i32; FACES];
                if let Some(best) = fits.first() { for (f, n, _) in groups(best.way) { wanted[f] += n } }
                let backup = fits.iter().skip(1).take(2).fold(0, |m, f| m | f.filled);
                rack.iter().map(|&t| {
                    let t = t as usize;
                    if t == JOKER { return (999.0, 0.0, 0.0) }
                    if wanted[t] > 0 { wanted[t] -= 1; return (110.0 + wanted[t] as f64 * 10.0, 0.0, 0.0) }
                    (if backup >> t & 1 == 1 { 45.0 } else { 10.0 - seen[t] as f64 * 2.5 }, 0.0, 0.0)
                }).collect()
            }
            Who::Tutor => {
                for e in g.exposures.iter().flatten() { seen[e.face as usize] += (e.kind - e.jokers) as i32 }
                let mut top: Vec<usize> = fits.iter().filter(|f| f.alive).take(2).map(|f| f.line).collect();
                if top.is_empty() { top = fits.iter().take(2).map(|f| f.line).collect() }
                let mut pool = bot.supply;
                for f in 0..FACES { pool[f] -= held[f] }
                let mut after = [0; FACES];
                for f in (0..FACES).filter(|&f| held[f] > 0) {
                    let mut left = *held;
                    left[f] -= 1;
                    after[f] = top.iter().flat_map(|&l| &bot.layout.lines[l]).map(|w| tutor_fit(w, 0, &left, &pool).away).min().unwrap_or(14);
                }
                // Same tiles stay together, in the order of its tile list.
                rack.iter().map(|&t| {
                    let safety = match t as usize { FLOWER => 3, 27..=30 => 2, 31..=33 => 1, _ => 0 };
                    (after[t as usize] as f64, -(seen[t as usize] as f64), -(safety as f64) + t as f64 / 100.0)
                }).collect()
            }
            Who::Room => {
                let few = if !passing { usize::MAX } else { match g.stage { 0 | 6 => 8, 1 | 5 => 5, _ => 2 } };
                let kept = &fits[..fits.len().min(few)];
                let needs = |n: usize, t: usize| fits.iter().take(n).any(|f| f.need[t] > 0);
                rack.iter().map(|&t| {
                    let t = t as usize;
                    let fit: f64 = kept.iter().filter(|f| if t == JOKER { f.joker } else { f.filled >> t & 1 == 1 }).map(|f| f.rank).sum();
                    let unseen = (bot.supply[t] - held[t]) as f64 / stock()[t] as f64;
                    let value = (0.5 + 0.5 * (1.0 - unseen)) * fit;
                    let guard = if passing {
                        if t == FLOWER { 3 } else if held[t] >= 2 || needs(2, t) { 2 } else { fits.iter().take(2).any(|f| f.filled >> t & 1 == 1) as i32 }
                    } else { needs(1, t) as i32 };
                    (guard as f64, value, 0.0)
                }).collect()
            }
        };
        for (s, &t) in score.iter_mut().zip(rack) { if t as usize == JOKER { s.0 = 1e6 } }
        let mut order: Vec<usize> = (0..rack.len()).collect();
        order.sort_by(|&a, &b| score[a].partial_cmp(&score[b]).unwrap());
        order
    }

    /// Size of the set the bot would make, before our table's checks.
    pub fn sizes(&self, g: &Game, seat: usize, bot: &Bot, face: usize) -> Vec<u8> {
        let (own, jokers) = (bot.held[face], bot.held[JOKER]);
        let can = |k: u8| own + jokers >= k as i8 - 1;
        let fits = self.fits(g, seat, bot, &bot.held);
        match self.who {
            Who::Coach => {
                let mut rng = Rng(g.styles[seat] ^ (g.discards.len() as u64) << 32);
                if g.exposures[seat].iter().any(|e| e.face as usize == face) || rng.unit() >= self.calls { return vec![] }
                fits.iter().take(3).filter(|f| !bot.card.lines[f.line].concealed)
                    .flat_map(|f| f.way.groups.iter()).filter(|w| w.0 as usize == face && can(w.1)).map(|w| w.1).collect()
            }
            Who::Tutor => {
                let Some(best) = fits.iter().find(|f| f.alive).or(fits.first()) else { return vec![] };
                if bot.card.lines[best.line].concealed || best.need[face] <= 0 { return vec![] }
                (3..=5).rev().filter(|&k| can(k)).collect()
            }
            Who::Room => {
                if face == FLOWER || own < 1 { return vec![] }
                let mut with = bot.held;
                with[face] += 1;
                let score = |f: &Vec<Fit>| f.first().map_or(0.0, |f| f.rank);
                if score(&self.fits(g, seat, bot, &with)) <= score(&fits) + 1e-9 { return vec![] }
                [4, 3].into_iter().filter(|&k| if k == 4 { own >= 3 } else { can(3) }).collect()
            }
        }
    }
}

impl Player for Rival {
    fn tuning(&self) -> &Tuning { &self.tuning }
    fn greedy_swaps(&self) -> bool { true }
    fn pass(&self, g: &Game, seat: usize, bot: &Bot, n: usize) -> Vec<usize> {
        let mut picks = self.order(g, seat, bot, true);
        picks.truncate(n);
        picks.sort_unstable();
        picks
    }
    fn discard(&self, g: &Game, bot: &Bot, _: &Players) -> usize { self.order(g, g.turn, bot, false)[0] }
    fn claim(&self, g: &Game, seat: usize, bot: &Bot, _: &Players) -> Option<Claim> {
        let face = g.discards.last()?.1 as usize;
        if let c @ Some(Claim::Win { .. }) = bot.claim(face) { return c }
        if face == JOKER { return None }
        self.sizes(g, seat, bot, face).into_iter().find_map(|kind| {
            let line = (0..bot.layout.lines.len()).find(|&l| !bot.card.lines[l].concealed && bot.layout.lines[l].iter().any(|p| p.groups.contains(&(face as u8, kind))))?;
            Some(Claim::Expose { line, kind, jokers: (kind as i8 - 1 - bot.held[face]).max(0) as u8 })
        })
    }
}
