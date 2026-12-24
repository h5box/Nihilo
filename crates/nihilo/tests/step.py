"""The lever of the examples as a task: touch its tip as soon as you may, and hear about it over its cable."""

import sys
import time

import gymnasium
import numpy as np
from gymnasium.utils.env_checker import check_env

from nihilo_gym import MachineEnv, NihiloError, Simulation

project, program = sys.argv[1:3]


class Touch(MachineEnv):
    action_space = gymnasium.spaces.Discrete(2)
    # Letters heard so far, and seconds.
    observation_space = gymnasium.spaces.Box(0, 100, (2,), np.float32)
    period = 0.01

    def __init__(self, *arguments):
        super().__init__(*arguments)
        self.spread = {name: 0.05 for name in self.simulation.about["values"] if name.startswith("tip/") and name.endswith(".farads")}

    def prepare(self):
        self.simulation.step(0.1)

    def begin(self):
        self.text, self.since = b"", None

    def act(self, action):
        return {"set": {"tip/touch.pressed": float(action)}}

    def observe(self, answer):
        self.since = answer["seconds"] if self.since is None else self.since
        self.text += answer["heard"].get("hub/term", b"")
        return np.array([len(self.text), answer["seconds"] - self.since], np.float32)

    def judge(self, observation, action, answer):
        done = self.text.endswith(b"\n")
        return (1.0 if done else -0.01), done


def episode(env, seed):
    seen = [env.reset(seed=seed)]
    for _ in range(60):
        seen.append(env.step(1))
        if seen[-1][2]:
            break
    return seen


env = Touch(project, program)
check_env(env, skip_render_check=True)
one, again, other = episode(env, 1), episode(env, 1), episode(env, 2)
assert env.text == b"tip 7 touched\n", env.text
assert len(one[0][1]["values"]) > 0
assert repr(one) == repr(again), "the same seed gives the same episode"
assert one[0][1]["values"] != other[0][1]["values"]
assert 0 < one[-1][4]["amps"] < 1
begun, steps = time.monotonic(), 0
for seed in range(20):
    steps += len(episode(env, seed)) - 1
spent = time.monotonic() - begun
print(f"{steps / spent:.0f} steps of 10 ms in a second, {steps * env.period / spent:.1f} times real time; 20 resets among them")
env.close()

both = gymnasium.vector.AsyncVectorEnv([lambda: Touch(project, program)] * 2)
both.reset(seed=3)
for _ in range(3):
    seen, *_ = both.step([0, 1])
assert seen.shape == (2, 2)
both.close()

with Simulation(project, program) as s:
    for wrong in [
        lambda: s.step(-1),
        lambda: s.step(0.01, send={"nobody": b"x"}),
        lambda: s.step(0.01, set={"tip/touch.nothing": 1}),
        lambda: s.step(0.01, volts=["nowhere"]),
        lambda: s.vary({"tip.x": 1}),
        lambda: s.back(4),
        lambda: s._ask(do="dance"),
    ]:
        try:
            wrong()
        except NihiloError as e:
            assert e.diagnostics[0]["code"] == "T013", e
        else:
            raise AssertionError("a wrong request went through")
    # And it goes on after all that.
    assert abs(s.step(0.25, volts=["hub/V5"])["volts"]["hub/V5"] - 5) < 0.2
    assert s.seconds == 0.25
