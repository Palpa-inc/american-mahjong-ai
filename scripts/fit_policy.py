"""Fine-tune the three action layers on paired continuations from examples/branches."""
import argparse
from pathlib import Path
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
TRAINABLE = (3, 4, 5)  # tile/way encoder and table pooling stay frozen


class Net:
    def __init__(self, path):
        self.raw = np.fromfile(path, dtype="<f4")
        self.layers = []
        at = 1
        for _ in range(int(self.raw[0])):
            n, m = map(int, self.raw[at:at+2])
            at += 2
            self.layers.append(self.raw[at:at+(n+1)*m].reshape(n+1, m))
            at += (n+1)*m
        assert at == self.raw.size and len(self.layers) == 7
        self.params = [self.layers[k] for k in TRAINABLE]

    def forward(self, x):
        a, b, c = self.params
        h = np.maximum(x @ a[:-1] + a[-1], 0)
        z = np.maximum(h @ b[:-1] + b[-1], 0)
        return (h + z) @ c[:-1] + c[-1], (x, h, z)

    def backward(self, cache, grad):
        x, h, z = cache
        _, b, c = self.params
        dy = grad @ c[:-1].T
        dz = dy * (z > 0)
        dh = (dy + dz @ b[:-1].T) * (h > 0)
        return [np.vstack([u.T @ v, v.sum(axis=0)])
                for u, v in [(x, dh), (h, dz), (h+z, grad)]]


def read(root, kind):
    width = 775 if kind == "discard" else 391
    data = np.fromfile(root / (kind + ".bin"), dtype="<f4").reshape(-1, width)
    assert len(data) and np.isfinite(data).all()
    assert (data[:, 3] >= data[:, 4]).all()
    assert (data[:, 1] != data[:, 2]).all()
    return data


def pair(net, data, discard):
    x = data[:, 7:].reshape(-1, 384)
    y, cache = net.forward(x)
    if discard:
        logits = y[:, 0].reshape(-1, 2)
    else:
        logits = np.take_along_axis(y, data[:, 1:3].astype(int), axis=1)
    return logits, y, cache


def sigmoid(x):
    return 1 / (1 + np.exp(-np.clip(x, -25, 25)))


def loss_and_grad(net, data, discard, hold):
    logits, y, cache = pair(net, data, discard)
    # Compare the alternative to the original choice on the same deal. The
    # advantage is known for both actions, so no propensity estimate is needed.
    margin = logits[:, 1] - logits[:, 0]
    shift = margin - (data[:, 4] - data[:, 3])
    p = sigmoid(margin)
    advantage = np.clip(data[:, 0] / 100, -3, 3)
    # Minimize negative expected gain plus a quadratic trust penalty.
    loss = -advantage * p + 0.5 * hold * shift**2
    dm = -advantage * p * (1-p) + hold * shift
    grad = np.zeros_like(y)
    if discard:
        grad[:, 0] = np.stack((-dm, dm), axis=1).ravel()
        # The second output predicts immediate payment in units of 50.
        # real_cost uses claim priority and the actual jokerless multiplier.
        costs = data[:, 5:7].ravel() / 50
        v = y[:, 1]
        risk = np.exp(np.minimum(v, 12))
        loss += 0.025 * (risk - costs * v).reshape(-1, 2).sum(1)
        grad[:, 1] = 0.025 * (risk - costs)
    else:
        ids = np.arange(len(data))
        grad[ids, data[:, 1].astype(int)] = -dm
        grad[ids, data[:, 2].astype(int)] = dm
    return loss.mean(), net.backward(cache, grad / np.float32(len(data)))


def metrics(net, data, discard):
    logits = np.concatenate([pair(net, data[i:i+2048], discard)[0]
                             for i in range(0, len(data), 2048)])
    old = data[:, 4]-data[:, 3]
    new = logits[:, 1]-logits[:, 0]
    diff = (sigmoid(new)-sigmoid(old)) * data[:, 0]
    return (np.abs(logits-data[:, 3:5]).max(), np.sqrt(np.mean((new-old)**2)),
            (new > 0).mean(), diff.mean(), diff.std(ddof=1)/np.sqrt(len(data)))


def fit(kind, training, validation, dest, epochs):
    discard = kind == "discard"
    net = Net(ROOT / "nets" / f"any2-{kind}.net")
    original = net.raw.copy()
    train, val = read(training, kind), read(validation, kind)
    for tag, data in (("train", train), ("selection", val)):
        error = metrics(net, data, discard)[0]
        print(f"{kind} {tag} n={len(data)} changed_return={np.count_nonzero(data[:,0])} "
              f"max_initial_logit_error={error:.7f}", flush=True)
        assert error < 0.002, "Python forward pass disagrees with Rust"
    rng = np.random.default_rng(91982)
    batch = 512
    moment = [np.zeros_like(p) for p in net.params]
    variance = [np.zeros_like(p) for p in net.params]
    step = 0
    steps = epochs * ((len(train) + batch-1) // batch)
    hold = 0.045 if discard else 0.035
    for epoch in range(1, epochs+1):
        order = rng.permutation(len(train))
        for start in range(0, len(train), batch):
            step += 1
            rows = train[order[start:start+batch]]
            _, gradients = loss_and_grad(net, rows, discard, hold)
            norm = np.sqrt(sum(float(np.sum(g*g)) for g in gradients))
            rate = (0.00011 if discard else 0.00007) * min(1, step/12)
            rate *= 0.55 + 0.45 * np.cos(np.pi * step / steps)
            for p, g, m, v in zip(net.params, gradients, moment, variance):
                g /= max(1., norm)
                m *= 0.9
                m += 0.1 * g
                v *= 0.999
                v += 0.001 * g*g
                p -= rate * (m/(1-0.9**step)) / (np.sqrt(v/(1-0.999**step)) + 1e-8)
        assert np.isfinite(net.raw).all()
        _, rms, flips, gain, err = metrics(net, val, discard)
        print(f"{kind} epoch {epoch} validation shift_rms={rms:.5f} "
              f"switched={flips:.3%} paired_soft_gain={gain:+.5f} +/- {err:.5f}", flush=True)
        net.raw.tofile(dest / f"e{epoch}-{kind}.net")
    assert np.any(original != net.raw)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("train", "validation", "dest"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--epochs", type=int, default=5)
    args = parser.parse_args()
    args.dest.mkdir(exist_ok=True, parents=True)
    for kind in ("discard", "call"):
        fit(kind, args.train, args.validation, args.dest, args.epochs)


if __name__ == "__main__":
    main()
