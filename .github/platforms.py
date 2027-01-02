"""What the finished program makes of the examples, and whether it is the same on every system.

    platforms.py run DIR GROUP  # `nihilo` from PATH, the examples from beside this file
    platforms.py compare DIR    # results.TARGET.GROUP/ of all systems, each system against the first
"""

import hashlib
import json
import math
import pathlib
import re
import shutil
import subprocess
import sys

EXAMPLES = pathlib.Path(__file__).resolve().parent.parent / "examples"
# All attacks on these, and the search for a test of their boards, take longer than the machines of GitHub are given here. So of
# them only the draft is made and compared, what it says and the pictures of the board: no files for the factory, no attacks, no
# firmware gone mad.
DRAFTS = {"arm-driver", "brain", "door-sign", "joint24"}
# Of a machine whose `fab` takes as long, the devices that are no example of their own are drafted. The templates among them go through
# all of `fab` in ci.yml. Nothing in its list: what the machine is made of are examples, or stand in the list of another.
DEVICES = {
    "arm": ["board"],
    "arm6": ["hub"],
    "blower": ["drive", "grip"],
    "duck": ["board"],
    "fetch": ["eye"],
    "gripper": ["board"],
    "so101": [],
    "two-legs": ["board"],
}
# Eight attempts at the 226 parts of the duck's board took 39 of the 60 minutes that a machine has here.
DRAFT = ["fab", "--draft", "--effort", "2"]
# What a machine gets that has a part of its own, and `rest` is whatever is not named: the others, and the first hour with a new program.
# One has 60 minutes, and that of Windows takes them for what a quicker one does in 40.
APART = {
    "arms": ["arm6", "joint24"],
    "blower": ["blower"],
    "boards": ["brain", "door-sign", "room-climate", "sentinel"],
    "duck": ["duck"],
}
# 62 boards at once take hours as long as each is played down to its last capacitor (plan/small.md), and they are those of
# examples/blind, which is not copied here. `cargo test` checks it.
LATER = {"busbars"}
GROUPS = [*APART, "rest"]
FIRST = [
    ["init", ".", "--name", "lamp"],
    ["check"],
    ["sim"],
    ["redteam"],
    ["fab"],
    ["view"],
    ["deploy"],
    ["parts", "ldo"],
    ["explain", "language"],
    ["decompile", "build/fab", "--out", "again"],
    ["fit", "arm.urdf", "record.csv", "--out", "found.xml"],
]
ARM = """<robot name="arm">
 <link name="base"/>
 <link name="fore"><inertial><origin xyz="0.1 0 0"/><mass value="0.2"/><inertia ixx="1e-4" iyy="8e-4" izz="8e-4" ixy="0" ixz="0" iyz="0"/></inertial></link>
 <joint name="elbow" type="revolute"><parent link="base"/><child link="fore"/><axis xyz="0 0 1"/><limit lower="-1" upper="1" effort="3" velocity="6"/></joint>
</robot>
"""
# To `nihilo mcp`, a line each
TALK = [
    {
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}},
    },
    {"method": "notifications/initialized"},
    {"id": 2, "method": "tools/list"},
]
# How long it took is another matter, and how much faster than the clock that was.
TIMES = {"host_seconds", "pace"}
# What is never the fault of an example: C that does not compile on this system, a simulation that died.
SYSTEM = {"S010", "S021"}
# So is how long a draft says that the rest would take on this computer.
WOULD_TAKE = re.compile(r"(?<=, roughly )[0-9.]+ (s|min|h)(?=, and `nihilo fab` does it$)")


def timeless(value):
    if isinstance(value, dict):
        kept = {k: timeless(v) for k, v in value.items() if k not in TIMES}
        if isinstance(kept.get("no_coverage"), str):
            kept["no_coverage"] = WOULD_TAKE.sub("SOME TIME", kept["no_coverage"])
        return kept
    return [timeless(v) for v in value] if isinstance(value, list) else value


def tell(nihilo, at, name, words, failed):
    """Keeps what `nihilo` says to `words` in `at` as `name`.json, and whether it broke."""
    done = subprocess.run([nihilo, "--json", *words], cwd=at, stdout=subprocess.PIPE, timeout=2400)
    try:
        said = timeless(json.loads(done.stdout))
    except ValueError:
        said = {"ok": None, "said": done.stdout.decode(errors="replace")}
    # Where it lies here is no difference either.
    text = json.dumps(said, indent=1).replace(json.dumps(str(at))[1:-1], "HERE")
    (at / f"{name}.json").write_bytes(text.encode())
    print(f"{at.name}: {name} ends with {done.returncode}", flush=True)
    # 1 is what it says of an example with a mistake in it. CI of the main line asks for examples without one;
    # here it has to be the same mistake everywhere.
    ours = [d for d in said.get("diagnostics") or [] if d.get("code") in SYSTEM]
    if done.returncode not in (0, 1) or said["ok"] is None or ours:
        failed.append(f"{at.name}: {name}: {json.dumps(ours or said)[:2000]}")
    return done.returncode


def tidy(at):
    """Takes away what belongs to this computer: what is kept, how a `dev` went that ran here, and where the boards of a machine lie that is judged in full."""
    for own in [*at.rglob("build/cache"), *at.rglob("build/dev")]:
        shutil.rmtree(own)
    for lies in list(at.rglob("build/judge/*/nihilo.toml")):
        lies.unlink()


