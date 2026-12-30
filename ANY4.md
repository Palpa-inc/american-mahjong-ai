# Any4

Any4 uses one set of weights for every card. Its entries are tile and hand features. Card names, file paths, line numbers, RNG seeds and opponent racks are absent from the model inputs. Supply a text card in the [existing format](README.md#cards) via `CARD`. The engine uses the same rules and scoring as any2. The original `any2` and the earlier `any3` players remain available.

## Play

- **Charleston.** For each required pass, enumerate distinct legal groups of up to three non-jokers. Score the retained rack for every way to complete each line. A shared logistic model estimates the value of each way using distance, pairs, suit-independent tile demand, natural and joker requirements, stage and points. The selected `Value` profile sums these values and lightly penalizes packages likely to help the recipient. The engine still decides whether to continue the Charleston and how many tiles to offer.
- **Opponent model.** For each unseen physical tile, estimate its chance of being in each other rack using the remaining supply, discards, exposures and feasible hands. Sample complete tables without replacement from softened odds, with exact rack sizes and wall length. The marginals are approximate. The sampler does not condition on which tiles a player received during the Charleston.
- **Search.** With 24 or fewer tiles in the wall, consider close decisions when within two tiles of winning, an opponent has at least two exposures, or the wall has at most nine tiles. Compare the top two discards if the logit gap is at most 2.5. Run both on each of eight identical sampled tables with the normal engine, a lightweight continuation policy and a limit of eight discards including the candidate. Use settlement or a heuristic payout at the horizon. Override the network only if estimated gain exceeds 0.25 plus 0.7 times the gap plus 0.85 standard errors. With an empty wall discard a joker if available. Other discards and all actual calls use any2.
- **Controls.** `CHALLENGER=any4` in the comparison example always uses the shipped player. For experimental settings choose `CHALLENGER=value`, `focused`, `hybrid` or `broad`, optionally setting `MODEL` to a checkpoint path and `WORLDS` to a sample count (default 0 for these profiles). Zero leaves the empty-wall rule in place.

## Reproduce the experiment

The original any4 evaluation bundle is separate from this checkout. These commands assume it has been unpacked to `../outputs4` with a `corpus` subdirectory. The any5 benchmark uses different cards. Use Rust, Python 3 and a fresh destination. The commands below can also run on your own corpus with the same directory structure.

```sh
# Re-run finalist selection and the benchmarks using both supplied checkpoints.
RAYON_NUM_THREADS=6 python3 scripts/reproduce.py ../outputs4/corpus ../run
# Or generate both self-play datasets and retrain before comparing.
RAYON_NUM_THREADS=6 python3 scripts/reproduce.py ../outputs4/corpus ../refit --retrain
# Compute results from the bundled per-card CSVs with no training or simulation.
python3 scripts/summarize.py ../outputs4/corpus ../outputs4
# Evaluate the embedded player's predictions and count search overrides.
cargo run --release --example diagnose -- ../outputs4/corpus/final 10 83000000001
```

Add `--validate-only` to stop after selection. Each split contains sorted, nonempty `.txt` card files. Include at least two cards in the selection and test sets. The CSV card index is zero-based in that order. Keep final results out of any later tuning. Use fresh cards for the next experiment.

1. The audit rejects physically impossible assignments and duplicate requirements, including within a split. Its key is the sorted list of (face, natural copies required, total copies required). It ignores points and concealment. The three shipped cards are excluded. The original experiment also excluded reconstructed historical examples. Those files are not distributed. To check more histories, pass one or more files of line specifications after the corpus path to the `audit` example.
2. Generate 80 self-play deals per training card using any2 for a quarter and any3 for the rest. The winner's completed assignment supplies a positive label weighted by payout. Sample other assignments at 1 in 32 and correct the exported intercept. Sample hidden ownership labels during the games for a separate logistic model. Only training and offline scoring use the opponents' actual racks. Fit both heads using Adam.
3. Generate 64 more games per card with the first checkpoint, cycling through four Charleston profiles without search. Fit the second checkpoint to both rounds combined. Reproduction creates new weights in the run directory and leaves the bundled files intact.
4. Preliminary trials on selection cards nominated the first checkpoint with `Focused` and the second with `Value`. The script repeats the final selection on these two candidates with fresh deal seeds and search enabled. Rank by mean per-card points advantage over any2 minus one across-card standard error. The second checkpoint with `Value` won this comparison. The same choice is embedded in `Any4::default()`.
5. After selection use separate final cards and deal seeds for two-versus-two, one-versus-three and controls. Each deal is repeated with the seats swapped or rotated. Report win rate and payout per seat per hand, counting wall games. Compute errors across cards, keeping each card's deals and rotations together. Matched comparisons subtract scores on the same cards and seeds.

The optional `stress` directory is a second test with different hand structures. To regenerate it in a new directory run `python3 scripts/stress.py ../extra-cards`. Its six patterns of tile multiplicities do not occur in the training, selection or main evaluation cards. The audit checks this property when that directory is present. After the first 32 cards we repeated this test with 64 additional cards and new seeds. This follow-up lives in the optional `extra` split. To regenerate its files run `python3 scripts/stress.py ../follow-up --extra`. The weights and settings stayed fixed throughout. All results describe synthetic cards in this engine. Human opponents, other rules and arbitrary future cards may behave differently.
