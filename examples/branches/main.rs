//! Counterfactual self-play. Save only the acting player's public representation.
//! The two continuations start with the same racks and wall and differ in one action.
use any2::{
    any2::Any2,
    any4::{Any4, Profile},
    bot::*,
    card::*,
    game::*,
    student::*,
};
use rayon::prelude::*;
use std::{
    cell::RefCell,
    io::{BufWriter, Write},
    path::Path,
    sync::Arc,
};

struct Choice {
    g: Game,
    seat: usize,
    alternative: Option<Claim>,
    actions: [usize; 2],
    logits: [f32; 2],
    priority: f64,
}
struct Samples {
    rng: Rng,
    draws: Vec<Choice>,
    calls: Vec<Choice>,
}
impl Samples {
    fn save<T: Copy>(
        &mut self,
        g: &Game,
        seat: usize,
        options: &mut [(T, f32)],
        action: impl Fn(T) -> usize,
        expose: Option<fn(T) -> Option<Claim>>,
    ) {
        if options.len() < 2 {
            return;
        }
        options.sort_by(|a, b| b.1.total_cmp(&a.1));
        let other = if options.len() > 2 && self.rng.unit() < 0.2 {
            2
        } else {
            1
        };
        let gap = options[0].1 - options[other].1;
        // Concentrate on contested decisions, while sampling a range of margins.
        if gap > if expose.is_some() { 7. } else { 4. } {
            return;
        }
        let priority = self.rng.unit().max(1e-12).ln() * (1. + gap as f64 * 0.65);
        let (dest, cap) = if expose.is_some() {
            (&mut self.calls, 4)
        } else {
            (&mut self.draws, 6)
        };
        if dest.len() == cap {
            let (i, low) = dest
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.priority.total_cmp(&b.1.priority))
                .unwrap();
            if low.priority >= priority {
                return;
            }
            dest.swap_remove(i);
        }
        dest.push(Choice {
            g: g.clone(),
            seat,
            priority,
            actions: [action(options[0].0), action(options[other].0)],
            alternative: expose.and_then(|f| f(options[other].0)),
            logits: [options[0].1, options[other].1],
        });
    }
}
struct Nets {
    base: Any2,
    pass: Any4,
    discard: Student,
    call: Student,
}
struct Record<'a> {
    nets: &'a Nets,
    samples: RefCell<Samples>,
}
impl Player for Record<'_> {
    fn tuning(&self) -> &Tuning {
        self.nets.base.tuning()
    }
    fn discard(&self, g: &Game, b: &Bot, _: &Players) -> usize {
        let mut scores = self
            .nets
            .discard
            .discards(&g.card, &view(g, g.turn, b, None));
        let face = top(&scores);
        self.samples
            .borrow_mut()
            .save(g, g.turn, &mut scores, |f| f, None);
        b.rack.iter().position(|&f| f as usize == face).unwrap()
    }
    fn claim(&self, g: &Game, s: usize, b: &Bot, _: &Players) -> Option<Claim> {
        let f = g.discards.last()?.1 as usize;
        if let win @ Some(Claim::Win { .. }) = b.claim(f) {
            return win;
        }
        if b.exposures(f).is_empty() {
            return None;
        }
        let mut options = self.nets.call.answers(b, &view(g, s, b, Some(f)), f);
        let chosen = top(&options);
        self.samples
            .borrow_mut()
            .save(g, s, &mut options, answer, Some(|c| c));
        chosen
    }
}
struct Forced<'a>(&'a Tuning, Option<Claim>);
impl Player for Forced<'_> {
    fn tuning(&self) -> &Tuning {
        self.0
    }
    fn claim(&self, _: &Game, _: usize, _: &Bot, _: &Players) -> Option<Claim> {
        self.1
    }
}

