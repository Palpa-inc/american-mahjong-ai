use any2::{any2::Any2, any4::*, card::*, game::*};
use std::sync::Arc;

#[test]
fn new_card_changes_the_decision_without_changing_the_model() {
    let ai = Any4::default();
    let mut passed = vec![];
    for line in ["111a 222b 3333c 44a 66b X25", "777a 888b 9999c 44a 66b X25"] {
        let mut g = Game::deal(&Arc::new(Card::new(&[line])), 19);
        g.hands[0] = vec![0, 1, 2, 3, 3, 5, 5, 6, 7, 8, 35, 35, 35, 35];
        let b = g.bot(0, None, ai.tuning());
        let three = ai.pass(&g, 0, &b, 3);
        let mut t: Vec<_> = three.iter().map(|&i| b.rack[i]).collect();
        t.sort_unstable();
        passed.push(t);
    }
    assert_eq!(passed, vec![vec![6, 7, 8], vec![0, 1, 2]]);
}

#[test]
fn every_variant_returns_valid_choices_on_unfamiliar_cards() {
    let other = Any2::default();
    for p in [
        Profile::Value,
        Profile::Focused,
        Profile::Hybrid,
        Profile::Broad,
    ] {
        let ai = Any4::new(p, 8);
        for lines in [
            vec!["EE 55b 2222a 333c 888b X25"],
            vec!["11111c 33333b 4444a X45", "NN EE 44a 33c 66b FF 77c C50"],
            vec!["FF 12345a 4444b 777c X25", "NEWS 333a 444b 5555c C30"],
        ] {
            let card = Arc::new(Card::new(&lines));
            let mut g = Game::deal(&card, 217);
            let mut alt = g.clone();
            alt.redeal(1, &mut Rng(282));
            for stage in [0, 1, 2, 4, 5, 6, 7] {
                g.stage = stage;
                alt.stage = stage;
                let b = g.bot(1, None, ai.tuning());
                for n in 0..=3 {
                    let ids = ai.pass(&g, 1, &b, n);
                    assert_eq!(ids.len(), n);
                    assert!(ids.windows(2).all(|w| w[0] < w[1]));
                    assert!(ids.iter().all(|&i| b.rack[i] as usize != JOKER));
                    assert_eq!(ids, ai.pass(&alt, 1, &alt.bot(1, None, ai.tuning()), n));
                }
            }
            let outcome = play(&card, 134, &[&ai, &other, &ai, &other])
                .result
                .unwrap();
            assert_eq!((0..4).map(|s| outcome.money(s)).sum::<i32>(), 0);
        }
    }
}