def first_hour(nihilo, out, failed):
    """What somebody does with a new program, in a directory of the kind that people have: every command has to work."""
    at = out / "\u65b0 Ger\u00e4t" / "first"
    at.mkdir(parents=True)
    (at / "arm.urdf").write_bytes(ARM.encode())
    # Follows its command 30 ms late and by a tenth too little.
    rows = [(k / 100, *(0.5 * math.sin(3 * max(k / 100 - late, 0)) for late in (0, 0.03))) for k in range(400)]
    table = "".join(f"{t:.2f},{want:.6f},{0.9 * is_:.6f}\n" for t, want, is_ in rows)
    (at / "record.csv").write_bytes(("time,elbow.command,elbow.angle\n" + table).encode())
    for words in FIRST:
        if tell(nihilo, at, words[0], words, failed):
            failed.append(f"in a new project `nihilo {' '.join(words)}` fails")
    # Archives of results have simple names.
    shutil.move(at, out / "first")
    at.parent.rmdir()


def run(out, group):
    if group not in GROUPS:
        sys.exit(f"{group} is none of {GROUPS}")
    failed = []
    nihilo = shutil.which("nihilo") or sys.exit("nihilo is not in PATH")
    out.mkdir(parents=True, exist_ok=True)
    if group == "rest":
        first_hour(nihilo, out, failed)
        talk(nihilo, out, failed)
        no_board(nihilo, out, failed)
        tidy(out / "first")
    examples = sorted(p.name for p in EXAMPLES.iterdir() if (p / "nihilo.toml").is_file() and p.name not in LATER)
    apart = {name for names in APART.values() for name in names}
    if missing := (DRAFTS | set(DEVICES) | apart) - set(examples):
        sys.exit(f"no example is called {missing}")
    # All before the first command: a machine has devices that stand beside it.
    for name in examples:
        shutil.copytree(EXAMPLES / name, out / name, ignore=shutil.ignore_patterns("build"))
    mine = [name for name in examples if name not in apart] if group == "rest" else APART[group]
    for name in mine:
        at = out / name
        machine = "[machine]" in (at / "nihilo.toml").read_text()
        # A machine has no solids of its own, those of its devices are in what `fab` writes.
        made = [["check"], ["sim"]]
        if name not in DEVICES:
            made.append(["fab", "--draft"] if name in DRAFTS else ["fab"])
        for words in [*made, ["motion"]] if machine else [["solids"], *made]:
            tell(nihilo, at, words[0], words, failed)
        for device in DEVICES.get(name, []):
            tell(nihilo, at / device, "fab", DRAFT, failed)
        tidy(at)
    for name in set(examples) - set(mine):
        shutil.rmtree(out / name)
    # A machine that came later kept its own in the devices that stand beside it.
    tidy(out)
    sys.exit("\n".join(failed) or 0)


def talk(nihilo, out, failed):
    lines = "".join(json.dumps({"jsonrpc": "2.0", **m}) + "\n" for m in TALK)
    done = subprocess.run([nihilo, "mcp"], input=lines.encode(), cwd=out, stdout=subprocess.PIPE, timeout=60)
    (out / "mcp.txt").write_bytes(done.stdout)
    if done.returncode or b'"id":2' not in done.stdout.replace(b" ", b""):
        failed.append(f"mcp ends with {done.returncode}: {done.stdout[:2000]}")


def no_board(nihilo, out, failed):
    """No machine here has a board on a port: that is said, with what to do, and the device is simulated all the same."""
    port = "COM250" if sys.platform == "win32" else "/dev/ttyNOBODY"
    words = [nihilo, "--json", "dev", "--bare", "--for", "5", "--device", port]
    done = subprocess.run(words, cwd=out / "first", stdout=subprocess.PIPE, timeout=600)
    told = [json.loads(line) for line in done.stdout.splitlines()]
    closed = [t for t in told if t.get("told") == "real" and t["is"] == "closed" and t["port"] == port]
    print(f"without a board: {closed}", flush=True)
    if done.returncode or len(closed) != 1 or closed[0]["error"][0]["code"] != "T020" or not closed[0]["error"][0]["help"]:
        failed.append(f"dev --device {port} ends with {done.returncode}: {told}")


def compare(root):
    found = {}
    for part in sorted(p for p in root.iterdir() if p.is_dir()):
        _, system, group = part.name.split(".")
        files = {p.relative_to(part).as_posix(): p for p in part.rglob("*") if p.is_file()}
        found.setdefault(system, {})[group] = {name: hashlib.sha256(p.read_bytes()).digest() for name, p in files.items()}
    if len(found) < 2:
        sys.exit("nothing to compare")
    wrong = compared = 0
    for group in GROUPS:
        have = [system for system in sorted(found) if found[system].get(group)]
        # What the others made is compared all the same.
        for system in sorted(found.keys() - set(have)):
            wrong += 1
            print(f"{system}: no results of {group}")
        for system in have[1:]:
            first, its = found[have[0]][group], found[system][group]
            compared += len(first)
            for name in sorted(first.keys() | its.keys()):
                if first.get(name) != its.get(name):
                    wrong += 1
                    print(f"{system}: {name} differs from {have[0]}")
    print(f"{compared} files compared, {len(found)} systems, {wrong} differences")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    {"run": run, "compare": compare}[sys.argv[1]](pathlib.Path(sys.argv[2]).resolve(), *sys.argv[3:])
