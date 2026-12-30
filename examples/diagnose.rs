//! Measure the actual influence of search and the calibration of the separate
//! occupancy head. Only this offline scorer looks at the opponent racks.
use any2::{any2::Any2, any4::Any4, bot::*, card::*, game::*};
use rayon::prelude::*;
use std::{cell::Cell, sync::Arc};

#[derive(Default, Copy, Clone)]
struct Metrics {
    played: usize,
    compared: usize,
    changed: usize,
    labels: usize,
    model_loss: f64,
    uniform_loss: f64,
    changed_loss: f64,
}
struct Observe<'a> {
    ai: &'a Any4,
    log: Cell<Metrics>,
}
impl Player for Observe<'_> {
    fn tuning(&self) -> &Tuning {
        self.ai.tuning()
    }
    fn pass(&self, g: &Game, s: usize, b: &Bot, n: usize) -> Vec<usize> {
        self.ai.pass(g, s, b, n)
    }
    fn claim(&self, g: &Game, s: usize, b: &Bot, p: &Players) -> Option<Claim> {
        self.ai.claim(g, s, b, p)
    }
    fn discard(&self, g: &Game, b: &Bot, p: &Players) -> usize {
        let d = self.ai.decision(g, b, p);
        let mut log = self.log.get();
        log.played += 1;
        if d.comparisons > 0 {
            log.compared += 1;
            if d.index != d.prior_index {
                log.changed += 1;
                let truth = g.real_cost(&b.held);
                log.changed_loss +=
                    truth[b.rack[d.prior_index] as usize] - truth[b.rack[d.index] as usize];
            }
            let guess = self.ai.forecast(g, b);
            let unseen: Counts = std::array::from_fn(|f| b.supply[f] - b.held[f]);
            let total = unseen.iter().map(|&v| v as usize).sum::<usize>();
            for s in 0..4 {
                if s == g.turn {
                    continue;
                }
                let actual = count(&g.hands[s]);
                let baseline = g.hands[s].len() as f64 / total as f64;
                for f in 0..FACES {
                    let hit = actual[f] as f64;
                    let copies = unseen[f] as f64;
                    let brier = |p: f64| hit * (1. - p).powi(2) + (copies - hit) * p * p;
                    log.model_loss += brier(guess[s][f] as f64);
                    log.uniform_loss += brier(baseline);
                    log.labels += copies as usize;
                }
            }
        }
        self.log.set(log);
        d.index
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
    let cards: Vec<Arc<Card>> = files
        .iter()
        .map(|p| Arc::new(std::fs::read_to_string(p).unwrap().parse().unwrap()))
        .collect();
    let (a, b) = (Any4::default(), Any2::default());
    let hands = cards.len() * args[2].parse::<usize>().unwrap();
    let first = args[3].parse::<u64>().unwrap();
    let rows: Vec<_> = (0..hands)
        .into_par_iter()
        .map(|i| {
            let scorer = Observe {
                ai: &a,
                log: Cell::default(),
            };
            let pl: Players = [&scorer, &b, &scorer, &b];
            play(&cards[i % cards.len()], first + i as u64, &pl);
            scorer.log.get()
        })
        .collect();
    let sum = |f: fn(&Metrics) -> usize| rows.iter().map(f).sum::<usize>();
    let labels = sum(|m| m.labels);
    let mean = |f: fn(&Metrics) -> f64| rows.iter().map(f).sum::<f64>() / labels as f64;
    println!(
        "{} games, {} discards, {} paired searches, {} overrides",
        hands,
        sum(|m| m.played),
        sum(|m| m.compared),
        sum(|m| m.changed)
    );
    println!(
        "{labels} copy/seat observations, Brier {:.6} vs uniform {:.6}",
        mean(|m| m.model_loss),
        mean(|m| m.uniform_loss)
    );
    println!(
        "Immediate payments avoided on those positions, total: {:.0}",
        rows.iter().map(|m| m.changed_loss).sum::<f64>()
    );
}
