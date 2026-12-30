"""Train and compare on separate sets of card files. No remote jobs or downloads."""
import argparse
import csv
import math
import os
from pathlib import Path
import statistics
import subprocess

REPO = Path(__file__).resolve().parent.parent
BIN = REPO / "target/release/examples"
# These two finalists were nominated in preliminary experiments.
CANDIDATES = (("round1", "focused"), ("round2", "value"))


def run(program, *args, stdout=None, **settings):
    env = dict(os.environ)
    for k in ("CHALLENGER", "WORLDS", "MODEL", "OPPONENT"):
        env.pop(k, None)
    env.update({k: str(v) for k, v in settings.items()})
    subprocess.run([str(BIN / program), *map(str, args)], cwd=REPO,
                   check=True, stdout=stdout, env=env)


def train(cards, work):
    for name, count, first, model in [
        ("book", 80, 78000000001, []),
        ("learned", 64, 78100000001, [work / "round1.txt"]),
    ]:
        run("selfplay", cards, work / name, count, first, *model)
        if name == "book":
            run("learn", cards, work / name, work / "round1.txt")
    both = work / "combined"
    both.mkdir(exist_ok=True)
    for card in cards.glob("*.txt"):
        dest = both / (card.stem + ".games")
        dest.write_bytes(b"".join((work / d / dest.name).read_bytes()
                                  for d in ("book", "learned")))
    run("learn", cards, both, work / "round2.txt")


def score(path):
    # Equal card weights. Subtract one across-card SE to penalize variability.
    with path.open() as f:
        edges = [float(row["edge"]) for row in csv.DictReader(f)]
    return statistics.mean(edges) - statistics.stdev(edges) / math.sqrt(len(edges))


def duel(output, cards, model, profile, worlds, n, first, seating="pairs"):
    with output.open("w") as f:
        run("compare", n, first, 0, 1, seating, cards, stdout=f,
            MODEL=model, CHALLENGER=profile, WORLDS=worlds)


def select(cards, work, models):
    ranks = []
    for name, profile in CANDIDATES:
        path = work / (name + "-select.csv")
        duel(path, cards, models / (name + ".txt"), profile, 8, 80, 79200000001)
        ranks.append((score(path), name, profile))
    _, name, profile = max(ranks)
    print("Selected", name, profile, "on validation cards", flush=True)
    (work / "selected.txt").write_text(f"{name} {profile}\n")
    return models / (name + ".txt"), profile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path, help="contains train, select and final subdirectories")
    parser.add_argument("work", type=Path, help="a new output directory")
    parser.add_argument("--retrain", action="store_true", help="generate self-play and refit both checkpoints")
    parser.add_argument("--validate-only", action="store_true", help="do not play the final set")
    args = parser.parse_args()
    root = args.corpus.resolve()
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=False)
    subprocess.run(["cargo", "build", "--release", "--locked", "--examples", "-j", "2"],
                   cwd=REPO, check=True)
    run("audit", root)
    if args.retrain:
        train(root / "train", work)
    model, profile = select(root / "select", work, work if args.retrain else REPO / "nets")
    if args.validate_only:
        return
    # Freeze all choices before these calls. Only seat layout and search vary.
    duel(work / "pairs.csv", root / "final", model, profile, 8, 120, 81000000001)
    duel(work / "solo.csv", root / "final", model, profile, 8, 40, 82000000001, "solo")
    duel(work / "no-search.csv", root / "final", model, profile, 0, 120, 81000000001)
    duel(work / "any3.csv", root / "final", model, "any3", 0, 120, 81000000001)
    if (root / "stress").is_dir():
        duel(work / "stress.csv", root / "stress", model, profile, 8, 100, 84010000001)
    if (root / "extra").is_dir():
        duel(work / "extra.csv", root / "extra", model, profile, 8, 100, 85010000001)
    from summarize import report
    report(root, work)


if __name__ == "__main__":
    main()
