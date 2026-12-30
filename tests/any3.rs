//! Tests for the challenger at the same public interface as the other players.
use any2::{any3::Any3, card::*, game::*};
use std::sync::Arc;

fn packet(ai: &Any3, g: &Game, seat: usize, n: usize) -> Vec<u8> {
    let b = g.bot(seat, None, ai.tuning());
    let picks = ai.pass(g, seat, &b, n);
    assert_eq!(picks.len(), n);
    assert!(picks.windows(2).all(|w| w[0] < w[1]));
    let mut tiles: Vec<_> = picks.iter().map(|&i| b.rack[i]).collect();
    assert!(!tiles.contains(&(JOKER as u8)));
    tiles.sort_unstable();
    tiles
}

#[test]
fn identical_rack_adapts_to_different_cards() {
    let ai = Any3::default();
    // Both cards want 4s and 6s. The other three numbers are useful
    // on exactly one of the cards. None of the jokers may be passed.
    let rack = vec![0, 1, 2, 3, 3, 5, 5, 6, 7, 8, 35, 35, 35, 35];
    for (line, expected) in [
        ("111a 222b 3333c 44a 66b X25", vec![6, 7, 8]),
        ("777a 888b 9999c 44a 66b X25", vec![0, 1, 2]),
    ] {
        let mut g = Game::deal(&Arc::new(Card::new(&[line])), 0);
        g.hands[0] = rack.clone();
        assert_eq!(packet(&ai, &g, 0, 3), expected);
    }
}

#[test]
fn passes_and_discards_do_not_depend_on_hidden_tiles() {
    let ai = Any3::default();
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let all: Players = [&ai; 4];
    let mut rng = Rng(70);
    let mut g = Game::deal(&card, 103);
    for seat in 0..4 {
        let mut other = g.clone();
        other.redeal(seat, &mut rng);
        assert_ne!(g.wall, other.wall);
        for n in 0..=3 {
            assert_eq!(packet(&ai, &g, seat, n), packet(&ai, &other, seat, n));
        }
    }
    g.charleston(&all);
    let mut other = g.clone();
    other.redeal(g.turn, &mut rng);
    assert_eq!(g.choose(&all), other.choose(&all));
}

#[test]
fn joker_ends_the_hand_with_an_empty_wall() {
    let ai = Any3::default();
    let all: Players = [&ai; 4];
    let card = Arc::new(Card::new(&PAI_CLASSIC));
    let mut g = (1..100)
        .map(|seed| Game::deal(&card, seed))
        .find(|g| g.hands[0].contains(&(JOKER as u8)))
        .unwrap();
    g.stage = 8;
    g.discards.extend(g.wall.drain(..).map(|t| (3, t)));
    let index = g.choose(&all).unwrap();
    assert_eq!(g.hands[0][index], JOKER as u8);
    g.after_discard(index, &all);
    assert_eq!(g.result, Some(Outcome::Wall));
}

#[test]
fn last_copy_in_our_rack_can_be_the_winning_discard() {
    let ai = Any3::default();
    let all: Players = [&ai; 4];
    let card = Arc::new(Card::new(&["FF 2222a 44a 6666a 88a X25"]));
    let mut g = Game::deal(&card, 17);
    g.stage = 8;
    let south = vec![34, 34, 1, 1, 1, 1, 3, 3, 5, 5, 5, 5, 7];
    // The two other 8 Dots have been thrown. All other tiles in East's
    // rack are absent from the card. They cannot be the winning discard.
    let east = vec![7, 0, 0, 0, 0, 2, 2, 2, 2, 4, 4, 4, 4, 6];
    let mut pool: Vec<_> = (0..FACES)
        .flat_map(|f| vec![f as u8; stock()[f] as usize])
        .collect();
    for t in east.iter().chain(&south).chain(&[7, 7]) {
        let i = pool.iter().position(|v| v == t).unwrap();
        pool.swap_remove(i);
    }
    g.hands = [
        east,
        south,
        pool.split_off(pool.len() - 13),
        pool.split_off(pool.len() - 13),
    ];
    g.discards = pool.into_iter().chain([7, 7]).map(|t| (3, t)).collect();
    g.wall.clear();
    let bot = g.bot(0, None, ai.tuning());
    assert!(g.real_cost(&bot.held)[7] > 0.);
    let chosen = ai.discard(&g, &bot, &all);
    assert_ne!(g.hands[0][chosen], 7);
    let mut shuffled = g.clone();
    shuffled.redeal(0, &mut Rng(84));
    assert_eq!(
        chosen,
        ai.discard(&shuffled, &shuffled.bot(0, None, ai.tuning()), &all)
    );
}

#[test]
fn complete_hands_on_custom_cards_preserve_stock_and_scores() {
    let ai = Any3::default();
    for lines in [
        &["11a 22b 33c 44a 55b 66c FF C50"][..],
        &["55555a 66666b 9999c X45", "FF 2026a 3333b 8888c X30"][..],
    ] {
        let card = Arc::new(Card::new(lines));
        for seed in 0..4 {
            let g = play(&card, seed, &[&ai; 4]);
            let outcome = g.result.unwrap();
            assert_eq!((0..4).map(|s| outcome.money(s)).sum::<i32>(), 0);
            let mut left = g.supply();
            for &tile in g.hands.iter().flatten().chain(&g.wall) {
                left[tile as usize] -= 1;
            }
            assert_eq!(left, [0; FACES]);
        }
    }
}

#[test]
fn card_files_handle_spacing_and_reject_invalid_hands() {
    let text = "\n  FF   2222a\t44a 6666a 88a   X25 \r\n";
    let card = text.parse::<Card>().unwrap();
    assert_eq!(
        card.closed.lines[0],
        Card::new(&[PAI_CLASSIC[0]]).closed.lines[0]
    );
    for bad in [
        "",
        "FF 5555a X25",
        "FF 2222a 44a 6666a QQa C50",
        "FF 2222a 44a 6666a 88a Y25",
    ] {
        assert!(bad.parse::<Card>().is_err());
    }
    for text in [
        include_str!("../cards/pai2026.txt"),
        include_str!("../cards/new1.txt"),
        include_str!("../cards/new4.txt"),
    ] {
        let parsed = text.parse::<Card>().unwrap();
        let original = Card::new(&text.lines().collect::<Vec<_>>());
        assert_eq!(parsed.closed.lines, original.closed.lines);
    }
}

#[test]
fn when_naturals_are_insufficient_use_the_odds_of_completion() {
    let ai = Any3::default();
    // Two quints of numbered tiles require at least two jokers regardless
    // of the chosen suits. Changing the names of the suits has no effect.
    for spec in ["55555a 66666b 9999c X45", "22222c 44444a 7777b X45"] {
        let card = Arc::new(Card::new(&[spec]));
        let g = Game::deal(&card, 31);
        for seat in 0..4 {
            let bot = g.bot(seat, None, ai.tuning());
            assert_eq!(ai.pass(&g, seat, &bot, 3), bot.pass(3));
        }
    }
}
