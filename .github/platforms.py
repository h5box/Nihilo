"""What the finished program makes of the examples, and whether it is the same on every system.

    platforms.py run DIR        # `nihilo` from PATH, the examples from beside this file
    platforms.py compare DIR    # results-TARGET/ of each system, against the first
"""

import json
import pathlib
import shutil
import subprocess
import sys

EXAMPLES = pathlib.Path(__file__).resolve().parent.parent / "examples"
COMMANDS = ["check", "solids", "sim", "fab"]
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
# How long it took is another matter.
TIMES = {"host_seconds"}


def timeless(value):
    if isinstance(value, dict):
        return {k: timeless(v) for k, v in value.items() if k not in TIMES}
    return [timeless(v) for v in value] if isinstance(value, list) else value


def run(out):
    failed = []
    nihilo = shutil.which("nihilo") or sys.exit("nihilo is not in PATH")
    for example in sorted(p for p in EXAMPLES.iterdir() if (p / "nihilo.toml").is_file()):
        at = out / example.name
        shutil.copytree(example, at, ignore=shutil.ignore_patterns("build"))
        # A machine has no solids of its own, those of its devices are in what `fab` writes.
        for command in [c for c in COMMANDS if c != "solids" or "[machine]" not in (at / "nihilo.toml").read_text()]:
            done = subprocess.run([nihilo, "--json", command], cwd=at, stdout=subprocess.PIPE, timeout=1500)
            try:
                said = timeless(json.loads(done.stdout))
            except ValueError:
                said = {"ok": None, "said": done.stdout.decode(errors="replace")}
            # Where it lies here is no difference either.
            text = json.dumps(said, indent=1).replace(json.dumps(str(at))[1:-1], "HERE")
            (at / f"{command}.json").write_bytes(text.encode())
            print(f"{example.name}: {command} ends with {done.returncode}", flush=True)
            # 1 is what it says of an example with a mistake in it. CI of the main line asks for examples without one;
            # here it has to be the same mistake everywhere.
            if done.returncode not in (0, 1) or said["ok"] is None:
                failed.append(f"{example.name}: {command}: {json.dumps(said)[:2000]}")
        for cache in list(at.rglob("build/cache")):
            shutil.rmtree(cache)
    lines = "".join(json.dumps({"jsonrpc": "2.0", **m}) + "\n" for m in TALK)
    done = subprocess.run([nihilo, "mcp"], input=lines.encode(), cwd=out, stdout=subprocess.PIPE, timeout=60)
    (out / "mcp.txt").write_bytes(done.stdout)
    if done.returncode or b'"id":2' not in done.stdout.replace(b" ", b""):
        failed.append(f"mcp ends with {done.returncode}: {done.stdout[:2000]}")
    sys.exit("\n".join(failed) or 0)


def compare(root):
    systems = sorted(p for p in root.iterdir() if p.is_dir())
    files = [{p.relative_to(s).as_posix(): p.read_bytes() for p in s.rglob("*") if p.is_file()} for s in systems]
    if len(systems) < 2 or not files[0]:
        sys.exit("nothing to compare")
    wrong = 0
    for system, found in zip(systems[1:], files[1:]):
        for name in sorted(files[0].keys() | found.keys()):
            if files[0].get(name) != found.get(name):
                wrong += 1
                print(f"{system.name}: {name} differs from {systems[0].name}")
    print(f"{len(files[0])} files, {len(systems)} systems, {wrong} differences")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    {"run": run, "compare": compare}[sys.argv[1]](pathlib.Path(sys.argv[2]).resolve())
