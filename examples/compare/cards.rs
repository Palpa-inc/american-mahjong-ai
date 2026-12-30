//! Synthetic cards. Use no assignment from the shipped cards, even under another
//! suit order, price or concealment rule. The original training corpus is unknown.
use any2::{card::*, game::Rng};
use std::collections::HashSet;

type Key = Vec<(u8, i8, i8)>;

fn key(p: &Assignment) -> Key {
    p.slots
        .iter()
        .map(|s| (s.face, s.natural, s.total))
        .collect()
}

fn line(rng: &mut Rng, family: usize) -> String {
    let mut faces: Vec<_> = ['a', 'b', 'c']
        .into_iter()
        .flat_map(|s| "123456789D".chars().map(move |t| (t, Some(s))))
        .chain("ESWN".chars().map(|t| (t, None)))
        .collect();
    rng.shuffle(&mut faces);
    if rng.below(2) == 0 {
        faces.insert(0, ('F', None));
    }
    let shape: &[usize] = match rng.below(10) {
        0..=4 if family == 3 => &[2, 2, 2, 2, 2, 2, 2],
        0..=4 if family == 4 => &[5, 5, 4],
        0 | 1 => &[4, 4, 3, 3],
        2 | 3 => &[4, 3, 3, 2, 2],
        4 | 5 => &[4, 4, 4, 2],
        6 => &[4, 4, 2, 2, 2],
        7 => &[3, 3, 3, 3, 2],
        8 => &[4, 4, 4, 1, 1],
        _ => &[5, 5, 2, 2],
    };
    let mut sizes = shape.to_vec();
    rng.shuffle(&mut sizes);
    let mut parts = Vec::new();
    for (n, (face, suit)) in sizes.into_iter().zip(faces) {
        let mut group = face.to_string().repeat(n);
        if let Some(s) = suit {
            group.push(s)
        }
        parts.push(group);
    }
    let concealed = shape.len() == 7 || rng.below(10) < if family == 3 { 7 } else { 1 };
    let points = match (shape.len(), shape.contains(&5), concealed) {
        (7, _, _) => 50,
        (_, true, _) => 45,
        (_, _, true) => 35,
        _ => 25 + 5 * rng.below(2),
    };
    parts.push(format!("{}{points}", if concealed { 'C' } else { 'X' }));
    parts.join(" ")
}

pub const FAMILIES: [(&str, usize); 5] = [
    ("small", 8),
    ("mixed", 26),
    ("large", 55),
    ("concealed", 26),
    ("quints", 26),
];

pub fn generate(seed: u64, batches: usize) -> Vec<(&'static str, Card)> {
    let mut seen = HashSet::new();
    for text in [
        include_str!("../../cards/pai2026.txt"),
        include_str!("../../cards/new1.txt"),
        include_str!("../../cards/new4.txt"),
    ] {
        let card = Card::new(&text.lines().collect::<Vec<_>>());
        seen.extend(card.closed.lines.iter().flatten().map(key));
    }
    let mut rng = Rng(seed);
    let mut out = vec![];
    for _ in 0..batches {
        for (family, (name, size)) in FAMILIES.into_iter().enumerate() {
            let mut specs = vec![];
            while specs.len() < size {
                let spec = line(&mut rng, family);
                let c = Card::new(&[&spec]);
                let keys: Vec<_> = c.closed.lines[0].iter().map(key).collect();
                if keys.iter().any(|k| seen.contains(k)) {
                    continue;
                }
                seen.extend(keys);
                specs.push(spec);
            }
            let card = Card::new(&specs.iter().map(String::as_str).collect::<Vec<_>>());
            out.push((name, card));
        }
    }
    out
}

#[test]
fn generated_hands_are_distinct_and_have_fourteen_tiles() {
    let mut seen = HashSet::new();
    for (_, card) in generate(93, 2) {
        for p in card.closed.lines.iter().flatten() {
            assert_eq!(p.slots.iter().map(|s| s.total).sum::<i8>(), 14);
            assert!(p.reachable(&Levels::of(&stock())));
            assert!(seen.insert(key(p)));
        }
    }
}
