//! Produce reproducible Charleston decisions with terminal self-play labels.
//! Hidden racks in these training records never enter the playing policy.
use any2::{
    any2::Any2,
    any3::Any3,
    any4::{Any4, Profile},
    bot::*,
    card::*,
    game::*,
};
use rayon::prelude::*;
use std::{cell::RefCell, fmt::Write, io::Write as _, sync::Arc};

struct Record<'a> {
    policy: &'a dyn Player,
    choices: RefCell<Vec<(usize, u8, Vec<u8>, Vec<u8>)>>,
}
impl Player for Record<'_> {
    fn tuning(&self) -> &Tuning {
        self.policy.tuning()
    }
    fn pass(&self, g: &Game, s: usize, b: &Bot, n: usize) -> Vec<usize> {
        let picks = self.policy.pass(g, s, b, n);
        if n > 0 {
            let mut rack = b.rack.to_vec();
            let mut sent = vec![];
            for &i in picks.iter().rev() {
                sent.push(rack.remove(i));
            }
            self.choices.borrow_mut().push((s, g.stage, rack, sent));
        }
        picks
    }
    fn discard(&self, g: &Game, b: &Bot, p: &Players) -> usize {
        self.policy.discard(g, b, p)
    }
    fn claim(&self, g: &Game, s: usize, b: &Bot, p: &Players) -> Option<Claim> {
        self.policy.claim(g, s, b, p)
    }
}

fn encode(v: &[u8]) -> String {
    v.iter().map(|&x| (b'A' + x) as char).collect()
}
fn run(card: &Arc<Card>, seed: u64, policy: &dyn Player) -> String {
    let record = Record {
        policy,
        choices: RefCell::new(vec![]),
    };
    let mut g = Game::deal(card, seed);
    let all: Players = [&record; 4];
    g.charleston(&all);
    let mut data = String::new();
    let mut rng = Rng(seed ^ 0xf209abd7);
    let mut step = 0;
    let mut at = rng.below(11);
    while g.result.is_none() {
        let Some(i) = g.choose(&all) else { break };
        if step == at {
            // Label for estimating rack membership, sampled before the current discard.
            write!(
                data,
                "T {} {} {}",
                g.turn,
                g.wall.len(),
                encode(&g.hands[g.turn])
            )
            .unwrap();
            for d in 1..4 {
                write!(data, " {}", encode(&g.hands[(g.turn + d) % 4])).unwrap();
            }
            let toss: Vec<u8> = g.discards.iter().flat_map(|&(s, f)| [s, f]).collect();
            write!(data, " {}.", encode(&toss)).unwrap();
            for e in &g.exposures {
                let v: Vec<_> = e.iter().flat_map(|x| [x.face, x.kind, x.jokers]).collect();
                write!(data, " {}.", encode(&v)).unwrap();
            }
            writeln!(data).unwrap();
            at += 11;
        }
        step += 1;
        g.after_discard(i, &all);
    }
    let result = g.result.unwrap();
    let mut win = -1;
    let mut earn = 0;
    let mut assignment = -1;
    if let Outcome::Win(w) = result {
        win = w.seat as i32;
        earn = w.total();
        let held = Levels::of(&count(&g.hands[w.seat]));
        let p = g.layouts[w.seat].lines[w.line]
            .iter()
            .find(|p| p.distance(&held) == 0)
            .unwrap();
        let mut total = [0i8; FACES];
        for x in &p.slots {
            total[x.face as usize] = x.total
        }
        for x in &g.exposures[w.seat] {
            total[x.face as usize] += x.kind as i8
        }
        assignment = card
            .closed
            .lines
            .iter()
            .enumerate()
            .flat_map(|(l, a)| a.iter().map(move |x| (l, x)))
            .position(|(l, x)| {
                l == w.line
                    && x.slots.iter().all(|s| total[s.face as usize] == s.total)
                    && x.natural == p.natural
            })
            .unwrap() as i32;
    }
    writeln!(data, "G {seed} {win} {earn} {assignment}").unwrap();
    for (seat, stage, kept, sent) in record.choices.into_inner() {
        writeln!(data, "P {seat} {stage} {} {}", encode(&kept), encode(&sent)).unwrap();
    }
    data
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let n = a[3].parse::<usize>().unwrap();
    let first = a[4].parse::<u64>().unwrap();
    let mut paths: Vec<_> = std::fs::read_dir(&a[1])
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    paths.sort();
    let (p2, p3) = (Any2::default(), Any3::default());
    let learned = a.get(5).map(|file| {
        let weights = std::fs::read_to_string(file).unwrap();
        [
            Profile::Value,
            Profile::Hybrid,
            Profile::Focused,
            Profile::Broad,
        ]
        .map(|p| Any4::from_weights(p, 0, &weights))
    });
    std::fs::create_dir_all(&a[2]).unwrap();
    let start = std::time::Instant::now();
    // Interleave the card families in each batch.
    for (chunk, files) in paths.chunks(8).enumerate() {
        let cards: Vec<Arc<Card>> = files
            .iter()
            .map(|p| Arc::new(std::fs::read_to_string(p).unwrap().parse().unwrap()))
            .collect();
        let results: Vec<_> = (0..cards.len() * n)
            .into_par_iter()
            .map(|i| {
                let seed = first + (chunk * 8 * n + i) as u64;
                let p: &dyn Player = if let Some(net) = &learned {
                    &net[i % 4]
                } else if i % 4 == 0 {
                    &p2
                } else {
                    &p3
                };
                run(&cards[i / n], seed, p)
            })
            .collect();
        for (i, path) in files.iter().enumerate() {
            let dest = std::path::Path::new(&a[2])
                .join(path.file_name().unwrap())
                .with_extension("games");
            let mut file = std::io::BufWriter::new(std::fs::File::create(dest).unwrap());
            for s in &results[i * n..(i + 1) * n] {
                file.write_all(s.as_bytes()).unwrap()
            }
        }
        eprintln!(
            "{} cards, {} full games in {:.2}s",
            chunk * 8 + files.len(),
            (chunk * 8 + files.len()) * n,
            start.elapsed().as_secs_f64()
        );
    }
}
