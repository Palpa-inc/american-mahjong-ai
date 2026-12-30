//! Geometry-only, with no card IDs, line indices, suit names or seed features.
use crate::{card::*, game::*};
pub const PASS: usize = 36;
pub const HIDDEN: usize = 24;
pub const OFFSET: usize = PASS + 1;
pub const WEIGHTS: usize = OFFSET + HIDDEN + 1;

pub fn logit<const N: usize>(w: &[f32], x: &[f32; N]) -> f32 {
    w[0] + x.iter().zip(&w[1..]).map(|(v, c)| v * c).sum::<f32>()
}
pub fn sigmoid(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}

pub struct Context {
    pub demand: [f32; FACES],
    pub ways: f32,
    pub late: f32,
    pub wild: f32,
}

impl Context {
    pub fn new(layout: &Layout, stage: u8) -> Self {
        let mut demand = [0.; FACES];
        let mut n = 0f32;
        let mut mandatory = 0f32;
        for p in layout.lines.iter().flatten() {
            n += 1.;
            for x in &p.slots {
                let f = x.face as usize;
                demand[f] += x.total as f32;
                mandatory += (x.total - stock()[f]).max(0) as f32;
            }
        }
        n = n.max(1.);
        for x in &mut demand {
            *x = (*x * 2.5 / n).sqrt();
        }
        Context {
            demand,
            ways: n,
            late: match stage {
                0 => 0.,
                1 => 0.33,
                2 | 4 => 0.6,
                5 | 6 => 0.85,
                _ => 1.,
            },
            wild: mandatory / n,
        }
    }

    // Probability of eventually winning with this assignment from the retained rack.
    pub fn features(&self, p: &Assignment, line: &Line, h: &Counts) -> [f32; PASS] {
        let mut x = [0.; PASS];
        let j = h[JOKER] as f32;
        let mut missing = 0.;
        let mut natural = 0.;
        let mut forced = 0.;
        let mut held = 0.;
        let mut hits = 0.;
        for s in &p.slots {
            let f = s.face as usize;
            let got = h[f].min(s.total);
            let need = s.total - got;
            let exact = (s.natural - got).max(0);
            natural += exact as f32;
            missing += need as f32;
            forced += (s.total - stock()[f]).max(0) as f32;
            let demand = self.demand[f];
            let copies = got as f32;
            held += copies;
            hits += (got > 0) as i32 as f32;
            x[0] += (got >= 2) as i32 as f32;
            x[1] += (got >= 3) as i32 as f32;
            x[2] += (need == 0) as i32 as f32;
            x[3] += (s.natural > 0 && need > 0) as i32 as f32;
            x[4] += (s.natural == 2 && got == 1) as i32 as f32;
            if s.total >= 3 {
                x[5 + usize::from(need.min(4) as u8)] += 1.;
                x[10] += (s.total == 3) as i32 as f32;
            }
            x[11] += demand * need as f32 / 6.;
            x[12] += demand * copies / 4.;
            if f == FLOWER {
                x[13] = need as f32;
                x[14] = copies;
                x[15] = exact as f32;
            }
            if f >= 27 && f != FLOWER {
                x[16] += need as f32 / 3.;
            }
        }
        let d = (missing - j).max(natural);
        let c = line.concealed as i32 as f32;
        let close = (8. - d) / 3.;
        x[17..].copy_from_slice(&[
            close,
            close * close,
            j / 2.,
            natural / 3.,
            forced,
            (forced - j).max(0.),
            held / 4.,
            hits / 3.,
            c,
            c * close,
            (line.points as f32 - 25.) / 20.,
            self.ways.ln() - 5.,
            self.late,
            self.late * close,
            self.wild,
            (j - natural).max(0.) / 2.,
            (d <= 4.) as i32 as f32,
            (saturate(j, missing - natural) - j) / 2.,
            (natural * close) / 3.,
        ]);
        x
    }
}
fn saturate(a: f32, b: f32) -> f32 {
    a.min(b)
}

/// Features for the chance a particular unseen copy is in one other rack.
pub fn membership(g: &Game, seat: usize, unseen: &Counts) -> [[f32; HIDDEN]; FACES] {
    let mut mine = [0f32; FACES];
    let mut recent = [0f32; FACES];
    let mut public = [0f32; FACES];
    for (age, &(s, f)) in g.discards.iter().rev().enumerate() {
        public[f as usize] += 1.;
        if s as usize == seat {
            mine[f as usize] += 1.;
            recent[f as usize] = recent[f as usize].max(1. / (1. + age as f32 / 12.));
        }
    }
    let mut use_count = [0f32; FACES];
    let mut exact = [0f32; FACES];
    let mut mass = 0.;
    let supply = Levels::of(unseen);
    for p in g.layouts[seat].lines.iter().flatten() {
        let d = p.distance(&supply);
        let mut w = match d {
            0 => 1.,
            1 => 0.45,
            2 => 0.15,
            _ => 0.03,
        };
        for s in &p.slots {
            if mine[s.face as usize] > 0. {
                w *= 0.18;
            }
        }
        mass += w;
        for s in &p.slots {
            use_count[s.face as usize] += w * s.total as f32;
            exact[s.face as usize] += w * s.natural as f32;
        }
    }
    let n = unseen.iter().map(|&x| x as f32).sum::<f32>().max(1.);
    let size = 13. - g.exposures[seat].iter().map(|e| e.kind as f32).sum::<f32>();
    let progress = 1. - g.wall.len() as f32 / 99.;
    let opened = g.exposures[seat].len() as f32;
    std::array::from_fn(|f| {
        let d = (use_count[f] / mass.max(1e-6)).sqrt();
        let single = (exact[f] / mass.max(1e-6)).sqrt();
        let gone = (mine[f] > 0.) as i32 as f32;
        let stock = unseen[f] as f32;
        let joker = (f == JOKER) as i32 as f32;
        let flower = (f == FLOWER) as i32 as f32;
        let prior = (size / (n - size).max(1.)).max(0.001).ln();
        [
            prior,
            progress,
            progress * progress,
            opened,
            size / 13.,
            stock / 4.,
            d,
            single,
            d * progress,
            d * opened / 2.,
            d * d,
            (d == 0.) as i32 as f32,
            d * stock / 4.,
            gone,
            mine[f],
            recent[f],
            public[f] / 3.,
            gone * progress,
            joker,
            joker * progress,
            flower,
            flower * progress,
            unseen[JOKER] as f32 / 8.,
            d * gone,
        ]
    })
}
