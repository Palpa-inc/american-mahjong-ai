"""Generate an extra challenge set with new distributions of tile counts."""
import random
from itertools import permutations
import argparse
from pathlib import Path

# Each digit is the number of copies of a distinct face, in descending order.
SHAPES = {
    "sets": ("43331", "333311"),
    "five": ("5441", "54311"),
    "natural": ("332222", "422222"),
}
POLICY_SHAPES = {
    "doublequint": ("5531", "55211"),
    "singles": ("44111111", "33311111"),
    "manypairs": ("3222221", "22222211"),
}
FACES = [n + s for n in "123456789D" for s in "abc"] + list("NEWSF")


def key(shape, faces):
    # Two lines requiring the same faces under a suit permutation collide.
    return min(
        tuple(sorted((f.translate(str.maketrans("abc", "".join(suits))), size)
                     for f, size in zip(faces, shape)))
        for suits in permutations("abc")
    )


def create(target, extra=False, seen=None, policy=False):
    if seen is None:
        seen = set()
    if extra:
        create(None, False, seen)

    families = POLICY_SHAPES if policy else SHAPES
    rng = random.Random(91000000001 if policy else 85000000001 if extra else 84000000001)
    if target is not None:
        target.mkdir(parents=True)
    for group in range(16 if extra else 8):
        for i, (family, shapes) in enumerate([*families.items(), ("linked", sum(families.values(), ()))]):
            palette = rng.sample(FACES, 10) if family == "linked" else FACES
            lines = []
            for j in range(30):
                shape = shapes[j % len(shapes)]
                while True:
                    faces = rng.sample(palette, len(shape))
                    if shape[0] == "5" and faces[0] == "F":
                        faces[0], faces[1] = faces[1], faces[0]
                    k = key(shape, faces)
                    if k not in seen:
                        seen.add(k)
                        break
                tiles = [f[0] * int(n) + f[1:] for n, f in zip(shape, faces)]
                prize = 45 if shape[0] == "5" else 30
                points = "C" + str(prize + 5) if rng.randrange(4) == 0 else "X" + str(prize)
                lines.append(" ".join([*tiles, points]))
            if target is not None:
                (target / f"{group * 4 + i:03}-{family}.txt").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--policy", action="store_true", help="generate the policy challenge cards")
    mode.add_argument("--extra", action="store_true", help="generate 64 follow-up cards")
    args = parser.parse_args()
    create(args.output, args.extra, policy=args.policy)
