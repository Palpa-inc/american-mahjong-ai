//! Draw odds: hypergeometric tails for up to eight copies of a face.
//! A line-for-line match of the odds in the Pai app.
use crate::card::*;
use std::sync::OnceLock;

type Tails = [[f64; 10]; 9];
const UNSEEN: usize = 153;
const DRAWS: usize = 27;

fn tails(unseen: usize, draws: usize) -> &'static Tails {
    static TABLE: OnceLock<Vec<Tails>> = OnceLock::new();
    &TABLE.get_or_init(|| {
        let mut all = Vec::with_capacity(UNSEEN * DRAWS);
        for u in 0..UNSEEN { for d in 0..DRAWS { all.push(make_tails(u as i32, d.min(u) as i32)) } }
        all
    })[unseen * DRAWS + draws]
}

fn make_tails(unseen: i32, draws: i32) -> Tails {
    let mut table = [[0.0; 10]; 9];
    let mut exact = [0.0f64; 10];
    exact[0] = 1.0;
    table[0][0] = 1.0;
    for copies in 1..=8i32 {
        if copies > unseen { continue }
        for k in (0..=copies).rev() {
            let den = (unseen - copies + 1) as f64;
            let stay = 1.0 - (draws - k).max(0) as f64 / den;
            let enter = (draws - k + 1).max(0) as f64 / den;
            exact[k as usize] = exact[k as usize] * stay.max(0.0)
                + if k > 0 { exact[k as usize - 1] * enter.min(1.0) } else { 0.0 };
        }
        let mut sum = 0.0;
        for k in (0..=copies as usize).rev() {
            sum += exact[k];
            table[copies as usize][k] = f64::min(1.0, sum);
        }
        table[copies as usize][0] = 1.0;
    }
    table
}

pub struct Odds {
    live: Counts,
    draws: i32,
    tails: &'static Tails,
    offered: [f64; 9],
    unseen: i32,
    fraction: f64,
}

impl Odds {
    /// `known`: the tiles really left in the wall, when somebody looked (only to measure what that is worth).
    pub fn new(held: &Counts, supply: &Counts, wall: i32, known: Option<&Counts>) -> Self {
        let mut live = [0i8; FACES];
        let mut unseen = 0;
        for i in 0..FACES { live[i] = known.map_or(supply[i] - held[i], |k| k[i]); unseen += live[i] as i32 }
        let draws = unseen.min((wall + 3) / 4);
        let fraction = f64::min(1.0, 0.45 * wall as f64 / unseen.max(1) as f64);
        let mut offered = [0.0; 9];
        for c in 1..=8 { offered[c] = offered[c - 1] + (1.0 - offered[c - 1]) * fraction }
        Odds { live, draws, tails: tails(unseen as usize, draws as usize), offered, unseen, fraction }
    }

    fn winning_draw(&self, p: &Assignment, hand: &Levels) -> f64 {
        let mask = p.improving(hand);
        let (mut faces, mut copies) = (mask, 0);
        while faces != 0 {
            copies += self.live[faces.trailing_zeros() as usize] as i32;
            faces &= faces - 1;
        }
        let real = copies - if mask >> JOKER & 1 == 0 { 0 } else { self.live[JOKER] as i32 };
        let mut miss = 1.0;
        for i in 0..copies {
            miss *= (self.unseen - self.draws - i).max(0) as f64 / (self.unseen - i) as f64;
            if i < real { miss *= 1.0 - self.fraction }
        }
        1.0 - miss
    }

    /// Chance to finish this assignment from `hand` after dropping one tile (or none).
    /// May return 0 as soon as the chance is certain to stay below `floor`.
    pub fn completion(&self, p: &Assignment, hand: &Counts, levels: &Levels, drop: Option<usize>, open: bool, floor: f64) -> f64 {
        if self.draws <= 0 { return 0.0 }
        let mut kept = *levels;
        if let Some(f) = drop { kept.set(f, hand[f] as i32 - 1) }
        let naturals = p.natural.missing(&kept);
        let distance = naturals.max(p.total.missing(&kept) - kept.jokers);
        if naturals > self.draws + 1 || distance > self.draws + if open { p.groups.len() as i32 } else { 0 } + 1 { return 0.0 }
        if distance == 1 { return self.winning_draw(p, &kept) }
        let mut deficit = [0.0f64; 16];
        deficit[0] = 1.0;
        let (mut exact_chance, mut final_single, mut largest) = (1.0f64, 0.0f64, 0usize);
        let jokers = hand[JOKER] as usize;
        let budget = jokers + self.live[JOKER] as usize;
        for slot in &p.slots {
            let f = slot.face as usize;
            let held = hand[f] - (drop == Some(f)) as i8;
            let missing = slot.total - held;
            if missing <= 0 { continue }
            let missing = missing as usize;
            let exact = (slot.natural - held).max(0) as usize;
            let copies = self.live[f] as usize;
            let tail = &self.tails[copies];
            if missing == exact {
                let hit = tail[exact];
                let almost = tail[exact - 1] - hit;
                let finish = almost * self.offered[(copies + 1).saturating_sub(exact)] / distance as f64;
                final_single = final_single * hit + exact_chance * finish;
                exact_chance *= hit;
                if exact_chance + final_single <= floor { return 0.0 }
                continue;
            }
            let mut mass = [0.0f64; 8];
            mass[0] = tail[missing];
            for real in exact..missing {
                if real > copies { break }
                let probability = tail[real] - tail[real + 1];
                let call = if open { self.offered[copies - real] } else { 0.0 };
                mass[missing - real] += probability * (1.0 - call);
                mass[missing - real - 1] += probability * call;
            }
            let slots = missing - exact;
            let mut next = [0.0f64; 16];
            for previous in 0..=largest {
                for short in 0..=slots.min(budget - previous) {
                    next[previous + short] += deficit[previous] * mass[short];
                }
            }
            deficit = next;
            largest = budget.min(largest + slots);
        }
        let wild = &self.tails[self.live[JOKER] as usize];
        let mut chance = 0.0;
        for short in 0..=largest { chance += deficit[short] * wild[short.saturating_sub(jokers)] }
        chance * (exact_chance + final_single)
    }
}
