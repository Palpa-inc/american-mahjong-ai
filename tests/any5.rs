use any2::{any4::Any4, any5::Any5, bot::*, card::*, game::*};
use std::sync::Arc;

#[test]
fn public_decisions_survive_a_hidden_redeal() {
    let ai = Any5::default();
    let old = Any4::default();
    let pl: Players = [&ai, &old, &ai, &old];
    let mut calls = 0;
    let mut throws = 0;
    for (i, text) in [
        include_str!("../cards/new1.txt"),
        include_str!("../cards/new4.txt"),
        "4444a 555b 777c 22b 11c X30\nWW 33c 11b 88b 22a 55a EE C50",
    ]
    .iter()
    .enumerate()
    {
        let card = Arc::new(text.parse::<Card>().unwrap());
        for seed in 0..3 {
            let mut g = Game::deal(&card, 3244 + i as u64 * 10 + seed);
            let mut before = g.clone();
            g.charleston(&pl);
            before.charleston(&[&old; 4]);
            assert_eq!(g.hands, before.hands);
            while g.result.is_none() {
                let s = g.turn;
                let Some(id) = g.choose(&pl) else {
                    break;
                };
                let mut alt = g.clone();
                alt.redeal(s, &mut Rng(128));
                let b = alt.bot(s, None, ai.tuning());
                assert_eq!(pl[s].discard(&alt, &b, &pl), id);
                throws += 1;
                let face = g.hands[s][id];
                g.toss(id, &pl);
                for other in (0..4).filter(|&k| k != s) {
                    let own = g.bot(other, Some(face), ai.tuning());
                    let options = own.exposures(face as usize);
                    if options.is_empty() {
                        continue;
                    }
                    let pick = ai.claim(&g, other, &own, &pl);
                    let mut shuffle = g.clone();
                    shuffle.redeal(other, &mut Rng(109));
                    let b = shuffle.bot(other, Some(face), ai.tuning());
                    assert_eq!(pick, ai.claim(&shuffle, other, &b, &pl));
                    if let Some(c) = pick {
                        assert!(
                            matches!(c, Claim::Win { .. })
                                || options.iter().any(|entry| entry.0 == c)
                        );
                    }
                    calls += 1;
                }
                g.resolve(&pl);
            }
            let outcome = g.result.unwrap();
            assert_eq!((0..4).map(|s| outcome.money(s)).sum::<i32>(), 0);
        }
    }
    assert!(calls > 0 && throws > 0);
}

#[test]
fn neither_policy_is_the_original_or_a_resized_file() {
    for (old, new) in [
        (
            &include_bytes!("../nets/any2-discard.net")[..],
            &include_bytes!("../nets/any5-discard.net")[..],
        ),
        (
            &include_bytes!("../nets/any2-call.net")[..],
            &include_bytes!("../nets/any5-call.net")[..],
        ),
    ] {
        assert_eq!(old.len(), new.len());
        let mut start = 4;
        for layer in 0..7 {
            let size = |n| f32::from_le_bytes(old[n..n + 4].try_into().unwrap()) as usize;
            let end = start + 8 + 4 * (size(start) + 1) * size(start + 4);
            assert_eq!(old[start..start + 8], new[start..start + 8]);
            assert_eq!(
                old[start + 8..end] != new[start + 8..end],
                (3..=5).contains(&layer)
            );
            start = end;
        }
        assert_eq!(start, old.len());
    }
}

/// The hands any5 played when the README's numbers were measured.
#[test]
fn plays_the_hands_we_measured() {
    let ai = Any5::default();
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    for row in include_str!("any5-hands.txt").lines() {
        let (seed, moves) = row.split_once(' ').unwrap();
        let g = play(&card, seed.parse().unwrap(), &[&ai; 4]);
        let d: Vec<String> = g.discards.iter().map(|(s, f)| format!("{s}:{f}")).collect();
        assert_eq!(d.join(","), moves, "deal {seed}");
    }
}
