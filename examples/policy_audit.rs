//! Count behavioral changes at identical public positions on the any4 trajectory.
use any2::{any4::Any4, any5::Any5, bot::*, card::*, game::*};
use rayon::prelude::*;
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};

// Force only the selected call in a copy of the position. Resolve all
// competing claims normally, then return every seat to any4.
struct Force<'a>(&'a Tuning, Option<Claim>);
impl Player for Force<'_> {
    fn tuning(&self) -> &Tuning {
        self.0
    }
    fn claim(&self, _: &Game, _: usize, _: &Bot, _: &Players) -> Option<Claim> {
        self.1
    }
}

struct Watch<'a> {
    effects: bool,
    alternatives: RefCell<Vec<(usize, usize, i32)>>,
    old: &'a Any4,
    new: &'a Any5,
    events: Cell<[usize; 7]>,
}
impl Player for Watch<'_> {
    fn tuning(&self) -> &Tuning {
        self.old.tuning()
    }
    fn pass(&self, g: &Game, s: usize, b: &Bot, n: usize) -> Vec<usize> {
        let old = self.old.pass(g, s, b, n);
        assert_eq!(old, self.new.pass(g, s, b, n));
        old
    }
    fn discard(&self, g: &Game, b: &Bot, p: &Players) -> usize {
        let a = self.old.discard(g, b, p);
        let d = self.new.discard(g, b, p);
        let mut e = self.events.get();
        e[0] += 1;
        e[1] += usize::from(b.rack[a] != b.rack[d]);
        if self.effects && b.rack[a] != b.rack[d] {
            let mut other = g.clone();
            other.commitments[g.turn] = b.committed;
            let pl: Players = [self.old; 4];
            other.after_discard(d, &pl);
            let payout = other.finish(&pl).money(g.turn);
            self.alternatives.borrow_mut().push((0, g.turn, payout));
        }
        self.events.set(e);
        a
    }
    fn claim(&self, g: &Game, s: usize, b: &Bot, p: &Players) -> Option<Claim> {
        let a = self.old.claim(g, s, b, p);
        if matches!(a, Some(Claim::Win { .. })) {
            assert_eq!(a, self.new.claim(g, s, b, p));
            return a;
        }
        let choices = b.exposures(g.discards.last().unwrap().1 as usize);
        if choices.is_empty() {
            return a;
        }
        let c = self.new.claim(g, s, b, p);
        if let Some(call) = c {
            assert!(choices.iter().any(|entry| entry.0 == call))
        }
        let mut e = self.events.get();
        e[2] += 1;
        e[3] += usize::from(a != c);
        if a != c && self.effects {
            let mut other = g.clone();
            let pl: Players = [self.old; 4];
            let mut one = pl;
            let f = Force(self.tuning(), c);
            one[s] = &f;
            other.resolve(&one);
            let payout = other.finish(&pl).money(s);
            self.alternatives.borrow_mut().push((1, s, payout));
        }
        if a != c {
            e[if a.is_none() {
                4
            } else if c.is_none() {
                5
            } else {
                6
            }] += 1;
        }
        self.events.set(e);
        a
    }
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let n = a[2].parse::<usize>().unwrap();
    let first = a[3].parse::<u64>().unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&a[1])
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let cards: Vec<Arc<Card>> = files
        .iter()
        .map(|p| Arc::new(std::fs::read_to_string(p).unwrap().parse().unwrap()))
        .collect();
    let (old, new) = (Any4::default(), Any5::default());
    let total = cards.len() * n;
    let effects = a.get(4).is_some_and(|v| v == "--effects");
    let data: Vec<_> = (0..total)
        .into_par_iter()
        .map(|i| {
            let w = Watch {
                effects,
                alternatives: RefCell::new(Vec::new()),
                old: &old,
                new: &new,
                events: Cell::new([0; 7]),
            };
            let r = play(&cards[i / n], first + i as u64, &[&w; 4])
                .result
                .unwrap();
            let mut row = [0i64; 13];
            for (i, v) in w.events.get().into_iter().enumerate() {
                row[i] = v as i64
            }
            for (j, s, payout) in w.alternatives.into_inner() {
                let gain = (payout - r.money(s)) as i64;
                row[7 + 3 * j] += gain;
                row[8 + 3 * j] += i64::from(gain > 0);
                row[9 + 3 * j] += i64::from(gain < 0);
            }
            row
        })
        .collect();
    let sum = |rows: &[[i64; 13]]| {
        rows.iter()
            .fold([0i64; 13], |a, b| std::array::from_fn(|i| a[i] + b[i]))
    };
    if effects {
        println!("card,discards,changed_discards,calls,changed_calls,pass_to_call,call_to_pass,resize,discard_points,discard_better,discard_worse,call_points,call_better,call_worse");
        for (i, part) in data.chunks(n).enumerate() {
            let fields = sum(part).map(|v| v.to_string());
            println!("{i},{}", fields.join(","));
        }
    } else {
        let x = sum(&data);
        println!("{total} games. Changed discards {}/{}. Changed legal call decisions {}/{}. Pass to call {}, call to pass {}, exposure size {}.",x[1],x[0],x[3],x[2],x[4],x[5],x[6]);
    }
}
