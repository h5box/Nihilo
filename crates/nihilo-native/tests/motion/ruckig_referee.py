"""Compares `firmware/motion` with Ruckig (https://github.com/pantor/ruckig, MIT), which finds the
fastest way there is.

    ruckig_referee.py <program made of motion_case.c>
"""
import subprocess
import sys

import numpy as np
import ruckig


def fastest(case):
    """Seconds for one joint, or for several that arrive together."""
    n = len(case)
    ask, answer = ruckig.InputParameter(n), ruckig.Trajectory(n)
    columns = [list(map(float, c)) for c in zip(*case)]
    ask.current_position, ask.current_velocity, ask.current_acceleration = columns[:3]
    ask.target_position, ask.max_velocity, ask.max_acceleration, ask.max_jerk = columns[3:]
    result = ruckig.Ruckig(n).calculate(ask, answer)
    assert result in (ruckig.Result.Working, ruckig.Result.Finished), result
    return answer.duration


def main(program):
    random = np.random.default_rng(7)

    def joint(moving):
        v, a, j = random.uniform(0.2, 8), random.uniform(0.5, 60), 10 ** random.uniform(0.5, 4)
        # An acceleration that can be taken back before the speed is too high.
        acc = moving * random.uniform(-1, 1) * min(a, np.sqrt(v * j))
        speed = moving * random.uniform(-1, 1) * (v - acc * acc / (2 * j))
        return [random.uniform(-3, 3), speed, acc, random.uniform(-3, 3), v, a, j]

    kinds = {
        "one, from rest": [[joint(0)] for _ in range(3000)],
        "six, from rest": [[joint(0) for _ in range(6)] for _ in range(500)],
        "one, moving": [[joint(1)] for _ in range(3000)],
        "six, moving": [[joint(1) for _ in range(6)] for _ in range(500)],
    }
    for kind, cases in kinds.items():
        cases = [[[float(np.float32(x)) for x in j] for j in c] for c in cases]
        text = "\n".join(" ".join([str(len(c))] + [repr(x) for j in c for x in j]) for c in cases)
        out = subprocess.run([program], input=text, capture_output=True, text=True, check=True).stdout.splitlines()
        assert len(out) == len(cases)
        slower = []
        for case, line in zip(cases, out):
            rows = np.array(line.split(), float).reshape(len(case), 8)
            # A jerk is the difference of two looks: 4000 of them share the digits of the time.
            for (x, v0, a0, to, v, a, j), (t, speed, pull, jerk, jump, kick, late, end) in zip(case, rows):
                size = max(abs(x), abs(to), 1.0)
                assert speed <= v * 1.0002 and pull <= a * 1.0002 and jerk <= j * 1.001 + 1e-6 * a * 4000 / t, (case, line)
                # What the trapezoidal rule can be off by between two looks, and single precision.
                step = t / 4000
                assert jump < a * step**2 + 2e-6 * size and kick < min(2 * a, j * step) * step + 2e-6 * v, (case, line)
                assert abs(late) < 5e-6 * size and end == 0, (case, line)
            theirs = fastest(case)
            slower.append(rows[:, 0].max() / theirs - 1)
        slower = np.array(slower)
        assert slower.min() > -1e-5, "faster than the fastest"
        if "rest" in kind:
            assert slower.max() < 2e-5
        else:
            assert (slower > 1e-3).mean() < 0.025 and slower.max() < 0.3
        print(f"{kind}: {len(cases)} cases, longer than the fastest way by {slower.mean():.2e} on the average, {slower.max():.2e} at most, {slower.min():.2e} at least; more than 1e-3: {(slower > 1e-3).mean():.3f}")


if __name__ == "__main__":
    main(*sys.argv[1:])
