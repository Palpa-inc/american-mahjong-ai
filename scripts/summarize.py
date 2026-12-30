"""Summarize complete comparisons, clustering all seat rotations by card."""
import argparse
import csv
import math
from pathlib import Path
import statistics as stats


def read(root, path, split="final"):
    labels = sorted((root / split).glob("*.txt"))
    with path.open() as f:
        rows = list(csv.DictReader(f))
    if len(rows) != len(labels) or len(rows) < 2:
        raise ValueError(f"incomplete benchmark in {path}")
    for i, (row, file) in enumerate(zip(rows, labels)):
        if int(row["card"]) != i:
            raise ValueError(f"card order mismatch in {path}")
        row["family"] = file.stem.split("-")[-1]
    return rows


def mean_se(data):
    return stats.mean(data), stats.stdev(data) / math.sqrt(len(data))


def show(name, rows):
    def mean(field):
        return stats.mean(float(r[field]) for r in rows)

    margins = [float(r["edge"]) for r in rows]
    edge, error = mean_se(margins)
    plus = sum(v > 0 for v in margins)
    minus = sum(v < 0 for v in margins)
    a, b = mean("wins_a"), mean("wins_b")
    print(f"{name:<14} {len(rows):3d} cards +/0/- {plus}/{len(rows)-plus-minus}/{minus}"
          f"  edge {edge:+.3f} +/- {error:.3f}   wins {a:.3%} vs {b:.3%}"
          f"   feed {mean('feed_a'):.3%} vs {mean('feed_b'):.3%}   wall {mean('wall'):.3%}")


def contrast(name, main, control):
    if [(r["card"], r["first"], r["deals"]) for r in main] != [
            (r["card"], r["first"], r["deals"]) for r in control]:
        raise ValueError("comparison requires identical cards and seed ranges")
    differences = [float(r["edge"]) - float(c["edge"]) for r, c in zip(main, control)]
    delta, se = mean_se(differences)
    print(f"pairs minus {name}: {delta:+.4f} +/- {se:.4f} points")


def report(root, work):
    results = {}
    for key in ["pairs", "solo", "no-search", "any3", "stress", "extra"]:
        path = work / (key + ".csv")
        if key in ("any3", "stress", "extra") and not path.exists():
            continue
        rows = read(root, path, key if key in ("stress", "extra") else "final")
        results[key] = rows
        show(key, rows)
        if key in ("pairs", "solo", "stress", "extra"):
            for label in sorted({r["family"] for r in rows}):
                part = [r for r in rows if r["family"] == label]
                if len(part) > 1:
                    show("  " + label, part)
    if "stress" in results and "extra" in results:
        novel = results["stress"] + results["extra"]
        show("combined", novel)
        for label in sorted({r["family"] for r in novel}):
            group = [r for r in novel if r["family"] == label]
            if len(group) > 1:
                show("  " + label, group)
    for key in ("no-search", "any3"):
        if key in results:
            contrast(key, results["pairs"], results[key])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("work", type=Path)
    args = parser.parse_args()
    report(args.corpus, args.work)
