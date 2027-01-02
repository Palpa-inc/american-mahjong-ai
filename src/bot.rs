//! The rule bot of the Pai app (its Hard level), move for move.
use crate::card::*;
use crate::odds::Odds;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    pub caution: f64,
    pub genbutsu: f64,
    pub readiness: f64,
    pub self_draw: f64,
    pub commit_at: i32,
    pub second_above: i32,
    pub call_within: i32,
    pub fold_below: i32,
    pub fold_distance: i32,
    /// Never settles on one line, not even after calling.
    pub open: bool,
    /// East does not hold on to the tiles of a shown target, as the app's hints do.
    pub free_east: bool,
    /// Discards the networks choose from.
    pub choices: i32,
    /// student::view counts the tile about to be thrown among those an opponent can win with.
    /// The networks up to any2 learned without it, so they play with it off.
    pub reach: bool,
}

impl Tuning {
    /// Changes settings written as "commit_at=5,caution=1.2".
    pub fn set(&mut self, changes: &str) {
        for c in changes.split(',').filter(|c| !c.is_empty()) {
            let (name, v) = c.split_once('=').unwrap_or_else(|| panic!("write name=value, not {c}"));
            let real = || v.parse::<f64>().unwrap();
            let whole = || v.parse::<i32>().unwrap();
            match name {
                "caution" => self.caution = real(),
                "genbutsu" => self.genbutsu = real(),
                "readiness" => self.readiness = real(),
                "self_draw" => self.self_draw = real(),
                "commit_at" => self.commit_at = whole(),
                "second_above" => self.second_above = whole(),
                "call_within" => self.call_within = whole(),
                "fold_below" => self.fold_below = whole(),
                "fold_distance" => self.fold_distance = whole(),
                "open" => self.open = whole() != 0,
                "free_east" => self.free_east = whole() != 0,
                "choices" => self.choices = whole(),
                "reach" => self.reach = whole() != 0,
                _ => panic!("no setting {name}"),
            }
        }
    }
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { caution: 1.0, genbutsu: 0.85, readiness: 1.0, self_draw: 0.0, commit_at: 4, second_above: 5,
                 call_within: 4, fold_below: 12, fold_distance: 3, open: false, free_east: false, choices: 5, reach: false }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Live {
    pub id: usize,
    pub distance: i32,
    pub difficulty: i32,
    pub weight: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claim {
    Win { line: usize },
    Expose { line: usize, kind: u8, jokers: u8 },
}

pub struct Opponent<'a> {
    pub layout: &'a Layout,
    pub groups: usize,
    pub concealed: i32,
}

pub struct Bot<'a> {
    pub card: &'a Card,
    pub layout: &'a Layout,
    pub rack: &'a [u8],
    pub held: Counts,
    pub supply: Counts,
    hand: Levels,
    stock: Levels,
    style: u64,
    pub wall: i32,
    pub t: &'a Tuning,
    pub best: i32,
    pub goal: Live,
    pub winning: Option<usize>,
    pub known: Option<Counts>,
    pub committed: Option<usize>,
    active: Vec<Live>,
    candidates: usize,
}

pub fn count(rack: &[u8]) -> Counts {
    let mut c = [0; FACES];
    for &t in rack { c[t as usize] += 1 }
    c
}

/// One discard option as the rule sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Option_ {
    pub index: usize,
    pub tile: u8,
    pub attack: f64,
    pub risk: f64,
    pub net: f64,
}

