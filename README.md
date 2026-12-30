# Can you beat our American mahjong AI?

**[Play it in your browser](https://pai-mahjong.com/play/ai/)**. Free, no sign-up. It takes your seat afterwards and plays your exact tiles, so you can see who did better.

![The game in a phone browser](play.png)

This is `any5`, the AI behind that page, and the engine it runs on.

- **Plays any card.** Give it a card as a text file and it plays, with no retraining.
- **The whole game.** Charleston, calls, jokers and joker swaps, defense.
- **Small and fast.** Two networks of 400 KB and a tiny one for the Charleston. No GPU.

## Try it

You need [Rust](https://rustup.rs).

```
$ cargo run --release -- discard "1D 1D 4B 4B 4B 9C E Red Red F F J 6D 8D"
7 away from the nearest hand
 94.0%  E
  4.4%  9C
  ...
$ cargo run --release -- play 3                       # watch a hand
$ cargo run --release -- duel 1000 1 any5 rule        # measure it yourself
$ CARD=cards/new1.txt cargo run --release -- play 3   # another card
```

The players are `any5` (the default), the older `any2`, `any3` and `any4`, the `rule` bot, and three other projects' bots: `coach`, `tutor`, `room`.

## Put your bot against it

- In the browser: [paste JavaScript or connect a server](https://pai-mahjong.com/play/ai/#bot) in any language.
- In Rust: start from [`examples/my_bot.rs`](examples/my_bot.rs), then `cargo run --release --example my_bot`.

Beat it? Open an issue and show us.

## How strong is it?

Two seats against two on the same deals, then again with the seats swapped. *Edge* is points per seat per hand, with one standard error.

| Against | Card | Edge | Wins | Command |
| --- | --- | --- | --- | --- |
| Rule bot (Hard in the Pai app) | Pai Classic | +8.1 ± 0.9 | 20.4% vs 16.4% | `duel 4000 3204000001 any5 rule` |
| Rule bot | `new1`, not a training card | +9.2 ± 0.9 | 21.5% vs 16.7% | `duel 4000 3204010001 any5 rule` |
| Rule bot | `new4`, not a training card | +11.6 ± 0.9 | 25.3% vs 19.3% | `duel 4000 3204020001 any5 rule` |
| [mahjongg-ai-engine](https://github.com/72tefarie-art/mahjongg-ai-engine) | Pai Classic | +37.6 ± 1.5 | 25.6% vs 6.3% | `duel 1000 3204030001 any5 coach` |
| [mahjong-tutor](https://github.com/JRAdams472/mahjong-tutor) | Pai Classic | +46.3 ± 1.5 | 29.8% vs 5.2% | `duel 1000 3204040001 any5 tutor` |
| [mahjong-engine](https://github.com/wn-mitch/mahjong-engine) | Pai Classic | +48.7 ± 1.4 | 29.1% vs 3.8% | `duel 1000 3204050001 any5 room` |
| `any2`, the version before | Pai Classic | +1.0 ± 0.5 | 16.0% vs 15.4% | `duel 12000 3207010001 any5 any2` |
| `any2` | 80 made-up cards | +3.8 ± 0.6 | 15.7% vs 13.6% | [ANY5.md](ANY5.md) |

What this doesn't show:

- We haven't measured it against people yet. The page above is how we'll find out.
- The three other projects' bots are our rewrites of their rules, and the rule bot beats them by about as much. Two were checked against the original code and agree on over 99% of moves. mahjong-tutor wasn't.
- `new1` and `new4` weren't used in training, but some of their hands turned up on cards that were. On 40 cards with no hand in common the edge of `any2` over the rule bot was +6.0 ± 0.5.
- On a card with 242 hands the edge of `any2` over the rule bot was smaller, about +2.6.

## How it works

Every way to fill the card is laid out, up to a few hundred. The network passes messages from the tiles to those ways and back, so it learns how tiles and hands relate instead of memorizing one card. It was trained by playing itself on thousands of made-up cards. One network picks discards and one answers calls. A small learned model picks the Charleston tiles. Near the end of the wall, when two discards are close, it plays both out on guessed tables and compares. Joker swaps and winning follow written rules (`src/bot.rs`).

It only sees what a player in its seat would see.

The training code for `any2`, which `any5` starts from, isn't here. The code for the steps after it is: [ANY4.md](ANY4.md) for the Charleston and the look ahead, [ANY5.md](ANY5.md) for the two networks.

## Cards

One 14-tile hand per line. Blank lines and extra whitespace are allowed. `F` flower, `D` dragon, `N E W S` winds, `0` soap, digits are numbers. `a b c` are suits you choose, each one different. The end is `X25` (25 points) or `C50` (concealed, 50 points).

```
FF 2222a 44a 6666a 88a X25
```

The cards here are ours. This project isn't affiliated with the National Mah Jongg League and doesn't include its card. If you type in a card you own, keep it to yourself.

## License

[AGPL-3.0](LICENSE), code and networks. Use it, change it, even sell with it, as long as you share the source of what you build on it, including when people only use it over a network. To use it without sharing your source, [talk to us](https://pai-mahjong.com/support/).

Notices for the other bots are in [THIRD-PARTY.md](THIRD-PARTY.md). Copyright © 2026 Palpa, Inc.

Made by the people behind [Pai](https://pai-mahjong.com), an app for learning American mahjong.
