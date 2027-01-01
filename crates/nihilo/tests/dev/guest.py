"""A guest of the wire, on top of the `websockets` of others."""

import json
import struct

from websockets.sync.client import connect


def save(file, text):
    """All of it at once, as editors do. What is emptied first and written then may be built while it is empty."""
    new = file.with_name(f".{file.name}")
    new.write_text(text)
    new.replace(file)


class Guest:
    def __init__(self, at, **more):
        # A script reads its guests in turn. One whose turn is long in coming does not read the answers to its own pings either, and the library
        # would hang up; that pings are answered is seen in door.py.
        self.wire = connect(at, open_timeout=60, max_size=None, ping_interval=None, **more).__enter__()
        self.rows, self.told, self.count, self.pictures, self.seen = [], [], 0, [], []
        self.hello = json.loads(self.wire.recv(60))

    def send(self, **request):
        self.count += 1
        self.wire.send(json.dumps(request | {"id": self.count}))
        return self.count

    def take(self, timeout):
        """One message, put where it belongs; an answer is returned."""
        message = self.wire.recv(timeout)
        if isinstance(message, bytes):
            if message[0] in (2, 3):
                kind, channels, which, i, seconds, width, height = struct.unpack_from("<BBHIdHH", message)
                assert len(message) == 20 + channels * width * height, message[:20]
                (self.pictures if kind == 2 else self.seen).append((which, i, seconds, channels, width, height, message[20:]))
                return None
            kind, zero, rows, count, seconds = struct.unpack_from("<BBHId", message)
            assert (kind, zero) == (1, 0) and len(message) == 16 + 4 * count, message
            self.rows.append((rows, seconds, struct.unpack_from(f"<{count}f", message, 16)))
            return None
        said = json.loads(message)
        if "told" in said:
            assert "id" not in said, said
            self.told.append(said)
            return None
        return said

    def answer(self, number, timeout=60):
        while (said := self.take(timeout)) is None:
            pass
        assert said.pop("id") == number, (said, number)
        return said

    def ask(self, **request):
        return self.answer(self.send(**request))

    def refused(self, **request):
        said = self.ask(**request)
        assert set(said) == {"error"} and said["error"][0]["help"], said
        return said["error"][0]["code"], said["error"][0]["message"]

    def wait(self, what, timeout=10):
        """Until something of this kind has been told."""
        while True:
            for i, said in enumerate(self.told):
                if said["told"] == what:
                    return self.told.pop(i)
            assert self.take(timeout) is None


def described(guest):
    """The list of what there is, against the names that have always been in the first line, and against what the wire knows."""
    hello = guest.hello
    things = {t["id"]: t for t in hello["things"]}
    assert len(things) == len(hello["things"]), "something is there twice"
    of = lambda *kinds: {i: t for i, t in things.items() if t["kind"] in kinds}
    assert set(of("terminal")) == set(hello["terminals"])
    curves = of("curve")
    seen = guest.ask(do="rows", of=list(curves), every=1.0)
    assert len(seen["columns"]) == len(curves) + (6 if "base" in curves else 0), seen
    guest.ask(do="stop", rows=seen["rows"])
    hands = of("button", "switch", "plug", "wire", "slider")
    for name, t in hands.items():
        known = hello["stimuli"][name]
        assert (t["value"], t["range"], t["about"]) == (known["value"], known["range"], known["about"]), (t, known)
    # A range is what makes something that hands can move.
    assert set(hands) == {name for name, s in hello["stimuli"].items() if s["range"]}
    joints = of("joint")
    assert set(joints) == set(hello.get("joints", {})) and {t["of"] for t in joints.values()} <= set(things)
    for name, t in joints.items():
        known = hello["joints"][name]
        assert all(t.get(key) == known[key] for key in ("slides", "range", "max_torque", "driven")), (t, known)
        assert (f"position {name}" if t["slides"] else f"angle {name}") in curves
    assert {i.removeprefix("link ") for i in of("link")} == set(hello.get("links", []))
    assert hello["scenarios"] and all(s["seconds"] > 0 for s in hello["scenarios"]), hello["scenarios"]
