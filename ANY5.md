# Fine-tuning the two playing policies

Every game loads the same pair of embedded network files. No lookup uses the card name or the deal seed. The engine supplies the current card, the player's tiles and the public board. The previous Charleston player, joker rules, legal action masks, win priority and search settings remain fixed. The default player in the CLI is now [any8](ANY8.md), which keeps these two networks. The numbers in the README are on other cards.

## Held-out results

Each rate counts wins per seat per hand, including wall games. Edge is the first player's average payout minus the second player's, with one standard error across card means. All cards are synthetic.

| Match | Cards | Hands | Wins per seat | Edge |
| --- | ---: | ---: | --- | ---: |
| any5 vs any2 | 80 | 19,200 | 15.65% vs 13.64% | +3.81 ± 0.57 |
| any4 vs any2, same deals | 80 | 19,200 | 15.47% vs 13.62% | +3.34 ± 0.59 |
| any5 vs any4 | 80 | 25,600 | 14.92% vs 14.86% | +0.09 ± 0.23 |
| One any5 vs three any2 | 80 | 12,800 | 15.39% vs 13.88% | +2.81 ± 0.81 |
| any5 vs any2, new tile count patterns | 32 | 6,400 | 10.54% vs 9.06% | +3.13 ± 1.15 |

Any5 had a positive edge on 61 of 80 cards against any2 in the primary test. The paired change from any4 against the same opponent was +0.46 ± 0.34 points. Neither that estimate nor the direct match establishes a clear gain over any4. See the [per-card results and synthetic cards](benchmarks/any5).

## Run a new experiment

Extract the 344 text cards from `benchmarks/any5/corpus.zip` before running the examples. Rust is sufficient for playing and generating paired continuations. Python 3 and NumPy are needed for fitting. The Python runner leaves the original networks untouched and writes all results to a new directory. The full run here used Python 3.12, NumPy 2.5.5 and six Rayon threads on a Mac. The repository targets the local CPU. Floating-point tie breaks can vary between machines.

```sh
python3 -m zipfile -e benchmarks/any5/corpus.zip target/any5-corpus
# Run with the selected pair of networks.
RAYON_NUM_THREADS=6 python3 scripts/policy.py target/any5-corpus ../replay
# Or regenerate the labels, fit, select and evaluate.
RAYON_NUM_THREADS=6 VECLIB_MAXIMUM_THREADS=2 python3 scripts/policy.py target/any5-corpus ../refit --refit
# Summarize the bundled comparisons and isolated policy changes.
python3 scripts/policy_report.py target/any5-corpus benchmarks/any5
```

See `scripts/policy.py` for all deal counts and initial seeds. Each split has its own sorted list of files. The comparison CSVs use a zero-based card index. The optional 32-card stress split can be regenerated in a fresh directory with `python3 scripts/stress.py ../challenge --policy`. The reference corpus is provided as plain text. It is unnecessary to run the original any2 training pipeline.

## Training examples

1. On each of 192 training cards deal 48 games, starting at 92000000001. Use any4's Charleston for three quarters of the deals and any2's for the rest. After the Charleston all four seats use the released any2 discard and call networks without search.
2. Sample up to six discard decisions and four call decisions per game from close alternatives, giving higher sampling priority to smaller margins. Each row compares the highest ranked legal action with the second, or occasionally third, choice. Skip automatic wins and forced actions. For calls the alternatives include passing.
3. At a sampled decision restore the same racks, public history and wall. Change that decision alone, then let any2 finish the hand. Save the difference in terminal payout to the acting seat. The engine still resolves competing claims and jokerless payouts. For discards also save both immediate payment labels from `Game::real_cost`. Opponents' actual hands are used for simulating outcomes and recording targets only.
4. Record the 384 input values for each action head from the original Rust encoder. Each little-endian float32 record starts with seven values comprising the alternative minus original payout, two action indices, their original logits and their immediate payment labels. A discard pair has two input vectors (775 floats in total). A call compares two outputs for the same offered tile, so it has one vector (391 floats). `scripts/fit_policy.py` checks all original logits against the Rust reference before fitting.

## Learning and selection

For each network freeze the tile, way, second way and table layers. Fit both weights and biases in the two 96-unit hidden action layers and the output layer. The residual connection is included in backpropagation. In the binary file these are layers 3, 4 and 5 with zero-based indexing. Both checkpoints keep the exact seven-layer inference format.

Let `d` be the alternative's logit minus the original action's logit, `d0` its value before training and `A` the payout difference divided by 100 and clipped to ±3. Optimize the paired objective
`-A * sigmoid(d) + hold * (d - d0)^2 / 2`.
The discard loss also includes an auxiliary immediate-payment term. Use Adam, gradient clipping, a warm-up and cosine learning rate schedule. The paired objective only measures the sampled alternatives. Its logged soft gains are diagnostic, with correlated rows within a deal. They do not estimate win rate.

Use 40 different cards for selection. The separate 640-game sample starting at 92100000001 is scored without updates. Compare epoch 1 and epoch 5 against any4 on new deals starting at 93000000001. Choose the checkpoint pair with the highest mean points advantage minus one across-card standard error. Use the same selected pair in every subsequent test. Each test holds back both cards and deal seeds from training and selection.

For two-versus-two, swap sides on each deal. For one-versus-three, put the challenger in each seat in turn against three copies of the opponent. Include wall games in the per-seat win rates and payout means. The primary test uses any2 as the opponent. The direct match against any4 isolates the policy change. A separate any4 control uses exactly the same any2 deals as the primary test. Compute its uncertainty from paired per-card differences.

## Verification

```sh
cargo test --release --all-targets --locked -j 2
python3 scripts/test_fit_policy.py
cargo run --release --example policy_audit -- target/any5-corpus/final 10 98000000001
cargo run --release --example policy_audit -- target/any5-corpus/final 24 99000000001 --effects > effects.csv
```

The audit examples use the embedded weights. They replay any4 games and compare decisions at identical states. In effects mode each changed decision is tried in isolation. All seats continue with any4 from the next decision onward. A call can still lose priority to another player. A point change per switch does not predict the overall game result by itself. The report computes the standard error for each conditional mean using card clusters.

The card audit checks reachability and duplicate assignments, including duplicates between splits and within one split. Its key omits score and concealment and retains each concrete face, natural requirement and total requirement. It also checks that stress-card count patterns are absent from the other three splits. Optional historical line files can be passed after the corpus directory to the `audit` example. The local run checked additional reconstructed history that is not part of this package. No claim is made about the unrecovered historical examples, human play or other rule sets.
