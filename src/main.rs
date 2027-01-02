use any2::{any2::Any2, any3::Any3, any4::Any4, any5::Any5, any6::Any6, any7::Any7, any8::Any8, bot::*, card::*, game::*, rival::Rival};
use rayon::prelude::*;
use std::sync::Arc;

const HELP: &str = "\
any2 discard [any2|any5|any8] \"1D ...\"      what to throw from 14 tiles (default any8)
any2 pass [player] \"1D 1D ...\"        first Charleston pass from 13 or 14 tiles (default any8)
any2 play [deal] [player]             watch four AIs play a hand (default any8)
any2 duel [deals] [first] [a] [b]     a against b, two seats each, every deal played twice with the seats swapped
                                      players: any2, any3, any4, any5, any6, any7, any8, rule, coach, tutor, room

Tiles: 1D-9D dots, 1B-9B bams, 1C-9C craks, E S W N, Red Green Soap, F flower, J joker.
CARD=cards/new1.txt plays another card, one hand a line.";

fn name(f: usize) -> String {
    match f {
        0..=26 => format!("{}{}", f % 9 + 1, ["D", "B", "C"][f / 9]),
        _ => ["E", "S", "W", "N", "Red", "Green", "Soap", "F", "J"][f - 27].into(),
    }
}
fn names(tiles: &[u8]) -> String {
    let mut t = tiles.to_vec();
    t.sort_unstable();
    t.iter().map(|&f| name(f as usize)).collect::<Vec<_>>().join(" ")
}
fn stop(why: &str) -> ! { eprintln!("{why}\n\n{HELP}"); std::process::exit(2) }

fn player(s: &str) -> Box<dyn Player + Sync> {
    match s {
        "any2" => Box::new(Any2::default()),
        "any3" => Box::new(Any3::default()),
        "any4" => Box::new(Any4::default()),
        "any5" => Box::new(Any5::default()),
        "any6" => Box::new(Any6::default()),
        "any7" => Box::new(Any7::default()),
        "any8" => Box::new(Any8::default()),
        "rule" => Box::new(Rule(Default::default())),
        _ => match Rival::parse(s) { Some(r) => Box::new(r), None => stop(&format!("There is no player called {s}.")) },
    }
}

fn rack(text: &str) -> Vec<u8> {
    let hand: Vec<u8> = text.split_whitespace().map(|w| (0..FACES).find(|&f| name(f).eq_ignore_ascii_case(w)).unwrap_or_else(|| stop(&format!("{w} isn't a tile."))) as u8).collect();
    if hand.len() > 14 { stop("A rack holds at most 14 tiles.") }
    let held = count(&hand);
    if let Some(f) = (0..FACES).find(|&f| held[f] > stock()[f]) { stop(&format!("There are only {} of {}.", stock()[f], name(f))) }
    hand
}

fn pass(card: &Arc<Card>, text: &str, ai: &dyn Player) {
    let hand = rack(text);
    if !(13..=14).contains(&hand.len()) { stop("A Charleston rack has 13 or 14 tiles.") }
    let seat = usize::from(hand.len() == 13);
    let mut g = Game::deal(card, 0);
    g.hands[seat] = hand;
    let bot = g.bot(seat, None, ai.tuning());
    let tiles: Vec<_> = ai.pass(&g, seat, &bot, 3).into_iter().map(|i| bot.rack[i]).collect();
    println!("{}", names(&tiles))
}

/// East's first discard, with these 14 tiles and everything else unseen.
fn discard(card: &Arc<Card>, text: &str, ai: Any2) {
    let hand = rack(text);
    if hand.len() != 14 { stop(&format!("That's {} tiles. A hand to discard from has 14.", hand.len())) }
    let mut g = Game::deal(card, 0);
    g.stage = 8;
    g.hands[0] = hand;
    let b = g.bot(0, None, ai.tuning());
    if b.winning.is_some() { return println!("Mahjong!") }
    println!("{} away from the nearest hand", b.best);
    for (f, share) in ai.ranked(&g).into_iter().take(5) { println!("{:>5.1}%  {}", share * 100.0, name(f)) }
}

