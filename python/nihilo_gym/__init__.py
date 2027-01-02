"""Devices and machines simulated by Nihilo, for programs that learn or control.

`Simulation` steps a project through `nihilo step`: bytes go in and out at the serial cables, over the
real wires and through the real firmware of the machine. `Live` does the same to one that `nihilo dev` runs,
while others look on. `MachineEnv` makes an environment of Gymnasium of it. Nothing here is compiled; the program `nihilo` has to be installed.
"""

import collections
import json
import math
import pathlib
import struct
import subprocess

import gymnasium

__all__ = ["Live", "MachineEnv", "NihiloError", "Picture", "Simulation"]

Picture = collections.namedtuple("Picture", "seconds width height pixels")
Picture.__doc__ = """What a camera saw at that simulated time: red, green and blue of each pixel, rows from the top down."""


class NihiloError(RuntimeError):
    """What the simulation refused; `diagnostics` is the list that `nihilo --json` would give."""

    def __init__(self, diagnostics):
        super().__init__("; ".join(f"{d['code']}: {d['message']} ({d.get('help') or 'no hint'})" for d in diagnostics))
        self.diagnostics = diagnostics


class Simulation:
    """A project that runs as fast as it goes and stands still between two calls.

    `about` has all names: `terminals`, `stimuli` with their range, `nets`, and `values`, the numbers of all
    parts such as `hub/r1.r.ohms`; of a machine also `joints` and `links`.
    """

    def __init__(self, project, program="nihilo", exact=False):
        command = [program, "-C", str(project), "step"] + (["--exact"] if exact else [])
        self._process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.about = self._read()
        self.seconds = 0.0

    def _read(self):
        line = self._process.stdout.readline()
        if not line:
            raise RuntimeError(f"`nihilo step` has ended with code {self._process.wait()}")
        answer = json.loads(line)
        if "error" in answer:
            raise NihiloError(answer["error"])
        return answer

    def _ask(self, **request):
        self._process.stdin.write(json.dumps(request).encode() + b"\n")
        self._process.stdin.flush()
        answer = self._read()
        self.seconds = answer["seconds"]
        return answer

    def step(self, seconds, send=None, set=None, volts=()):
        """Sends bytes to terminals and turns stimuli, then moves on. The answer has `heard`, bytes by terminal, and
        `log`, what parts have said; with `volts` the voltages of these nets at the end; of a
        machine `joints`: `angle`, `speed` and `torque` of each as they are in truth, which no program on the machine knows, `things`, where
        each that is loose in its scene stands, `at` and `turn`, and `touching`, what presses on what with how many newtons."""
        send = {name: data.hex() for name, data in (send or {}).items()}
        answer = self._ask(do="step", seconds=float(seconds), send=send, set=set or {}, volts=list(volts))
        answer["heard"] = {name: bytes.fromhex(data) for name, data in answer["heard"].items()}
        answer.setdefault("log", [])
        return answer

    def touch(self, place=None, load=None, block=None, push=None):
        """What the world does to the bodies of a machine, from now on: `place` puts joints somewhere, at rest, and what is
        loose in its scene, `{"cup": {"at": [0.1, 0, 0.2], "turn": [1, 0, 0, 0]}}`, m and a quaternion w, x, y, z; `load`
        twists them, in N m; `block` holds them (True) or lets go (False); `push` presses on links and things:
        `{"arm": {"newtons": [1, 0, 0], "at_mm": [0, 0, 180]}}`. It lasts until something else is said about the same."""
        push = {name: {k: [float(x) for x in v] for k, v in p.items()} for name, p in (push or {}).items()}
        plain = lambda x: {k: [float(v) for v in x[k]] for k in x} if isinstance(x, dict) else float(x)
        place, load = [{name: plain(x) for name, x in (d or {}).items()} for d in (place, load)]
        return self._ask(do="touch", place=place, load=load, block=block or {}, push=push)

    def keep(self):
        """Remembers everything as it is now and gives its number."""
        return self._ask(do="keep")["kept"]

    def back(self, to):
        """Everything is as it was when `keep` gave this number."""
        self._ask(do="back", to=to)

    def vary(self, values):
        """Gives parts other values than the source: `{"hub/r1.r.ohms": 1010.0}`."""
        self._ask(do="vary", values=values)

    def counts(self):
        """Amperes and watts of supply and parts since the last time."""
        return self._ask(do="counts")

    def close(self):
        if self._process.poll() is None:
            self._process.stdin.close()
            try:
                self._process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self._process.kill()
                self._process.wait()
        self._process.stdout.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