impl<'a> Bot<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(card: &'a Card, layout: &'a Layout, rack: &'a [u8], supply: Counts, style: u64,
               exposed: bool, commitment: Option<usize>, wall: i32, t: &'a Tuning) -> Self {
        let held = count(rack);
        let hand = Levels::of(&held);
        let stock = Levels::of(&supply);
        let mut live: Vec<Live> = Vec::with_capacity(32);
        let mut fallback = Live { id: 0, distance: i32::MAX, difficulty: i32::MAX, weight: 0 };
        let mut winning = None;
        for (id, assignments) in layout.lines.iter().enumerate() {
            let concealed = card.lines[id].concealed;
            let (mut nearest, mut difficulty) = (i32::MAX, i32::MAX);
            for p in assignments {
                let natural = p.natural.missing(&hand);
                let d = natural.max(p.total.missing(&hand) - hand.jokers);
                if d == 0 && winning.is_none() { winning = Some(id) }
                if d < fallback.distance { fallback = Live { id, distance: d, difficulty: i32::MAX, weight: 0 } }
                if d > nearest || !p.reachable(&stock) { continue }
                let mut cost = natural * 8;
                if !concealed {
                    for &(face, kind) in &p.groups {
                        let f = face as usize;
                        let missing = (kind as i8 - held[f]) as i32;
                        let unseen = (supply[f] - held[f]) as i32;
                        if missing > 0 && unseen > 0 {
                            cost -= if missing <= hand.jokers + 1 { 5 + unseen.min(3) } else { 2 };
                        }
                    }
                }
                if d < nearest || cost < difficulty { nearest = d; difficulty = cost }
            }
            if nearest != i32::MAX {
                let preference = if id < 16 { (style >> (id * 4) & 7) as i32 } else { 0 };
                live.push(Live { id, distance: nearest, difficulty: nearest * 12 + difficulty + preference, weight: 0 });
            }
        }
        let best = live.iter().map(|l| l.distance).min().unwrap_or(14);
        let held_line = live.iter().find(|l| !t.open && Some(l.id) == commitment).copied();
        let any = !live.is_empty();
        live.retain(|l| l.distance <= best + 2);
        live.sort_unstable_by_key(|l| (l.difficulty, l.id));
        let leader = held_line.or(live.first().copied()).unwrap_or(fallback);
        let committed = (any && !t.open && (Some(leader.id) == commitment || exposed || best <= t.commit_at)).then_some(leader.id);
        let candidates;
        if committed.is_some() {
            live.clear();
            live.push(Live { weight: 1, ..leader });
            candidates = 1;
        } else {
            candidates = live.len().min(3);
            for (rank, l) in live.iter_mut().enumerate() {
                l.weight = (16 >> (2 * (l.distance - best))) * 1.max(4 - rank as i32);
            }
        }
        Bot { card, layout, rack, held, supply, hand, stock, style, wall, t, best, goal: leader, winning, known: None, committed,
              active: live, candidates }
    }

    fn after_discard(&self, hand: &Levels, available: &Levels) -> (i32, i32) {
        let (mut loss, mut draws) = (0, 0u64);
        for line in &self.active {
            let (mut distance, mut improving) = (15, 0u64);
            for p in &self.layout.lines[line.id] {
                let d = p.distance(hand);
                if d > distance || !p.reachable(available) { continue }
                let outs = p.improving(hand);
                improving = if d < distance { outs } else { improving | outs };
                distance = d;
            }
            loss += line.weight * (distance - line.distance);
            draws |= improving;
        }
        let mut outs = 0;
        while draws != 0 {
            let i = draws.trailing_zeros() as usize;
            outs += (self.supply[i] - self.held[i]) as i32;
            draws &= draws - 1;
        }
        (loss, outs)
    }

    fn removal(&self, tile: usize) -> (i32, i32) {
        let (mut kept, mut available) = (self.hand, self.stock);
        kept.set(tile, self.held[tile] as i32 - 1);
        available.set(tile, self.supply[tile] as i32 - 1);
        self.after_discard(&kept, &available)
    }

    /// Expected payout per discard option.
    fn attack(&self, tiles: &[u8]) -> [f64; 14] {
        let odds = Odds::new(&self.held, &self.supply, self.wall, self.known.as_ref());
        let mut values = [0.0; 14];
        for line in &self.active {
            let open = !self.card.lines[line.id].concealed;
            let mut best = [0.0f64; 14];
            let mut near: Vec<(i32, &Assignment)> = self.layout.lines[line.id].iter()
                .filter(|p| p.reachable(&self.stock)).map(|p| (p.distance(&self.hand), p)).collect();
            // Likely ones first, so the rest can stop early.
            near.sort_by_key(|n| n.0);
            for (_, p) in near {
                // The chance only shrinks slot by slot. The margin covers rounding.
                let floor = |b: f64| b * (1.0 - 1e-9);
                let lowest = best[..tiles.len()].iter().copied().fold(f64::INFINITY, f64::min);
                let base = odds.completion(p, &self.held, &self.hand, None, open, floor(lowest));
                for (n, &tile) in tiles.iter().enumerate() {
                    let needed = p.total.at[0] >> tile & 1 == 1 && {
                        let s = p.slots.iter().find(|s| s.face == tile).unwrap();
                        self.held[tile as usize] <= s.total
                    };
                    let value = if needed { odds.completion(p, &self.held, &self.hand, Some(tile as usize), open, floor(best[n])) } else { base };
                    best[n] = best[n].max(value);
                }
            }
            for n in 0..tiles.len() {
                values[n] += best[n] * self.card.lines[line.id].points as f64 * (4.0 + 2.0 * self.t.self_draw);
            }
        }
        values
    }

    fn feed_loss_to(&self, o: &Opponent, unseen: &Levels) -> [f64; FACES] {
        let mut loss = [0.0; FACES];
        let mut compatible = 0;
        let mut waits: Vec<u64> = Vec::with_capacity(36);
        for (id, patterns) in o.layout.lines.iter().enumerate() {
            waits.clear();
            for p in patterns {
                let w = match p.distance(unseen) {
                    0 => p.total.at[0],
                    1 => p.improving(unseen) & p.total.at[0],
                    _ => 0,
                };
                if w != 0 { waits.push(w) }
            }
            if waits.is_empty() { continue }
            compatible += 1;
            let payment = (self.card.lines[id].points * 2) as f64 / waits.len() as f64;
            for &w in &waits {
                let share = payment / w.count_ones() as f64;
                let mut faces = w;
                while faces != 0 {
                    loss[faces.trailing_zeros() as usize] += share;
                    faces &= faces - 1;
                }
            }
        }
        if compatible == 0 { return loss }
        let progress = 1.0 - self.wall.min(99) as f64 / 99.0;
        let exposed = (13 - o.concealed) as f64 / 13.0;
        let ready = self.t.readiness * (0.001 + 0.23 * progress * progress * progress
            + exposed * (0.06 + 0.35 * progress) + 0.14 * exposed * exposed)
            * (1.0 + 0.12 * o.groups as f64 / compatible as f64);
        for l in &mut loss { *l = *l * ready / compatible as f64 }
        loss
    }

    /// `passed`: the last 16 discards, oldest first.
    pub fn feed_loss(&self, opponents: &[Opponent], passed: &[(u8, u8)]) -> [f64; FACES] {
        let mut unseen = [0; FACES];
        for i in 0..FACES { unseen[i] = self.supply[i] - self.held[i] }
        let unseen = Levels::of(&unseen);
        let mut losses = [0.0; FACES];
        let mut closed: Option<[f64; FACES]> = None;
        for o in opponents {
            let risk = match (&closed, o.groups) {
                (Some(c), 0) => *c,
                _ => self.feed_loss_to(o, &unseen),
            };
            if o.groups == 0 { closed = Some(risk) }
            for i in 0..FACES { losses[i] += risk[i] }
        }
        let mut discounted = 0u64;
        for (age, &(_, face)) in passed.iter().rev().enumerate() {
            if discounted >> face & 1 == 0 {
                losses[face as usize] *= 1.0 - self.t.genbutsu / (1.0 + age as f64 / 3.0);
                discounted |= 1 << face;
            }
        }
        losses
    }

    fn joker_idle(&self) -> bool {
        if self.hand.jokers <= 0 || self.active.is_empty() { return false }
        let (mut kept, mut available) = (self.hand, self.stock);
        kept.jokers -= 1;
        available.jokers -= 1;
        self.active.iter().all(|line| {
            let (mut before, mut after) = (15, 15);
            for p in &self.layout.lines[line.id] {
                if p.reachable(&self.stock) { before = before.min(p.distance(&self.hand)) }
                if p.reachable(&available) { after = after.min(p.distance(&kept)) }
            }
            after <= before
        })
    }

    /// Distinct natural tiles of the rack with the rule's estimates.
    pub fn options(&self, feed: &[f64; FACES], keep: u64) -> Vec<Option_> {
        let mut seen = 0u64;
        let mut out: Vec<Option_> = Vec::with_capacity(14);
        for (index, &tile) in self.rack.iter().enumerate() {
            if tile as usize == JOKER || seen >> tile & 1 == 1 { continue }
            seen |= 1 << tile;
            out.push(Option_ { index, tile, ..Default::default() });
        }
        if out.iter().any(|o| keep >> o.tile & 1 == 0) { out.retain(|o| keep >> o.tile & 1 == 0) }
        let mut tiles = [0u8; 14];
        for (n, o) in out.iter().enumerate() { tiles[n] = o.tile }
        let attack = self.attack(&tiles[..out.len()]);
        let caution = (0.8 + (self.style & 15) as f64 / 32.0) * self.t.caution;
        for (n, o) in out.iter_mut().enumerate() {
            o.attack = attack[n];
            o.risk = feed[o.tile as usize];
            o.net = o.attack - o.risk * caution;
        }
        out
    }

    /// Rack index to discard. `danger`: faces exposed by others late in the hand.
    pub fn discard(&self, feed: &[f64; FACES], keep: u64, danger: u64) -> usize {
        let joker = self.rack.iter().position(|&t| t as usize == JOKER);
        if let Some(j) = joker { if self.joker_idle() { return j } }
        let options = self.options(feed, keep);
        if options.is_empty() { return 0 }
        let folding = self.wall < self.t.fold_below && self.best >= self.t.fold_distance
            && options.iter().any(|o| o.risk > 0.0);
        if folding && options.iter().all(|o| o.risk > 0.0) { if let Some(j) = joker { return j } }
        let value = |o: &Option_| if folding { -o.risk } else { o.net };
        let best = options.iter().map(value).fold(f64::NEG_INFINITY, f64::max);
        let mut winner: Option<(i32, i64, usize)> = None;
        let mut tied = options.iter().filter(|o| best - value(o) <= 1e-10).peekable();
        let first = tied.next().unwrap();
        if tied.peek().is_none() { return first.index }
        for o in std::iter::once(first).chain(tied) {
            let outs = self.removal(o.tile as usize).1;
            let tie = -((danger >> o.tile & 1) as i64 * 256 + (self.style >> o.tile & 255) as i64);
            if winner.is_none_or(|(m, b, _)| (outs, tie) > (m, b)) { winner = Some((outs, tie, o.index)) }
        }
        winner.unwrap().2
    }

    fn pass_index(&self) -> usize {
        let mut tiles = [0u8; 14];
        let (mut n, mut seen) = (0, 0u64);
        for &t in self.rack {
            if t as usize != JOKER && seen >> t & 1 == 0 { seen |= 1 << t; tiles[n] = t; n += 1 }
        }
        let attack = self.attack(&tiles[..n]);
        let mut best: Option<((i64, i32, i32), usize)> = None;
        for (k, &tile) in tiles[..n].iter().enumerate() {
            let worth = -((attack[k] * 100.0) as i64);
            if best.is_some_and(|(b, _)| worth > b.0) { continue }
            let (loss, outs) = self.removal(tile as usize);
            let rank = (worth, loss * 1000 - outs, (self.style >> tile & 255) as i32);
            if best.is_none_or(|(b, _)| rank.cmp(&b) == Ordering::Less) {
                best = Some((rank, self.rack.iter().position(|&t| t == tile).unwrap()));
            }
        }
        best.map_or(0, |b| b.1)
    }

    /// Charleston: rack indices of the tiles to pass, ascending.
    pub fn pass(&self, count: usize) -> Vec<usize> {
        let mut left: Vec<usize> = (0..self.rack.len()).collect();
        let mut rack = self.rack.to_vec();
        let mut supply = self.supply;
        let mut commitment = self.committed;
        let mut chosen = vec![];
        for n in 0..count {
            let pick = if n == 0 { self.pass_index() } else {
                let bot = Bot::new(self.card, self.layout, &rack, supply, self.style, false, commitment, self.wall, self.t);
                commitment = bot.committed;
                bot.pass_index()
            };
            supply[rack[pick] as usize] -= 1;
            rack.remove(pick);
            chosen.push(left.remove(pick));
        }
        chosen.sort_unstable();
        chosen
    }

    pub fn courtesy(&self) -> usize { (self.best - 2).clamp(0, 3) as usize }

    pub fn improves_by_exchanging(&self, face: usize) -> bool {
        let (mut hand, mut available) = (self.hand, self.stock);
        hand.set(face, self.held[face] as i32 - 1);
        hand.jokers += 1;
        available.set(face, self.supply[face] as i32 - 1);
        available.jokers += 1;
        let test = if self.active.is_empty() { &available } else { &hand };
        if self.layout.lines.iter().flatten().any(|p| p.distance(test) == 0) { return true }
        let mut gain = 0;
        for line in &self.active {
            let after = self.layout.lines[line.id].iter().filter(|p| p.reachable(&available))
                .map(|p| p.distance(&hand)).min().unwrap_or(15).min(15);
            gain += line.weight * (line.distance - after);
        }
        gain > 0
    }

    fn distance_after(&self, face: usize, kind: i32, jokers: i32, p: &Assignment) -> i32 {
        let used = kind - 1 - jokers;
        let (mut locked, mut available) = (self.hand, self.stock);
        locked.set(face, self.held[face] as i32 + 1 + jokers);
        available.set(face, self.supply[face] as i32 + jokers);
        locked.jokers -= jokers;
        available.jokers -= jokers;
        if !p.reachable(&available) { return 15 }
        let bound = p.distance(&locked);
        let mut best = 15;
        for &tile in self.rack {
            let k = tile as usize;
            if k == JOKER || (k == face && self.held[k] as i32 == used) { continue }
            let extra = if k == face { jokers } else { 0 };
            let have = self.held[k] as i32 + extra + (k == face) as i32;
            let (mut kept, mut stock) = (locked, available);
            kept.set(k, have - 1);
            stock.set(k, self.supply[k] as i32 + extra - 1);
            if p.reachable(&stock) { best = best.min(p.distance(&kept)) }
            if best == bound { break }
        }
        best
    }

    /// Neural players still have to take every winning claim.
    pub fn winning_claim(&self, face: usize) -> Option<Claim> {
        if face == JOKER { return None }
        if self.best <= 1 {
            let mut added = self.hand;
            added.set(face, self.held[face] as i32 + 1);
            for (line, ps) in self.layout.lines.iter().enumerate() {
                if ps.iter().any(|p| p.distance(&added) == 0) { return Some(Claim::Win { line }) }
            }
        }
        None
    }

    /// The claim the rule wants on this discard (None = let it go).
    pub fn claim(&self, face: usize) -> Option<Claim> {
        if face == JOKER { return None }
        if let Some(win) = self.winning_claim(face) { return Some(win) }
        if self.held[face] + self.held[JOKER] < 2 { return None }
        let mut offer: Option<(Claim, bool)> = None;
        let mut nearest = i32::MAX;
        for line in &self.active[..self.candidates] {
            if self.card.lines[line.id].concealed { continue }
            for p in &self.layout.lines[line.id] {
                for &(_, kind) in p.groups.iter().filter(|g| g.0 as usize == face) {
                    let jokers = (kind as i32 - 1 - self.held[face] as i32).max(0);
                    if jokers > self.held[JOKER] as i32 { continue }
                    let d = self.distance_after(face, kind as i32, jokers, p);
                    let improves = d < line.distance && d < self.goal.distance && d <= self.t.call_within;
                    if d < nearest || (d == nearest && improves && offer.is_some_and(|o| !o.1)) {
                        nearest = d;
                        offer = Some((Claim::Expose { line: line.id, kind, jokers: jokers as u8 }, improves));
                    }
                }
            }
        }
        offer.filter(|o| o.1).map(|o| o.0)
    }

    /// Every legal exposure on this discard: the closest open line for each size, nearest first.
    pub fn exposures(&self, face: usize) -> Vec<(Claim, i32)> {
        let mut out: Vec<(Claim, i32)> = vec![];
        for kind in 3..=5i32 {
            let jokers = (kind - 1 - self.held[face] as i32).max(0);
            if face == JOKER || jokers > self.held[JOKER] as i32 { continue }
            let mut best: Option<(usize, i32)> = None;
            for (line, ps) in self.layout.lines.iter().enumerate().filter(|(l, _)| !self.card.lines[*l].concealed) {
                for p in ps.iter().filter(|p| p.groups.contains(&(face as u8, kind as u8))) {
                    let d = self.distance_after(face, kind, jokers, p);
                    if d < 15 && best.is_none_or(|b| d < b.1) { best = Some((line, d)) }
                }
            }
            if let Some((line, d)) = best { out.push((Claim::Expose { line, kind: kind as u8, jokers: jokers as u8 }, d)) }
        }
        out.sort_by_key(|o| o.1);
        out
    }

    /// Tiles the target uses every copy of (hints never discard them while others are spare).
    pub fn kept_for_goal(&self) -> u64 {
        let all = &self.layout.lines[self.winning.unwrap_or(self.goal.id)];
        let any = all.iter().any(|p| p.reachable(&self.stock));
        let mut best: Option<(&Assignment, i32)> = None;
        for p in all.iter().filter(|p| !any || p.reachable(&self.stock)) {
            let d = p.distance(&self.hand);
            if best.is_none_or(|b| d < b.1) { best = Some((p, d)) }
        }
        let Some((p, _)) = best else { return 0 };
        let mut kept = 0u64;
        for s in &p.slots {
            let h = self.held[s.face as usize];
            if h > 0 && h <= s.total { kept |= 1 << s.face }
        }
        kept
    }
}
