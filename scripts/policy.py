"""Reproduce paired policy training, checkpoint selection and frozen benchmarks."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
from reproduce import score

REPO = Path(__file__).resolve().parent.parent
BIN = REPO / "target/release/examples"


def run(*args, out=None, **env):
    settings = dict(os.environ)
    for name in ("OPPONENT", "CHALLENGER", "DISCARD_NET", "CALL_NET", "WORLDS", "MODEL"):
        settings.pop(name, None)
    settings.update({k: str(v) for k, v in env.items()})
    print(*args, env, flush=True)
    if out is None:
        subprocess.run(args, env=settings, cwd=REPO, check=True)
    else:
        with out.open("w") as stream:
            subprocess.run(args, env=settings, cwd=REPO, check=True, stdout=stream)


def train(corpus, work):
    for split, n, first in (("train", 48, 92000000001), ("select", 16, 92100000001)):
        run(BIN / "branches", corpus / split, work / split, str(n), str(first),
            out=work / (split + ".log"))
    run(sys.executable, REPO / "scripts/fit_policy.py", work / "train", work / "select",
        work, out=work / "fit.log")


def duel(cards, out, prefix, opponent, deals, seed, seats="pairs"):
    run(BIN / "compare", str(deals), str(seed), "0", "1", seats, cards,
        out=out, CHALLENGER="finetuned", OPPONENT=opponent,
        DISCARD_NET=str(prefix)+"-discard.net", CALL_NET=str(prefix)+"-call.net")


def select(corpus, work, checkpoints):
    ranks = []
    for name in ("e1", "e5"):
        path = work / f"select-{name}.csv"
        duel(corpus / "select", path, checkpoints / name, "any4", 64, 93000000001)
        ranks.append((score(path), name))
    _, name = max(ranks)
    for kind in ("discard", "call"):
        shutil.copyfile(checkpoints / f"{name}-{kind}.net", work / f"selected-{kind}.net")
    print("selection", ranks, name, flush=True)
    (work / "selection.txt").write_text(f"{ranks}\n{name}\n")
    return work / "selected"


def benchmark(corpus, work, prefix):
    # No settings change between opponents, seat layouts or card distributions.
    duel(corpus / "final", work / "pairs.csv", prefix, "any2", 120, 94000000001)
    duel(corpus / "final", work / "vs-any4.csv", prefix, "any4", 160, 95000000001)
    duel(corpus / "final", work / "solo.csv", prefix, "any2", 40, 96000000001, "solo")
    run(BIN / "compare", "120", "94000000001", "0", "1", "pairs", corpus / "final",
        out=work / "any4-control.csv", CHALLENGER="any4", OPPONENT="any2")
    if (corpus / "stress").is_dir():
        duel(corpus / "stress", work / "stress.csv", prefix, "any2", 100, 97000000001)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("work", type=Path, help="fresh output directory")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--refit", action="store_true", help="regenerate continuations and fit both networks")
    mode.add_argument("--checkpoints", type=Path, help="directory containing e1 and e5 networks")
    parser.add_argument("--validate-only", action="store_true")
    args = parser.parse_args()
    work, corpus = args.work.resolve(), args.corpus.resolve()
    work.mkdir(parents=True, exist_ok=False)
    run("cargo", "build", "--release", "--examples", "--locked", "-j", "2")
    run(BIN / "audit", corpus)
    prefix = REPO / "nets/any5"
    if args.refit:
        train(corpus, work)
    if args.refit or args.checkpoints:
        prefix = select(corpus, work, work if args.refit else args.checkpoints.resolve())
    if not args.validate_only:
        benchmark(corpus, work, prefix)
        from policy_report import report
        report(corpus, work)


if __name__ == "__main__":
    main()
