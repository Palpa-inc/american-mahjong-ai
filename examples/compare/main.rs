//! Reproducible head-to-head benchmark. Compare on synthetic cards by default,
//! or pass a card file or directory last. See README for columns and seeds.
mod cards;
use any2::{
    any2::Any2,
    any3::Any3,
    any4::{Any4, Profile},
    any5::Any5,
    card::Card,
    game::*,
};
use rayon::prelude::*;
use std::{path::Path, sync::Arc};

#[derive(Clone, Copy, Default)]
struct Row {
    edge: f64,
    wins: [f64; 2],
    feed: [f64; 2],
    wall: f64,
}

fn deal(card: &Arc<Card>, seed: u64, solo: bool, a: &dyn Player, b: &dyn Player) -> Row {
    let mut row = Row::default();
    let rounds = if solo { 4 } else { 2 };
    // Four challenger seat-hands per deal in either format.
    let shares = [0.25, if solo { 1. / 12. } else { 0.25 }];
    for seat in 0..rounds {
        let side = |s: usize| usize::from(s % rounds != seat);
        let players: Players = std::array::from_fn(|s| [a, b][side(s)]);
        let result = play(card, seed, &players).result.expect("hand must finish");
        for s in 0..4 {
            let i = side(s);
            row.edge += result.money(s) as f64 * shares[i] * if i == 0 { 1. } else { -1. };
        }
        match result {
            Outcome::Win(w) => {
                let i = side(w.seat);
                row.wins[i] += shares[i];
                if let Some(s) = w.from {
                    row.feed[side(s)] += shares[side(s)]
                }
            }
            Outcome::Wall => row.wall += 1. / rounds as f64,
        }
    }
    row
}

fn from_files(path: &Path) -> Vec<(&'static str, Card)> {
    let mut paths = if path.is_dir() {
        std::fs::read_dir(path)
            .expect("could not list card directory")
            .map(|e| e.expect("could not read directory entry").path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "txt"))
            .collect::<Vec<_>>()
    } else {
        vec![path.to_path_buf()]
    };
    paths.sort();
    assert!(!paths.is_empty(), "no .txt cards found");
    paths
        .into_iter()
        .map(|p| {
            let text =
                std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let card = text
                .parse()
                .unwrap_or_else(|e: String| panic!("{}: {e}", p.display()));
            ("file", card)
        })
        .collect()
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let num = |i: usize, default: u64| {
        args.get(i).map_or(default, |s| {
            s.parse().expect("expected a non-negative integer")
        })
    };
    let n = num(0, 100);
    let first = num(1, 50000000);
    let generator_seed = num(2, 900001);
    let batches = num(3, 8) as usize;
    let solo = match args.get(4).map(String::as_str) {
        Some("solo") => true,
        None | Some("pairs") => false,
        _ => panic!("choose pairs or solo"),
    };
    assert!(n >= 2 && batches >= 1);
    let cards = if let Some(path) = args.get(5) {
        from_files(Path::new(path))
    } else {
        cards::generate(generator_seed, batches)
    };
    let b: Box<dyn Player + Sync> = match std::env::var("OPPONENT").as_deref() {
        Err(_) | Ok("any2") => Box::new(Any2::default()),
        Ok("any4") => Box::new(Any4::default()),
        _ => panic!("choose any2 or any4 as OPPONENT"),
    };
    let variant = std::env::var("CHALLENGER").unwrap_or_else(|_| "any3".into());
    let worlds = std::env::var("WORLDS")
        .ok()
        .map_or(0, |v| v.parse().unwrap());
    let candidate = |profile| match std::env::var("MODEL") {
        Ok(f) => Any4::from_weights(
            profile,
            worlds,
            &std::fs::read_to_string(f).expect("model file"),
        ),
        Err(_) => Any4::new(profile, worlds),
    };
    let a: Box<dyn Player + Sync> = match variant.as_str() {
        "any2" => Box::new(Any2::default()),
        "any3" => Box::new(Any3::default()),
        "any4" => Box::new(Any4::default()),
        "any5" => Box::new(Any5::default()),
        "any6" => Box::new(any2::any6::Any6::default()),
        "any7" => Box::new(any2::any7::Any7::default()),
        "any8" => Box::new(any2::any8::Any8::default()),
        "finetuned" => {
            let load =
                |name| std::fs::read(std::env::var(name).expect(name)).expect("policy network");
            Box::new(Any4::with_policy(Any2::with_networks(
                &load("DISCARD_NET"),
                &load("CALL_NET"),
            )))
        }
        "value" => Box::new(candidate(Profile::Value)),
        "focused" => Box::new(candidate(Profile::Focused)),
        "broad" => Box::new(candidate(Profile::Broad)),
        "hybrid" => Box::new(candidate(Profile::Hybrid)),
        _ => panic!("unknown challenger"),
    };
    println!("card,family,ways,first,deals,edge,se,wins_a,wins_b,feed_a,feed_b,wall");
    let mut edges = Vec::new();
    let mut wins = [0.; 2];
    for (i, (family, card)) in cards.into_iter().enumerate() {
        let start = first + i as u64 * n;
        let card = Arc::new(card);
        let rows: Vec<_> = (start..start + n)
            .into_par_iter()
            .map(|seed| deal(&card, seed, solo, &*a, &*b))
            .collect();
        let mean = |f: fn(&Row) -> f64| rows.iter().map(f).sum::<f64>() / n as f64;
        let edge = mean(|r| r.edge);
        edges.push(edge);
        wins[0] += mean(|r| r.wins[0]);
        wins[1] += mean(|r| r.wins[1]);
        let se =
            (rows.iter().map(|r| (r.edge - edge).powi(2)).sum::<f64>() / (n - 1) as f64 / n as f64)
                .sqrt();
        let ways: usize = card.closed.lines.iter().map(Vec::len).sum();
        println!(
            "{i},{family},{ways},{start},{n},{edge:.6},{se:.6},{:.8},{:.8},{:.8},{:.8},{:.8}",
            mean(|r| r.wins[0]),
            mean(|r| r.wins[1]),
            mean(|r| r.feed[0]),
            mean(|r| r.feed[1]),
            mean(|r| r.wall)
        );
    }
    let count = edges.len() as f64;
    if count > 1. {
        // Estimate the overall SE across independent card means.
        let edge = edges.iter().sum::<f64>() / count;
        let se =
            (edges.iter().map(|d| (d - edge).powi(2)).sum::<f64>() / (count - 1.) / count).sqrt();
        eprintln!(
            "{} cards, edge {edge:+.3} ± {se:.3}, wins {:.3}% vs {:.3}%, positive on {} cards",
            edges.len(),
            100. * wins[0] / count,
            100. * wins[1] / count,
            edges.iter().filter(|&&e| e > 0.).count()
        );
    }
}

#[test]
fn rotating_identical_players_cancels_every_deal() {
    let ai = Any3::default();
    let card = Arc::new(Card::new(&any2::card::PAI_CLASSIC));
    for solo in [false, true] {
        for seed in 0..3 {
            let r = deal(&card, seed, solo, &ai, &ai);
            assert!(r.edge.abs() < 1e-10);
            assert!((r.wins[0] - r.wins[1]).abs() < 1e-10);
            assert!((4. * r.wins[0] + r.wall - 1.).abs() < 1e-10);
        }
    }
}
