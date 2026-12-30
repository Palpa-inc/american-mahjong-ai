"""Run with python scripts/test_fit_policy.py. No game data required."""
import unittest
import numpy as np
from fit_policy import Net, ROOT, pair, loss_and_grad


class PolicyTest(unittest.TestCase):
    def test_backprop(self):
        # A directional difference check in each trainable layer catches
        # reversed reward signs, call indexing and residual-connection errors.
        rng = np.random.default_rng(4617)
        for kind in ("discard", "call"):
            discard = kind == "discard"
            net = Net(ROOT / "nets" / f"any2-{kind}.net")
            net.params = [a.astype(np.float64) for a in net.params]
            d = rng.normal(0, .12, (32, 775 if discard else 391))
            d[:, 0] = rng.integers(-120, 121, len(d))
            d[:, 1] = 0
            d[:, 2] = rng.integers(1, 4, len(d))
            d[:, 5:7] = rng.integers(0, 2, (len(d), 2))*25
            d[:, 3:5] = pair(net, d, discard)[0] + rng.normal(0, .1, (len(d), 2))
            def score():
                return loss_and_grad(net, d, discard, .035)
            _, gradients = score()
            for param, gradient in zip(net.params, gradients):
                direction = rng.normal(size=param.shape)
                direction /= np.linalg.norm(direction)
                eps = 1e-6
                param += direction*eps
                high = score()[0]
                param -= direction*(2*eps)
                low = score()[0]
                param += direction*eps
                self.assertAlmostEqual((high-low)/(2*eps), (gradient*direction).sum(), places=7)


if __name__ == "__main__":
    unittest.main()
