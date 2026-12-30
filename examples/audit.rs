//! Verify that a corpus does not repeat concrete assignments between splits.
//! Additional line files after the corpus root are exclusions (e.g. train history).
use any2::card::*;
use std::{collections::HashSet, path::Path};
type Key = Vec<(u8, i8, i8)>;
fn key(p: &Assignment) -> Key {
    p.slots
        .iter()
        .map(|x| (x.face, x.natural, x.total))
        .collect()
}
fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("supply the corpus directory");
    let mut used = HashSet::new();
    for path in ["cards/pai2026.txt", "cards/new1.txt", "cards/new4.txt"]
        .map(str::to_owned)
        .into_iter()
        .chain(args)
    {
        for spec in std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .filter(|s| !s.trim().is_empty())
        {
            let c = spec.parse::<Card>().unwrap();
            used.extend(c.closed.lines.iter().flatten().map(key));
        }
    }
    println!("{} excluded assignments", used.len());
    let mut shapes = HashSet::new();
    for split in ["train", "select", "final", "stress", "extra"] {
        let novel = matches!(split, "stress" | "extra");
        if novel && !Path::new(&root).join(split).exists() {
            continue;
        }
        let (mut cards, mut lines, mut ways) = (0, 0, 0);
        for entry in std::fs::read_dir(Path::new(&root).join(split)).unwrap() {
            let path = entry.unwrap().path();
            if !path.extension().is_some_and(|x| x == "txt") {
                continue;
            }
            let card = std::fs::read_to_string(&path)
                .unwrap()
                .parse::<Card>()
                .unwrap();
            cards += 1;
            for row in &card.closed.lines {
                lines += 1;
                for p in row {
                    assert!(
                        p.reachable(&Levels::of(&stock())),
                        "unreachable assignment in {}",
                        path.display()
                    );
                    assert!(
                        used.insert(key(p)),
                        "overlapping assignment in {}",
                        path.display()
                    );
                    let mut shape: Vec<_> = p.slots.iter().map(|s| s.total).collect();
                    shape.sort_unstable();
                    if novel {
                        assert!(
                            !shapes.contains(&shape),
                            "known shape in {}",
                            path.display()
                        );
                    } else {
                        shapes.insert(shape);
                    }
                    ways += 1;
                }
            }
        }
        assert!(cards > 0, "empty split {split}");
        println!(
            "{split}: {cards} cards, {lines} lines, {ways} distinct assignments, no collisions"
        );
    }
}
