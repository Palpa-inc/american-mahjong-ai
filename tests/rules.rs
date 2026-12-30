//! 100 hands played by the app's own code must come out the same here.
use any2::{card::*, game::*};
use std::sync::Arc;

#[test]
fn plays_like_the_app() {
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let rule = Rule(Default::default());
    for row in include_str!("app-hands.txt").lines() {
        let mut parts = row.splitn(5, ' ');
        let mut next = || parts.next().unwrap();
        let (seed, winner, total, discards) = (next().parse().unwrap(), next(), next(), next());
        let g = play(&card, seed, &[&rule; 4]);
        let (w, t) = match g.result { Some(Outcome::Win(w)) => (format!("W{}", w.seat), w.total()), _ => ("-".into(), 0) };
        let d: Vec<String> = g.discards.iter().map(|(s, f)| format!("{s}:{f}")).collect();
        assert_eq!((w.as_str(), t.to_string().as_str(), d.join(",").as_str()), (winner, total, discards), "seed {seed}");
        let money: i32 = (0..4).map(|s| g.result.unwrap().money(s)).sum();
        assert_eq!(money, 0, "seed {seed}");
    }
}

/// Passes, discards and calls like the rule, and notes the step it was asked to pass in.
struct Steps { rule: Rule, seen: std::cell::RefCell<Vec<u8>> }
impl Player for Steps {
    fn tuning(&self) -> &any2::bot::Tuning { self.rule.tuning() }
    fn pass(&self, g: &Game, _: usize, bot: &any2::bot::Bot, n: usize) -> Vec<usize> { self.seen.borrow_mut().push(g.stage); bot.pass(n) }
}


#[test]
fn players_see_the_charleston_step_they_pass_in() {
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let (mut second, mut stopped) = (0, 0);
    for seed in 1..40 {
        let steps = Steps { rule: Rule(Default::default()), seen: Default::default() };
        let all: Players = [&steps; 4];
        let mut g = Game::deal(&card, seed);
        while g.stage < 8 {
            let outside = g.stage;
            g.charleston_step(&all);
            let inside = steps.seen.take();
            if outside == 3 { assert!(inside.is_empty()); if g.stage == 4 { second += 1 } else { assert_eq!(g.stage, 7); stopped += 1 } }
            else { assert_eq!(inside, [outside; 4]); assert_eq!(g.stage, outside + 1) }
        }
    }
    assert!(second > 0 && stopped > 0);
}

/// A table where South waits for `tile` and East is about to throw it.
fn waiting(card: &Arc<Card>, south: &[u8], tile: u8) -> Game {
    let mut g = Game::deal(card, 1);
    g.stage = 8;
    let mut left = stock();
    for &t in south.iter().chain([&tile]) { left[t as usize] -= 1 }
    let mut rest: Vec<u8> = (0..FACES).flat_map(|f| std::iter::repeat_n(f as u8, left[f] as usize)).collect();
    g.hands[1] = south.to_vec();
    for (seat, n) in [(0, 13), (2, 13), (3, 13)] { g.hands[seat] = rest.split_off(rest.len() - n) }
    g.hands[0].push(tile);
    g.wall = rest;
    g
}

/// FF 2222 44 6666 8 in dots, waiting for the second 8.
const SOUTH: [u8; 13] = [34, 34, 1, 1, 1, 1, 3, 3, 5, 5, 5, 5, 7];

#[test]
fn a_rack_that_completes_two_lines_takes_the_better_pay_in_any_order() {
    let rows = ["FF 2222a 44a 6666a 88a X25", "FF 22a 22a 44a 66a 66a 88a C50", "2222a 44a 6666a 88a FF X45"];
    // Without jokers the 45 pays double and beats the 50 of singles and pairs. With one, only lines with sets are left.
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        let card = Arc::new(Card::new(&order.map(|i| rows[i])));
        for (joker, points, double) in [(false, 45, 2), (true, 45, 1)] {
            let mut south = SOUTH;
            if joker { south[2] = JOKER as u8 }
            let mut g = waiting(&card, &south, 7);
            let feared = g.real_loss(0, 1, &any2::bot::count(&g.hands[0]))[7];
            let rule = Rule(Default::default());
            g.after_discard(13, &[&rule; 4]);
            let Some(Outcome::Win(w)) = g.result else { panic!("no win") };
            assert_eq!((w.seat, w.points, w.jokerless), (1, points, double == 2));
            assert_eq!(w.payment(0), points * 2 * double);
            assert_eq!(feared, w.payment(0) as f64, "what the discarder is taught to fear is what it pays");
        }
    }
}

#[test]
fn only_the_first_of_two_winners_is_paid_and_equal_scores_take_the_first() {
    // South and West both wait for the last 8 Dot: South for a 25, West (with two jokers) for the same line.
    let card = Arc::new(Card::new(&["FF 2222a 44a 6666a 88a X25"]));
    let mut south = SOUTH;
    south[2] = JOKER as u8;
    south[3] = JOKER as u8;
    let mut g = waiting(&card, &south, 7);
    let west = [34, 34, 1, 1, 35, 35, 3, 3, 5, 5, 35, 35, 7];
    let mut pool: Vec<u8> = g.hands[0][..13].iter().chain(&g.hands[2]).chain(&g.hands[3]).chain(&g.wall).copied().collect();
    // Two of the 6 Dots South holds become jokers too, so that West can have its own.
    for i in [9, 10] { pool.push(g.hands[1][i]); g.hands[1][i] = 35 }
    for t in west.iter().chain(&[35, 35]) { let i = pool.iter().position(|x| x == t).unwrap(); pool.remove(i); }
    g.hands[2] = west.to_vec();
    g.hands[3] = pool.split_off(pool.len() - 13);
    let east = pool.split_off(pool.len() - 13);
    g.hands[0].splice(..13, east);
    g.wall = pool;
    let held = any2::bot::count(&g.hands[0]);
    assert!(g.real_loss(0, 1, &held)[7] > 0.0 && g.real_loss(0, 2, &held)[7] > 0.0);
    let rule = Rule(Default::default());
    let feared = g.real_cost(&held)[7];
    g.after_discard(13, &[&rule; 4]);
    let Some(Outcome::Win(w)) = g.result else { panic!("no win") };
    assert_eq!((w.seat, w.payment(0) as f64), (1, feared));
    assert_eq!(any2::student::top(&[(1, 0.5), (2, 0.7), (3, 0.7)]), 2);
}

/// An opponent can win with the last copy of a tile that the seat holds itself.
#[test]
fn reach_counts_the_tile_about_to_be_thrown() {
    let card = Arc::new(Card::new(&["FF 2222a 44a 6666a 88a X25"]));
    let mut g = waiting(&card, &SOUTH, 7);
    // The other two 8 Dots are gone, so only the one in the rack of East completes the line.
    for s in [0, 2, 3] { for t in g.hands[s].iter_mut().take(13).filter(|t| **t == 7) { *t = 27 } }
    g.wall.retain(|&t| t != 7);
    g.discards = vec![(2, 7), (3, 7)];
    let can = |reach: bool| {
        let t = any2::bot::Tuning { reach, ..Default::default() };
        let v = any2::student::view(&g, 0, &g.bot(0, None, &t), None);
        (0..v.way.len() / any2::student::WAY).filter(|n| v.way[n * any2::student::WAY + 7] > 0.0).count()
    };
    assert!(can(true) > can(false), "{} {}", can(true), can(false));
}
