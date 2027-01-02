//! Rules and flow of a hand: deal, Charleston, draws, claims, joker swaps, payment.
use crate::bot::*;
use crate::card::*;
use std::sync::Arc;

/// SplitMix64, and Swift's shuffle on top, so a seed deals the same tiles as the app.
#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    #[inline]
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        let mut m = self.next() as u128 * n as u128;
        if (m as u64) < n {
            let t = n.wrapping_neg() % n;
            while (m as u64) < t { m = self.next() as u128 * n as u128 }
        }
        (m >> 64) as u64
    }
    pub fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        let n = v.len();
        for i in 0..n.saturating_sub(1) { v.swap(i, i + self.below((n - i) as u64) as usize) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Exposure { pub face: u8, pub kind: u8, pub jokers: u8 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Win { pub seat: usize, pub line: usize, pub from: Option<usize>, pub jokerless: bool, pub points: i32 }

impl Win {
    pub fn payment(&self, payer: usize) -> i32 {
        if payer == self.seat { return 0 }
        let double = self.from.is_none() || self.from == Some(payer);
        self.points * if double { 2 } else { 1 } * if self.jokerless { 2 } else { 1 }
    }
    pub fn total(&self) -> i32 { (0..4).map(|p| self.payment(p)).sum() }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome { Win(Win), Wall }

impl Outcome {
    pub fn money(&self, seat: usize) -> i32 {
        match self {
            Outcome::Win(w) if w.seat == seat => w.total(),
            Outcome::Win(w) => -w.payment(seat),
            Outcome::Wall => 0,
        }
    }
}

/// Decides for a seat. Defaults are the rule bot.
pub trait Player {
    /// Request the public action log from the first discard onward.
    fn needs_history(&self) -> bool { false }
    fn tuning(&self) -> &Tuning;
    /// Pure policies may skip calls that cannot change the result.
    /// Observers and training recorders must still receive every callback.
    fn pure_claims(&self) -> bool { false }
    /// Takes every exposed joker it can, not only the ones the rule finds useful.
    fn greedy_swaps(&self) -> bool { false }
    /// Rack indices to pass in the Charleston, ascending.
    fn pass(&self, _game: &Game, _seat: usize, bot: &Bot, count: usize) -> Vec<usize> { bot.pass(count) }
    fn discard(&self, game: &Game, bot: &Bot, _players: &Players) -> usize { game.rule_discard(bot) }
    fn claim(&self, game: &Game, _seat: usize, bot: &Bot, _players: &Players) -> Option<Claim> { bot.claim(game.discards.last()?.1 as usize) }
}
pub type Players<'a> = [&'a dyn Player; 4];

pub struct Rule(pub Tuning);
impl Player for Rule { fn tuning(&self) -> &Tuning { &self.0 } }

/// Public event after Charleston. No hidden tiles, losing claims or private votes.
/// Fields: event (0 discard, 1 unclaimed draw, 2 expose, 3 swap), actor,
/// source seat (actor if none), face (FACES for a draw), group size, joker count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicEvent(pub [u8; 6]);

#[derive(Clone)]
pub struct Game {
    /// Opt-in record, distinct from the unclaimed discards used to count supply.
    pub history: Option<Vec<PublicEvent>>,
    pub card: Arc<Card>,
    pub hands: [Vec<u8>; 4],
    pub exposures: [Vec<Exposure>; 4],
    pub layouts: [Arc<Layout>; 4],
    pub commitments: [Option<usize>; 4],
    pub styles: [u64; 4],
    pub discards: Vec<(u8, u8)>,
    pub wall: Vec<u8>,
    pub turn: usize,
    pub from: Option<usize>,
    pub result: Option<Outcome>,
    pub calls: u32,
    /// Charleston step: 0-2 first, 3 vote, 4-6 second, 7 courtesy, 8 done.
    pub stage: u8,
}

impl Game {
    fn record(&mut self, event: [u8; 6]) {
        if let Some(h) = &mut self.history { h.push(PublicEvent(event)) }
    }

    pub fn deal(card: &Arc<Card>, seed: u64) -> Self {
        let mut rng = Rng(seed);
        let mut wall: Vec<u8> = (0..FACES as u8).flat_map(|f| std::iter::repeat_n(f, stock()[f as usize] as usize)).collect();
        rng.shuffle(&mut wall);
        let styles = [rng.next(), rng.next(), rng.next(), rng.next()];
        let mut hands: [Vec<u8>; 4] = std::array::from_fn(|_| Vec::with_capacity(16));
        for _ in 0..13 { for h in &mut hands { h.push(wall.pop().unwrap()) } }
        hands[0].push(wall.pop().unwrap());
        Game { history: None, card: card.clone(), hands, exposures: Default::default(), layouts: std::array::from_fn(|_| card.closed.clone()),
               commitments: [None; 4], styles, discards: Vec::with_capacity(104), wall, turn: 0, from: None, result: None, calls: 0, stage: 0 }
    }

    /// Everything a seat cannot rule out: the full set minus discards and exposures. Includes its own rack.
    pub fn wall_counts(&self) -> Counts {
        let mut c = [0; FACES];
        for &t in &self.wall { c[t as usize] += 1 }
        c
    }

    pub fn supply(&self) -> Counts {
        let mut s = stock();
        for &(_, f) in &self.discards { s[f as usize] -= 1 }
        for g in self.exposures.iter().flatten() {
            s[g.face as usize] -= (g.kind - g.jokers) as i8;
            s[JOKER] -= g.jokers as i8;
        }
        s
    }

    pub fn bot<'a>(&'a self, seat: usize, offered: Option<u8>, t: &'a Tuning) -> Bot<'a> {
        let mut supply = self.supply();
        if let Some(f) = offered { supply[f as usize] += 1 }
        Bot::new(&self.card, &self.layouts[seat], &self.hands[seat], supply, self.styles[seat],
                 !self.exposures[seat].is_empty(), self.commitments[seat], self.wall.len() as i32, t)
    }

    /// As in the app, looking at a position can lock the seat onto a line.
    fn look(&mut self, seat: usize, t: &Tuning) { self.commitments[seat] = if t.open { None } else { self.bot(seat, None, t).committed } }

    fn danger(&self, seat: usize) -> u64 {
        if self.wall.len() >= 20 { return 0 }
        (0..4).filter(|&o| o != seat).flat_map(|o| &self.exposures[o]).fold(0, |m, g| m | 1 << g.face)
    }

    pub fn feed(&self, bot: &Bot, seat: usize) -> [f64; FACES] {
        let mut others = (0..4).filter(|&o| o != seat).map(|o| {
            let g = &self.exposures[o];
            Opponent { layout: &self.layouts[o], groups: g.len(), concealed: 13 - g.iter().map(|e| e.kind as i32).sum::<i32>() }
        });
        let others: [Opponent; 3] = std::array::from_fn(|_| others.next().unwrap());
        bot.feed_loss(&others, &self.discards[self.discards.len().saturating_sub(16)..])
    }

    /// The finished line that pays the seat most, and whether it pays double for having no joker.
    /// Of equal ones, the first on the card. None: the rack is not complete.
    pub fn best_line(&self, seat: usize, rack: &Levels) -> Option<(usize, bool)> {
        let clean = rack.jokers == 0 && self.exposures[seat].iter().all(|e| e.jokers == 0);
        self.layouts[seat].lines.iter().enumerate()
            .filter(|(_, ps)| ps.iter().any(|p| p.distance(rack) == 0))
            .map(|(l, _)| (l, clean && self.card.lines[l].has_set))
            .min_by_key(|&(l, double)| -self.card.lines[l].points * if double { 2 } else { 1 })
    }

    /// What the seat would really pay `other` for each of its tiles: opponents' hidden hands are looked at.
    pub fn real_loss(&self, seat: usize, other: usize, held: &Counts) -> [f64; FACES] {
        let mut loss = [0.0; FACES];
        let mut hand = [0; FACES];
        for &t in &self.hands[other] { hand[t as usize] += 1 }
        for f in (0..JOKER).filter(|&f| held[f] > 0) {
            hand[f] += 1;
            let levels = Levels::of(&hand);
            if let Some((line, jokerless)) = self.best_line(other, &levels) {
                let w = Win { seat: other, line, from: Some(seat), jokerless, points: self.card.lines[line].points };
                loss[f] = w.payment(seat) as f64;
            }
            hand[f] -= 1;
        }
        debug_assert!(seat != other);
        loss
    }

    /// What the seat to play would really pay for each of its tiles. When several opponents can win, only the
    /// first in turn order takes it, as in `resolve`.
    pub fn real_cost(&self, held: &Counts) -> [f64; FACES] {
        let mut cost = [0.0; FACES];
        for other in (1..4).map(|n| (self.turn + n) % 4) {
            for (c, loss) in cost.iter_mut().zip(self.real_loss(self.turn, other, held)) { if *c == 0.0 { *c = loss } }
        }
        cost
    }

    pub fn rule_discard(&self, bot: &Bot) -> usize { self.rule_discard_with(bot, &self.feed(bot, self.turn)) }

    /// `feed`: money each tile is expected to cost if it is thrown now.
    pub fn rule_discard_with(&self, bot: &Bot, feed: &[f64; FACES]) -> usize {
        // East is the app's player seat: its hints keep the tiles of the shown target.
        let keep = if self.turn == 0 && !bot.t.free_east { bot.kept_for_goal() } else { 0 };
        bot.discard(feed, keep, self.danger(self.turn))
    }

    /// The rule's options for the seat to play, best first.
    pub fn rule_options(&self, bot: &Bot) -> Vec<Option_> { self.rule_options_with(bot, &self.feed(bot, self.turn)) }

    pub fn rule_options_with(&self, bot: &Bot, feed: &[f64; FACES]) -> Vec<Option_> {
        let mut o = bot.options(feed, 0);
        o.sort_by(|a, b| b.net.total_cmp(&a.net));
        o
    }

    fn pass(&mut self, offset: usize, counts: [usize; 4], players: &Players) {
        // Everyone chooses before a tile moves: a player that deals the hidden tiles again must find them all.
        let picks: [Vec<usize>; 4] = std::array::from_fn(|seat| {
            let bot = self.bot(seat, None, players[seat].tuning());
            let (picks, committed) = (players[seat].pass(self, seat, &bot, counts[seat]), bot.committed);
            self.commitments[seat] = committed;
            picks
        });
        let packets: [Vec<u8>; 4] = std::array::from_fn(|seat| picks[seat].iter().map(|&i| self.hands[seat][i]).collect());
        for seat in 0..4 { for &i in picks[seat].iter().rev() { self.hands[seat].remove(i); } }
        for seat in 0..4 { self.hands[(seat + offset) % 4].extend(&packets[seat]) }
        self.look(0, players[0].tuning());
    }

    pub fn charleston(&mut self, players: &Players) {
        if self.stage == 0 { self.look(0, players[0].tuning()) }
        while self.stage < 8 { self.charleston_step(players) }
    }

    pub fn charleston_step(&mut self, players: &Players) {
        // Players see the step they are passing in; it moves on when all have passed.
        let stage = self.stage;
        let mut next = stage + 1;
        match stage {
            0..=2 => self.pass(stage as usize + 1, [3; 4], players),
            4..=6 => self.pass(7 - stage as usize, [3; 4], players),
            3 => for seat in 0..4 {
                let t = players[seat].tuning();
                let bot = self.bot(seat, None, t);
                let (yes, committed) = (bot.best > t.second_above, bot.committed);
                self.commitments[seat] = committed;
                if !yes { next = 7; break }
            },
            _ => {
                let mut wish = [0; 4];
                for seat in [0, 1, 3] {
                    let bot = self.bot(seat, None, players[seat].tuning());
                    let (n, committed) = (bot.courtesy(), bot.committed);
                    wish[seat] = n;
                    self.commitments[seat] = committed;
                }
                let side = wish[1].min(wish[3]);
                self.pass(2, [wish[0], side, wish[0], side], players);
            }
        }
        self.stage = next;
    }

    fn win(&mut self, seat: usize) {
        let (line, jokerless) = self.best_line(seat, &Levels::of(&count(&self.hands[seat]))).expect("a complete hand");
        self.result = Some(Outcome::Win(Win { seat, line, from: self.from, jokerless, points: self.card.lines[line].points }));
    }

    /// Mah Jongg or joker swaps, then the discard the seat wants (None: the hand is over).
    pub fn choose(&mut self, players: &Players) -> Option<usize> {
        let (seat, t) = (self.turn, players[self.turn].tuning());
        loop {
            let bot = self.bot(seat, None, t);
            let (winning, committed) = (bot.winning, bot.committed);
            let mut swap = None;
            if winning.is_none() {
                'find: for owner in 0..4 {
                    for (i, g) in self.exposures[owner].iter().enumerate() {
                        if g.jokers > 0 && bot.held[g.face as usize] > 0 && (players[seat].greedy_swaps() || bot.improves_by_exchanging(g.face as usize)) {
                            swap = Some((owner, i));
                            break 'find;
                        }
                    }
                }
            }
            let index = (winning.is_none() && swap.is_none()).then(|| players[seat].discard(self, &bot, players));
            self.commitments[seat] = committed;
            if winning.is_some() { self.win(seat); return None }
            let Some((owner, i)) = swap else { return index };
            let face = self.exposures[owner][i].face;
            let k = self.hands[seat].iter().position(|&t| t == face).unwrap();
            self.hands[seat][k] = JOKER as u8;
            self.exposures[owner][i].jokers -= 1;
            self.record([3, seat as u8, owner as u8, face, self.exposures[owner][i].kind, 1]);
            self.from = None;
        }
    }

    /// Discards, lets the others claim, and moves to the next seat to play.
    pub fn after_discard(&mut self, index: usize, players: &Players) {
        self.toss(index, players);
        self.resolve(players);
    }

    pub fn toss(&mut self, index: usize, players: &Players) {
        if self.history.is_none() && self.calls == 0 && self.discards.is_empty()
            && players.iter().any(|p| p.needs_history()) {
            self.history = Some(Vec::with_capacity(200));
        }
        let seat = self.turn;
        let face = self.hands[seat].remove(index);
        self.discards.push((seat as u8, face));
        self.record([0, seat as u8, seat as u8, face, 0, 0]);
        if seat == 0 { self.look(0, players[0].tuning()) }
    }

    /// Claims on the last discard, or the next draw.
    pub fn resolve(&mut self, players: &Players) {
        let (seat, face) = (self.turn, self.discards.last().unwrap().1);
        let mut taken: Option<(usize, Claim)> = None;
        for offset in 1..4 {
            let s = (seat + offset) % 4;
            let t = players[s].tuning();
            if t.open && players[s].pure_claims() {
                self.commitments[s] = None;
                if face as usize == JOKER || matches!(taken, Some((_, Claim::Win { .. }))) { continue }
                // Only a win can beat a prior call. With fewer than two
                // matching tiles (including jokers) no exposure is legal.
                let mut hand = count(&self.hands[s]);
                if taken.is_some() || hand[face as usize] + hand[JOKER] < 2 {
                    hand[face as usize] += 1;
                    let added = Levels::of(&hand);
                    // A winning assignment is necessarily reachable since
                    // supply includes the offered tile and the whole rack.
                    if let Some(line) = self.layouts[s].lines.iter().position(|ps|
                        ps.iter().any(|p| p.distance(&added) == 0)) {
                        taken = Some((s, Claim::Win { line }));
                    }
                    continue
                }
            }
            let bot = self.bot(s, Some(face), t);
            let (committed, claim) = (bot.committed, players[s].claim(self, s, &bot, players));
            self.commitments[s] = committed;
            if let Some(c) = claim {
                let wins = matches!(c, Claim::Win { .. });
                match taken {
                    None => taken = Some((s, c)),
                    Some((_, Claim::Expose { .. })) if wins => taken = Some((s, c)),
                    _ => {}
                }
            }
        }
        match taken {
            Some((s, c)) => self.take(s, c),
            None => {
                let Some(next) = self.wall.pop() else { self.result = Some(Outcome::Wall); return };
                self.turn = (seat + 1) % 4;
                self.hands[self.turn].push(next);
                self.record([1, self.turn as u8, self.turn as u8, FACES as u8, 0, 0]);
                self.from = None;
            }
        }
        if self.turn == 0 && self.result.is_none() { self.look(0, players[0].tuning()) }
    }

    fn take(&mut self, seat: usize, claim: Claim) {
        let (discarder, face) = self.discards.pop().unwrap();
        self.from = Some(discarder as usize);
        self.turn = seat;
        match claim {
            Claim::Win { .. } => { self.hands[seat].push(face); self.win(seat) }
            Claim::Expose { line, kind, jokers } => {
                for t in std::iter::repeat_n(face, (kind - 1 - jokers) as usize).chain(std::iter::repeat_n(JOKER as u8, jokers as usize)) {
                    let i = self.hands[seat].iter().position(|&x| x == t).unwrap();
                    self.hands[seat].remove(i);
                }
                self.exposures[seat].push(Exposure { face, kind, jokers });
                self.layouts[seat] = Arc::new(self.card.after(&self.layouts[seat], face, kind));
                self.commitments[seat] = Some(line);
                self.calls += 1;
                self.record([2, seat as u8, discarder, face, kind, jokers]);
            }
        }
    }

    pub fn step(&mut self, players: &Players) {
        if let Some(index) = self.choose(players) { self.after_discard(index, players) }
    }

    pub fn finish(&mut self, players: &Players) -> Outcome {
        self.charleston(players);
        for _ in 0..600 {
            if let Some(r) = self.result { return r }
            self.step(players);
        }
        Outcome::Wall
    }

    /// Deals the tiles `seat` cannot see again at random.
    pub fn redeal(&mut self, seat: usize, rng: &mut Rng) {
        for o in (0..4).filter(|&o| o != seat) { self.wall.append(&mut self.hands[o].clone()) }
        self.wall.sort_unstable();   // so the result does not depend on where the tiles really are
        rng.shuffle(&mut self.wall);
        for o in (0..4).filter(|&o| o != seat) {
            let n = self.hands[o].len();
            let at = self.wall.len() - n;
            self.hands[o] = self.wall.split_off(at);
            // What it is playing for is hidden too.
            self.commitments[o] = None;
            self.styles[o] = rng.next();
        }
    }
}

pub fn play(card: &Arc<Card>, seed: u64, players: &Players) -> Game {
    let mut g = Game::deal(card, seed);
    g.finish(players);
    g
}