class Live(Simulation):
    """A project that `nihilo dev` runs, for a brain that has a page and others beside it. The same calls as those of
    `Simulation`. It needs the package `websockets`.

    With `nihilo dev --steps` it stands still between two calls. By the clock it does not: `step(0.02)` again and again
    answers 50 times a second, at once if the brain is late, and whoever is silent for a second commands no more.
    `address` is what `nihilo dev` prints for programs; without it `project` says where it runs.
    """

    def __init__(self, project=".", address=None):
        from websockets.sync.client import connect

        address = address or (pathlib.Path(project) / "build/dev/wire").read_text()
        self._wire = connect(address, max_size=None).__enter__()
        self._wire.send('{"do":"listen","id":"listen"}')
        self.about = json.loads(self._wire.recv())
        self.seconds = self.about["seconds"]
        # Simulated seconds for each of the clock, as it was told last: 1 if it keeps up.
        self.pace = math.nan
        # The newest picture of each camera that somebody looks through.
        self.pictures = {}
        self._looks = {}
        self._read()
        if self.about["name"] is None:
            # It is being built: this answer comes when it runs, or cannot.
            now = self._ask(do="now")
            if self.about["name"] is None:
                # A source with mistakes fails its check and is not built at all.
                raise NihiloError((now["failed"] or now["check"])["diagnostics"])

    def _hear(self):
        """One message; what nobody has asked for gives nothing."""
        message = self._wire.recv()
        if isinstance(message, bytes):
            if message[0] == 3:
                rows, _, seconds, width, height = struct.unpack_from("<HIdHH", message, 2)
                if rows in self._looks:
                    self.pictures[self._looks[rows]] = Picture(seconds, width, height, message[20:])
            return None
        said = json.loads(message)
        if said.get("told") == "new":
            # It has been changed while it ran: other names, and no snapshots.
            self.about = {**self.about, **said["hello"]}
        elif said.get("told") == "pace":
            self.pace = said["pace"]
        return None if "told" in said else said

    def _read(self):
        while (answer := self._hear()) is None:
            pass
        if "error" in answer:
            raise NihiloError(answer["error"])
        return answer

    def _ask(self, **request):
        self._wire.send(json.dumps(request))
        answer = self._read()
        self.seconds = answer["seconds"]
        return answer

    def sees(self, camera, mode=0, one_in=1, **how):
        """From now on `pictures[camera]` is the newest picture of this camera: one of `one_in` that it takes, in one of the
        modes that `about["cameras"]` names. It gets here when the source says so (`late`), so it shows how things were.
        `light=50` is how many lx there are instead of those of the source, `noise=False` and `exposure=False` leave these out.
        Asked again, the camera does as it was told last."""
        for rows in [rows for rows, name in self._looks.items() if name == camera]:
            self._ask(do="stop", rows=rows)
            del self._looks[rows]
        said = self._ask(do="sees", of=[camera], mode=mode, one_in=one_in, **how)
        self._looks[said["rows"]] = camera

    def restart(self):
        """The device begins anew at 0 s, and nothing has been done to it."""
        self._ask(do="restart")
        self.pictures.clear()

    def go(self, **to):
        """Orders joints to places, rad or m, in the words of `commands` of the source, and does not wait for them."""
        self._ask(do="go", to=to)

    def play(self, scenario):
        """The device begins anew at 0 s and plays this scenario of its source."""
        self._ask(do="play", scenario=scenario)
        self.pictures.clear()

    def gives(self):
        """Gives the command back: somebody else may order now, such as a program that writes to a port of `--ports`."""
        self._ask(do="give")

    def waits(self):
        """For the next picture, by the clock."""
        before = {name: picture.seconds for name, picture in self.pictures.items()}
        while all(before.get(name) == picture.seconds for name, picture in self.pictures.items()):
            self._hear()

    def close(self):
        self._wire.close()


class MachineEnv(gymnasium.Env):
    """An environment whose actions and observations go over the wires of a simulated machine.

    A task is a class of its own with `action_space`, `observation_space` and

    - `prepare()`: what has to happen before the first episode: wait for the firmware, move to the start;
    - `begin()`: what the task itself remembers of an episode starts anew;
    - `act(action)`: what an action is on the wire, as arguments of `Simulation.step`: `{"send": {"hub/term": b".."}}`;
    - `observe(answer)`: the observation, from the answer to that step;
    - `judge(observation, action, answer)`: reward, and whether the episode is over.

    `period` is the time from one action to the next, s. `spread` says how far numbers of parts are off from one episode
    to the next, as a share: `{"hub/r1.r.ohms": 0.01}`. They are drawn evenly, from the seed of `reset`.
    """

    metadata = {"render_modes": []}
    period = 0.02
    spread = {}

    def __init__(self, project, program="nihilo", exact=False):
        self.simulation = Simulation(project, program, exact)
        self._start = None

    def prepare(self):
        pass

    def begin(self):
        pass

    def act(self, action):
        raise NotImplementedError

    def observe(self, answer):
        raise NotImplementedError

    def judge(self, observation, action, answer):
        raise NotImplementedError

    def reset(self, *, seed=None, options=None):
        super().reset(seed=seed)
        if self._start is None:
            missing = [name for name in self.spread if name not in self.simulation.about["values"]]
            if missing:
                raise ValueError(f"the machine has no values {', '.join(missing)}")
            self.prepare()
            self._start = self.simulation.keep()
        self.simulation.back(self._start)
        drawn = {}
        for name, share in self.spread.items():
            drawn[name] = self.simulation.about["values"][name] * (1 + self.np_random.uniform(-share, share))
        if drawn:
            self.simulation.vary(drawn)
        self.begin()
        self.simulation.counts()  # those of the preparation are nobody's
        return self.observe(self.simulation.step(0.0)), {"values": drawn}

    def step(self, action):
        answer = self.simulation.step(self.period, **self.act(action))
        observation = self.observe(answer)
        reward, over = self.judge(observation, action, answer)
        counts = self.simulation.counts()
        info = {"seconds": answer["seconds"], "log": answer["log"], "amps": counts["amps"], "peak_amps": counts["peak_amps"]}
        return observation, float(reward), bool(over), False, info

    def close(self):
        self.simulation.close()