fn watch(card: &Arc<Card>, seed: u64, ai: &dyn Player) {
    const WHO: [&str; 4] = ["East", "South", "West", "North"];
    let all: Players = [ai; 4];
    let mut g = Game::deal(card, seed);
    g.charleston(&all);
    println!("After the Charleston");
    for s in 0..4 { println!("  {:<6}{}", WHO[s], names(&g.hands[s])) }
    println!();
    while g.result.is_none() {
        let seat = g.turn;
        let Some(i) = g.choose(&all) else { break };
        let tile = g.hands[seat][i] as usize;
        let open: Vec<usize> = g.exposures.iter().map(Vec::len).collect();
        g.after_discard(i, &all);
        print!("{:<6}throws {}", WHO[seat], name(tile));
        for s in 0..4 { if g.exposures[s].len() > open[s] { let e = g.exposures[s].last().unwrap(); print!(", {} calls it for {} of them", WHO[s], e.kind) } }
        println!();
    }
    match g.result {
        Some(Outcome::Win(w)) => {
            println!("\n{} wins {} points with {}", WHO[w.seat], w.total(), card.lines[w.line].spec);
            let shown: Vec<String> = g.exposures[w.seat].iter().map(|e| [vec![name(e.face as usize); (e.kind - e.jokers) as usize], vec!["J".into(); e.jokers as usize]].concat().join(" ")).collect();
            println!("  {}  {}", shown.join(" | "), names(&g.hands[w.seat]));
        }
        _ => println!("\nThe wall ran out"),
    }
}

/// `edge`: points a seat gains on the other side in one hand.
fn duel(card: &Arc<Card>, deals: u64, first: u64, a: &(dyn Player + Sync), b: &(dyn Player + Sync)) {
    let rows: Vec<(f64, [f64; 5])> = (first..first + deals).into_par_iter().map(|seed| {
        let (mut edge, mut n) = (0.0, [0.0; 5]);
        for side in 0..2 {
            let players: Players = std::array::from_fn(|s| if s % 2 == side { a as &dyn Player } else { b });
            let r = play(card, seed, &players).result.unwrap_or(Outcome::Wall);
            for s in 0..4 { edge += r.money(s) as f64 * if s % 2 == side { 0.25 } else { -0.25 } }
            match r {
                Outcome::Win(w) => {
                    n[(w.seat % 2 != side) as usize] += 0.25;
                    if let Some(f) = w.from { n[2 + (f % 2 != side) as usize] += 0.25 }
                }
                Outcome::Wall => n[4] += 0.5,
            }
        }
        (edge, n)
    }).collect();
    let n = deals as f64;
    let mean = rows.iter().map(|r| r.0).sum::<f64>() / n;
    let error = (rows.iter().map(|r| (r.0 - mean).powi(2)).sum::<f64>() / (n - 1.0) / n).sqrt();
    let p = |i: usize| 100.0 * rows.iter().map(|r| r.1[i]).sum::<f64>() / n;
    println!("edge {mean:+.2} ± {error:.2} points a hand   wins {:.1}% vs {:.1}%   threw the winning tile {:.1}% vs {:.1}%   wall {:.1}%", p(0), p(1), p(2), p(3), p(4));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let num = |i: usize, d: u64| arg(i).map_or(d, |s| s.parse().unwrap_or_else(|_| stop(&format!("{s} isn't a number."))));
    let text = std::env::var("CARD").ok().map(|f| std::fs::read_to_string(&f).unwrap_or_else(|e| stop(&format!("{f}: {e}"))));
    let card = Arc::new(match &text { Some(t) => t.parse().unwrap_or_else(|e: String| stop(&e)), None => Card::new(&PAI_CLASSIC) });
    match arg(0) {
        Some("discard") => match arg(1) {
            // any8 throws the first tile as any5 does.
            Some("any5" | "any8") => discard(&card, &args[2..].join(" "), Any5::policy()),
            Some("any2") => discard(&card, &args[2..].join(" "), Any2::default()),
            _ => discard(&card, &args[1..].join(" "), Any5::policy()),
        },
        Some("pass") => match arg(1) {
            Some(who @ ("any2" | "any3" | "any4" | "any5" | "any6" | "any7" | "any8" | "rule")) => pass(&card, &args[2..].join(" "), &*player(who)),
            _ => pass(&card, &args[1..].join(" "), &Any8::default()),
        },
        Some("play") => watch(&card, num(1, 1), &*player(arg(2).unwrap_or("any8"))),
        Some("duel") => duel(&card, num(1, 200).max(2), num(2, 1), &*player(arg(3).unwrap_or("any8")), &*player(arg(4).unwrap_or("rule"))),
        _ => println!("{HELP}"),
    }
}