#[derive(Default)]
struct Rows {
    discard: Vec<f32>,
    call: Vec<f32>,
    changed: [usize; 2],
}
fn play_game(n: &Nets, card: &Arc<Card>, seed: u64) -> Rows {
    let record = Record {
        nets: n,
        samples: RefCell::new(Samples {
            rng: Rng(seed ^ 0x12ecb139),
            draws: vec![],
            calls: vec![],
        }),
    };
    let mut g = Game::deal(card, seed);
    // Use the same post-Charleston policy in every seat and in both branches.
    if seed % 4 == 0 {
        g.charleston(&[&n.base; 4])
    } else {
        g.charleston(&[&n.pass; 4])
    }
    let result = g.finish(&[&record; 4]);
    let samples = record.samples.into_inner();
    let mut rows = Rows::default();
    let players: Players = [&n.base; 4];
    let t = n.base.tuning();
    for (is_call, positions) in [(false, samples.draws), (true, samples.calls)] {
        for c in positions {
            let mut g = c.g;
            let seat = c.seat;
            // Replaying the unmodified branch must exactly reproduce the
            // recorded payout, including winning priority and joker swaps.
            #[cfg(test)]
            {
                let mut replay = g.clone();
                if is_call {
                    replay.resolve(&players);
                } else {
                    let b = replay.bot(seat, None, t);
                    let first = n.base.discard(&replay, &b, &players);
                    assert_eq!(usize::from(b.rack[first]), c.actions[0]);
                    replay.commitments[seat] = b.committed;
                    replay.after_discard(first, &players);
                }
                assert_eq!(replay.finish(&players), result);
            }
            let (x, danger) = if is_call {
                let face = g.discards.last().unwrap().1;
                let b = g.bot(seat, Some(face), t);
                let x = n.call.head_inputs(
                    card,
                    &view(&g, seat, &b, Some(face as usize)),
                    &[face as usize],
                );
                let forced = Forced(t, c.alternative);
                let mut p = players;
                p[seat] = &forced;
                g.resolve(&p);
                (x, [0., 0.])
            } else {
                let b = g.bot(seat, None, t);
                let x = n
                    .discard
                    .head_inputs(card, &view(&g, seat, &b, None), &c.actions);
                let costs = g.real_cost(&b.held);
                let i = b
                    .rack
                    .iter()
                    .position(|&f| f as usize == c.actions[1])
                    .unwrap();
                g.commitments[seat] = b.committed;
                g.after_discard(i, &players);
                (x, c.actions.map(|f| costs[f] as f32))
            };
            let change = g.finish(&players).money(seat) - result.money(seat);
            rows.changed[is_call as usize] += usize::from(change != 0);
            let out = if is_call {
                &mut rows.call
            } else {
                &mut rows.discard
            };
            out.extend([
                change as f32,
                c.actions[0] as f32,
                c.actions[1] as f32,
                c.logits[0],
                c.logits[1],
                danger[0],
                danger[1],
            ]);
            for hidden in x {
                out.extend(hidden)
            }
        }
    }
    rows
}
fn networks() -> Nets {
    Nets {
        base: Any2::default(),
        pass: Any4::new(Profile::Value, 0),
        discard: Student::read(include_bytes!("../../nets/any2-discard.net")),
        call: Student::read(include_bytes!("../../nets/any2-call.net")),
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut files: Vec<_> = std::fs::read_dir(&args[1])
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let count = args[3].parse::<usize>().unwrap();
    let first = args[4].parse::<u64>().unwrap();
    let dir = Path::new(&args[2]);
    std::fs::create_dir_all(dir).unwrap();
    let file = |s: &str| BufWriter::new(std::fs::File::create(dir.join(s)).unwrap());
    let (mut d, mut a) = (file("discard.bin"), file("call.bin"));
    let n = networks();
    let mut totals = [0usize; 4];
    let start = std::time::Instant::now();
    for (i, chunk) in files.chunks(8).enumerate() {
        let cards: Vec<Arc<Card>> = chunk
            .iter()
            .map(|p| Arc::new(std::fs::read_to_string(p).unwrap().parse().unwrap()))
            .collect();
        let rows: Vec<_> = (0..cards.len() * count)
            .into_par_iter()
            .map(|j| play_game(&n, &cards[j / count], first + ((i * 8) * count + j) as u64))
            .collect();
        for row in rows {
            for (k, v, w, width) in [(0, row.discard, &mut d, 775), (1, row.call, &mut a, 391)] {
                assert_eq!(v.len() % width, 0);
                totals[2 * k] += v.len() / width;
                totals[2 * k + 1] += row.changed[k];
                for num in v {
                    w.write_all(&num.to_le_bytes()).unwrap()
                }
            }
        }
        d.flush().unwrap();
        a.flush().unwrap();
        println!(
            "{} games, discard {} ({} nonzero), call {} ({} nonzero), {:.1}s",
            (i * 8 + chunk.len()) * count,
            totals[0],
            totals[1],
            totals[2],
            totals[3],
            start.elapsed().as_secs_f64()
        );
    }
}

#[test]
fn replay_matches_and_both_kinds_are_exercised() {
    let n = networks();
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let mut seen = [0; 2];
    for seed in 71..83 {
        let r = play_game(&n, &card, seed);
        for (i, rows, width) in [(0, &r.discard, 775), (1, &r.call, 391)] {
            assert_eq!(rows.len() % width, 0);
            for row in rows.chunks_exact(width) {
                assert_ne!(row[1], row[2]);
                assert!(row[3] >= row[4]);
                assert!(row.iter().all(|x| x.is_finite()));
                seen[i] += 1;
            }
        }
    }
    assert!(seen.iter().all(|&n| n > 0));
}
