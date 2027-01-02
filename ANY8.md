# Any8

Any8 is any5 with two additions, and each can be played alone. Any7 looks ahead in the Charleston. Any6 adds a defense near the end of the wall. Any8 does both. The discard and call networks are any5's, unchanged, and one set of weights still plays every card.

## How much it adds

One seat plays the new AI and the other three play any5. Each hand is compared with the same deal where that seat plays any5 too, over the same 32 orders of the wall. The numbers are points per hand for that seat, with one standard error.

| Seat | 200 new cards, 50,000 hands | Pai Classic, 10,000 hands |
| --- | ---: | ---: |
| any8 (both) | +0.375 ± 0.058 | +0.399 ± 0.128 |
| any7 (Charleston only) | +0.320 ± 0.059 | +0.338 ± 0.126 |
| any6 (defense only) | +0.060 ± 0.006 | +0.071 ± 0.012 |

The cards are made up and were not used for training. The error is taken between cards, or between groups of deals for Pai Classic. The pass mark was written down before the run, and nobody looked at the results halfway. Any8 came out ahead on 131 of the 200 cards.

What this doesn't show:

- It is a small step. Most of the gain over any2 came from [any4's Charleston](ANY4.md).
- The cards are new, but we did not check whether single hands on them resemble ones from training.
- Four any8 at one table weren't measured, and neither were people.
- An earlier run gave any7 an unfair edge. Seats passed one after another, so a later seat could work out which tiles had just been put down. That is fixed in `Game::pass`, the old numbers were thrown away, and the table is the run after the fix.

## The Charleston: any7

Before each pass of three tiles (`src/any7.rs`):

1. Take the eight groups of three that any4 scores highest.
2. Deal the tiles this seat can't see again, up to 128 times. In each of these imagined worlds, give each group and let four any5 play the rest of the Charleston.
3. Let a third network, the critic, say what the seat's rack is then worth in points.
4. Pass any4's first choice unless another group is ahead by more than two standard errors. Groups that fall behind drop out early.

The last, optional pass is any5's.

The critic sees all four racks, but only the imagined ones. `tests/any8.rs` deals the hidden tiles again and checks that the choice stays the same. The critic has the shape of the discard network. It learned from 600,000 racks of any5 playing itself on 300 made-up cards, with the points each seat ended up with as the answer. On 60 other cards, one point of difference by the critic was 0.98 ± 0.05 points in hands played to the end.

A look takes about 0.2 seconds on one core. `src/any4/fast.rs` makes that possible: it finds the same groups as any4, about ten times as fast.

## The defense: any6

With 24 or fewer tiles in the wall (`src/any6.rs`), a small network of 8 KB estimates, for each opponent and each tile held, the chance that the tile wins for them. It reads the public log alone: discards in order, calls, exposures and what is left. Any6 throws another tile than any5 only if the payment it avoids is worth more than the attack it gives up.

## Measure it yourself

```sh
cargo run --release -- duel 4000 1 any8 any5     # two seats each, so the gain is hard to see in a few thousand deals
cargo test --release
```

The training code for the critic and for the defense network isn't here, and neither is the tool behind the table above.
