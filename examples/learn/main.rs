//! Fit the two shared logistic heads on completed self-play games only.
//! Downsample non-winning assignments, then correct the log odds at export.
use any2::{any4::features::*, bot::count, card::*, game::*};
use rayon::prelude::*;
use std::{path::Path, sync::Arc};
const NEG: u64 = 32;
struct Example<const N: usize> {
    x: [f32; N],
    y: f32,
    weight: f32,
}
#[derive(Default)]
struct Data {
    pass: Vec<Example<PASS>>,
    hidden: Vec<Example<HIDDEN>>,
    games: usize,
    packets: usize,
}
fn decode(t: &str) -> Vec<u8> {
    t.trim_end_matches('.').bytes().map(|v| v - b'A').collect()
}
fn load(path: &Path, games: &Path, seed: u64) -> Data {
    let card = Arc::new(
        std::fs::read_to_string(path)
            .unwrap()
            .parse::<Card>()
            .unwrap(),
    );
    let text = std::fs::read_to_string(
        games
            .join(path.file_name().unwrap())
            .with_extension("games"),
    )
    .unwrap();
    let mut data = Data::default();
    let mut rng = Rng(seed);
    let mut winner = -1;
    let mut price = 0f32;
    let mut target = -1;
    let ways: Vec<_> = card
        .closed
        .lines
        .iter()
        .enumerate()
        .flat_map(|(i, ps)| ps.iter().map(move |p| (i, p)))
        .collect();
    let meta: Vec<_> = (0..8).map(|st| Context::new(&card.closed, st)).collect();
    for row in text.lines() {
        let w: Vec<_> = row.split_whitespace().collect();
        match w[0] {
            "G" => {
                data.games += 1;
                winner = w[2].parse().unwrap();
                price = w[3].parse::<f32>().unwrap() / 150.;
                target = w[4].parse().unwrap();
            }
            "P" => {
                let seat = w[1].parse::<i32>().unwrap();
                let context = &meta[w[2].parse::<usize>().unwrap()];
                let h = count(&decode(w[3]));
                data.packets += 1;
                for (i, &(line, p)) in ways.iter().enumerate() {
                    let positive = seat == winner && target == i as i32;
                    if !positive && rng.below(NEG) != 0 {
                        continue;
                    }
                    data.pass.push(Example {
                        x: context.features(p, &card.lines[line], &h),
                        y: if positive { 1. } else { 0. },
                        weight: if positive { price } else { 1. },
                    });
                }
            }
            "T" => {
                let mut g = Game::deal(&card, 0);
                g.turn = w[1].parse().unwrap();
                g.wall.truncate(w[2].parse().unwrap());
                g.discards = decode(w[7]).chunks_exact(2).map(|v| (v[0], v[1])).collect();
                for s in 0..4 {
                    for e in decode(w[8 + s]).chunks_exact(3) {
                        g.exposures[s].push(Exposure {
                            face: e[0],
                            kind: e[1],
                            jokers: e[2],
                        });
                        g.layouts[s] = Arc::new(card.after(&g.layouts[s], e[0], e[1]));
                    }
                }
                let held = count(&decode(w[3]));
                let supply = g.supply();
                let unseen: Counts = std::array::from_fn(|f| supply[f] - held[f]);
                let offset = 1 + rng.below(3) as usize;
                let inputs = membership(&g, (g.turn + offset) % 4, &unseen);
                let truth = count(&decode(w[3 + offset]));
                // Random face samples. The binomial likelihood counts physical copies.
                for _ in 0..4 {
                    let f = rng.below(FACES as u64) as usize;
                    if unseen[f] > 0 {
                        data.hidden.push(Example {
                            x: inputs[f],
                            y: truth[f] as f32 / unseen[f] as f32,
                            weight: unseen[f] as f32,
                        });
                    }
                }
            }
            _ => panic!("bad record"),
        }
    }
    data
}
fn fit<const N: usize>(title: &str, rows: &[&Example<N>], epochs: usize) -> Vec<f32> {
    let mut rng = Rng(7087);
    let mut order: Vec<_> = (0..rows.len()).collect();
    let mut w = vec![0f32; N + 1];
    let mut m = w.clone();
    let mut v = w.clone();
    let mut grad = w.clone();
    let mut tick = 0i32;
    for epoch in 0..epochs {
        rng.shuffle(&mut order);
        let mut loss = 0f64;
        let mut denom = 0.;
        let eta = 0.018 * (1. - epoch as f32 / epochs as f32);
        for batch in order.chunks(512) {
            grad.fill(0.);
            for &i in batch {
                let e = rows[i];
                let pred = sigmoid(logit(&w, &e.x));
                let d = e.weight * (pred - e.y);
                grad[0] += d;
                for (g, &x) in grad[1..].iter_mut().zip(&e.x) {
                    *g += d * x;
                }
                loss -= (e.weight
                    * (e.y * pred.max(1e-9).ln() + (1. - e.y) * (1. - pred).max(1e-9).ln()))
                    as f64;
                denom += e.weight as f64;
            }
            tick += 1;
            let rate = eta * (1. - 0.999f32.powi(tick)).sqrt() / (1. - 0.9f32.powi(tick));
            for j in 0..=N {
                let g = grad[j] / batch.len() as f32 + if j == 0 { 0. } else { 0.00002 * w[j] };
                m[j] = 0.9 * m[j] + 0.1 * g;
                v[j] = 0.999 * v[j] + 0.001 * g * g;
                w[j] -= rate * m[j] / (v[j].sqrt() + 1e-7);
            }
        }
        eprintln!(
            "{title} epoch {} weighted training log loss {:.6}",
            epoch + 1,
            loss / denom
        );
    }
    w
}
// Score held-out self-play without optimizing or updating either head. Compute
// Brier scores per physical copy, plus weighted log loss on sampled ways.
fn evaluate(path: &str, passes: &[&Example<PASS>], hidden: &[&Example<HIDDEN>]) {
    let w: Vec<f32> = std::fs::read_to_string(path)
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(w.len(), WEIGHTS);
    let mut baseline = 0.;
    let mut model = 0.;
    let mut total = 0.;
    for e in hidden {
        let loss = |p: f32| f64::from(e.weight * (e.y * (1. - p).powi(2) + (1. - e.y) * p * p));
        baseline += loss(sigmoid(e.x[0]));
        model += loss(sigmoid(logit(&w[OFFSET..], &e.x)));
        total += f64::from(e.weight);
    }
    println!(
        "{path} occupancy Brier {:.6} vs uniform {:.6} over {total:.0} copies",
        model / total,
        baseline / total
    );
    let mut loss = 0.;
    let mut denom = 0.;
    for e in passes {
        let pred = sigmoid(logit(&w, &e.x) + (NEG as f32).ln());
        loss -= f64::from(
            e.weight * (e.y * pred.max(1e-9).ln() + (1. - e.y) * (1. - pred).max(1e-9).ln()),
        );
        denom += f64::from(e.weight);
    }
    println!(
        "{path} sampled weighted held-out packet log loss {:.6}",
        loss / denom
    );
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    let mut files: Vec<_> = std::fs::read_dir(&a[1])
        .unwrap()
        .map(|x| x.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let parts: Vec<_> = files
        .par_iter()
        .enumerate()
        .map(|(j, path)| load(path, Path::new(&a[2]), 6654 + j as u64))
        .collect();
    let passes: Vec<_> = parts.iter().flat_map(|d| d.pass.iter()).collect();
    let hidden: Vec<_> = parts.iter().flat_map(|d| d.hidden.iter()).collect();
    eprintln!(
        "{} cards, {} games, {} packets, {} sampled way labels ({} positive), {} occupancy labels",
        parts.len(),
        parts.iter().map(|d| d.games).sum::<usize>(),
        parts.iter().map(|d| d.packets).sum::<usize>(),
        passes.len(),
        passes.iter().filter(|e| e.y == 1.).count(),
        hidden.len()
    );
    if a[3] == "--score" {
        for file in &a[4..] {
            evaluate(file, &passes, &hidden);
        }
        return;
    }
    let (mut w, h) = rayon::join(|| fit("packet", &passes, 7), || fit("hidden", &hidden, 8));
    w[0] -= (NEG as f32).ln();
    w.extend(h);
    assert!(w.len() == WEIGHTS && w.iter().all(|x| x.is_finite()));
    std::fs::write(
        &a[3],
        w.iter().map(|v| format!("{v}\n")).collect::<String>(),
    )
    .unwrap()
}
