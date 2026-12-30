"""Summarize per-seat payouts. Use cards as independent units, including rotations."""
import argparse
import csv
from pathlib import Path
import statistics as st
from summarize import read, show, mean_se, contrast


def effects(path):
    with path.open() as stream:
        rows = [{k: int(v) for k, v in row.items()} for row in csv.DictReader(stream)]
    for key in ("discard", "call"):
        changes = [r["changed_" + key + "s"] for r in rows]
        awards = [r[key + "_points"] for r in rows]
        if not sum(changes):
            print(key, "no changed decisions")
            continue
        reward = sum(awards) / sum(changes)
        _, error = mean_se([(a - reward*c)/st.mean(changes) for a, c in zip(awards, changes)])
        better, worse = (sum(r[key+"_"+k] for r in rows) for k in ("better", "worse"))
        print(f"{key}: {sum(changes)}/{sum(r[key+'s'] for r in rows)} decisions changed. "
              f"Better {better}, worse {worse}, same {sum(changes)-better-worse}. "
              f"Isolated change {reward:+.3f} +/- {error:.3f} points per switch")


def report(root, out):
    for key in ("select-e1", "select-e5", "pairs", "vs-any4", "solo", "stress"):
        path = out / (key + ".csv")
        if not path.exists() and (key.startswith("select-") or key == "stress"):
            continue
        split = "select" if key.startswith("select-") else "stress" if key == "stress" else "final"
        rows = read(root, path, split)
        n = 1 if key == "solo" else 2
        for r in rows:
            total = float(r["wall"]) + n * float(r["wins_a"]) + (4-n) * float(r["wins_b"])
            if abs(total - 1) > 1e-6:
                raise ValueError(f"win and wall rates inconsistent at {key} card {r['card']}")
        show(key, rows)
        if key.startswith("select-"):
            continue
        for label in sorted({r["family"] for r in rows}):
            part = [r for r in rows if r["family"] == label]
            if len(part) > 1:
                show("  " + label, part)
    if (out / "any4-control.csv").exists():
        control = read(root, out / "any4-control.csv")
        show("any4 control", control)
        contrast("any4 control", read(root, out / "pairs.csv"), control)
    if (out / "effects.csv").exists():
        effects(out / "effects.csv")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    report(args.corpus, args.output)
