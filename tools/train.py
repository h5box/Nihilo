#!/usr/bin/env python3
"""The merge train: takes the branches of all sessions into one, a batch at a time.

    tools/train.py look                 what waits, and what stands out in it
    tools/train.py show <branch>        all that stands out in one branch
    tools/train.py board <branch>..     merges these into the current branch, green or not yet tested
    tools/train.py check                format, lints and codes, as GitHub will
    tools/train.py push                 hands the batch to GitHub, unless it still tests the last one
    tools/train.py ci [<commit>]        how that went: failed tests, and who touched their crate

Nothing here decides: what stands out is for a person or an agent to read.
"""
import collections
import json
import os
import pathlib
import re
import subprocess
import sys

REPO = "repos/h5box/nihilo"
MAIN = "origin/claude/trusting-ride-beymu0"
TRAIN = "claude/nihilo-campaigns"
PREFIX = "origin/claude/nihilo-"

# plan/README.md, "Working together": what each session owns. The longest beginning counts.
N, R, L = "crates/nihilo-native/", "registry/", "crates/nihilo-"
OWNERS = {
    "parts-base": [L + "ir/src/part.rs", L + "lang/src/partdef.rs", L + "check/", "crates/nihilo/tests/packages"]
    + [R + p for p in ("passive", "diode", "led", "crystal", "fuse")],
    "machine": [L + "ir/", L + "lang/", L + "check/src/machine.rs"],
    "layers": [L + "ir/src/layout.rs", L + "lang/src/device.rs", L + "geom/", L + "fab/"],
    "runtime": [N, N + "rt/", N + "src/"],
    "cpu": [N + p for p in ("src/aot", "src/ops", "src/rv32", "src/elf", "rt/nh_cpu.h", "rt/cpu.c", "rt/interp", "tests/aot")],
    "cortex": [N + p for p in ("src/thumb", "src/firmware", "rt/nh_cortex", "tests/thumb", "tests/cortex")] + [N + "fw/"],
    "stm32-motor": [R + "mcu/stm32"],
    "stm32-comms": [R + "mcu/stm32", L + "lang/src/pins.rs", N + "fw/hal"],
    "esp32": [R + "mcu/esp32c3"],
    "router": [L + "fab/src/layout"],
    "placer": [L + "fab/src/layout/place", L + "fab/src/layout/letters.rs", L + "geom/src/place.rs"],
    "power-physics": [L + "physics/", L + "lab/"],
    "parts-power": [R + p for p in ("power", "battery", "monitor")],
    "parts-motion": [R + p for p in ("transistor", "gate-driver", "motor-driver", "encoder", "imu", "load-cell")],
    "parts-signal": [R + p for p in ("comms", "analog", "logic", "memory", "clock")],
    "parts-io": [R + p for p in ("sensor", "connector", "switch", "relay", "display", "sounder", "audio", "radio")],
    "dynamics": [L + "motion/", N + "rt/nh_bodies"],
    "solids": [L + "solid/", L + "mech/"],
    "joint": ["examples/joint24", R + "motor", R + "gear", R + "firmware"],
    "arm": ["examples/arm-driver", R + "servo", R + "firmware/sts-servo"],
    "reader-sim": [N + p for p in ("rt/circuit", "rt/nh_circuit.h", "rt/nh_math", "src/circuit", "tests/circuit", "tests/spice")],
    "campaigns": [".github/", "tools/"],
}
# Everybody writes here.
SHARED = ("docs/", "plan/", "Cargo.lock", "Cargo.toml", L + "decompile/", "crates/nihilo/")

# In added lines: what may not be there, or needs a look.
SUSPECT = [
    ("unsafe", r"\bunsafe\b"),
    ("stub", r"\b(todo|unimplemented)!|\b(TODO|FIXME|XXX)\b"),
    ("ignored test", r"#\[ignore"),
    ("path of a machine", r"/home/[a-z]|/root/|/tmp/claude|scratchpad"),
    ("e-mail address", r"[\w.+-]+@(?!anthropic\.com)[\w-]+\.(com|org|net|io|cn|de)\b"),
    ("name of a session", r"session_0\w{10}"),
    ("lint switched off", r"#!?\[allow\("),
    ("licence of somebody", r"(?i)copyright|SPDX-|all rights reserved|GNU (Lesser )?General|licensed under|apache license|CC[- ]BY|public domain"),
]
NUMBER = re.compile(r"\d[\d_]*(\.\d+)?(e-?\d+)?")
LARGE = 200_000


def sh(*args, check=True):
    r = subprocess.run(args, capture_output=True, text=True, errors="replace")
    if check and r.returncode:
        sys.exit(f"{' '.join(args)}\n{r.stdout}{r.stderr}")
    return r.stdout.strip()


def git(*args, check=True):
    return sh("git", *args, check=check)


def api(path, jq):
    return sh("gh", "api", path, "--jq", jq, check=False)


def runs(commit):
    """State of the newest run of the tests for a commit: green, red, running, none."""
    query = f"{REPO}/actions/workflows/ci.yml/runs?head_sha={commit}&per_page=1"
    text = api(query, '.workflow_runs[0] | select(.) | "\\(.id) \\(.status) \\(.conclusion)"')
    if not re.fullmatch(r"\d+ \w+ \w+", text):
        return None, "none"
    number, status, conclusion = text.split()
    return number, {"success": "green", "failure": "red"}.get(conclusion, conclusion) if status == "completed" else "running"


def owner(path):
    fits = [(len(p), who) for who, all in OWNERS.items() for p in all if path.startswith(p)]
    longest = max((n for n, _ in fits), default=0)
    return {who for n, who in fits if n == longest}


def looks_like_test(path):
    return "/tests/" in path or path.endswith("tests.rs") or "/test/" in path


def findings(name, tip, base):
    """What stands out in what a branch adds to the point where it left the train."""
    out = []
    diff = git("diff", "--no-ext-diff", "-U0", "-M", f"{base}...{tip}")
    path, removed, added = "", [], []
    asserts = collections.Counter()

    def close():
        """A line that differs in its numbers only, in a test or a constant."""
        before = {NUMBER.sub("#", x): x for x in removed}
        for line in added:
            old = before.get(NUMBER.sub("#", line))
            if old and old != line and NUMBER.search(old) and (looks_like_test(path) or re.search(r"\bconst\b|assert", line)):
                out.append(("number changed", path, f"{old.strip()}  ->  {line.strip()}"))
        removed.clear()
        added.clear()

    in_tests = False
    for line in diff.split("\n"):
        if line.startswith("diff --git"):
            close()
        elif line.startswith("+++ "):
            path = line[6:]
        elif line.startswith("--- ") and not removed and not added:
            continue
        elif line.startswith("@@"):
            close()
        elif line[:1] in "+-" and line:
            text = line[1:]
            (added if line[0] == "+" else removed).append(text)
            asserts[path] += len(re.findall(r"\bassert\w*!|\bexpect ", text)) * (1 if line[0] == "+" else -1)
            # The rules themselves, this list and our own licence may name what they forbid.
            if line[0] == "+" and not path.startswith(("plan/", "tools/")) and path not in ("CLAUDE.md", "LICENSE", "NOTICE", "README.md"):
                out += [(what, path, text.strip()) for what, p in SUSPECT if re.search(p, text)]
    close()
    out += [("fewer assertions", p, f"{n}") for p, n in asserts.items() if n < 0]

    for line in git("diff", "--name-status", "-M", f"{base}...{tip}").split("\n"):
        kind, *paths = line.split("\t")
        if not paths:
            continue
        p = paths[-1]
        if kind[0] == "D" and looks_like_test(p):
            out.append(("test deleted", p, ""))
        if kind[0] == "A":
            size = int(git("cat-file", "-s", f"{tip}:{p}"))
            binary = git("diff", "--numstat", f"{base}...{tip}", "--", p).startswith("-")
            if binary or size > LARGE:
                out.append(("large or binary file", p, f"{size} bytes"))
        whose = owner(p)
        if name in OWNERS and whose and name not in whose and not p.startswith(SHARED) and not looks_like_test(p):
            out.append((f"file of {'/'.join(sorted(whose))}", p, ""))

    crates = lambda at: set(re.findall(r'^name = "(.*)"', git("show", f"{at}:Cargo.lock"), re.M))
    new = crates(tip) - crates(git("merge-base", base, tip))
    out += [("new dependency", "Cargo.lock", c) for c in sorted(new) if not c.startswith("nihilo")]
    return list(dict.fromkeys(out))


def waiting(base="HEAD"):
    """Branches with something new: name, tip, state."""
    refs = git("for-each-ref", "--format=%(refname:short) %(objectname)", "refs/remotes/" + PREFIX + "*")
    for line in refs.split("\n"):
        ref, tip = line.split()
        name = ref.removeprefix(PREFIX)
        # Only sessions of the plan: others keep things on branches that are not to be merged.
        if name not in OWNERS or name == "campaigns" or not git("rev-list", "-1", f"{base}..{tip}"):
            continue
        state = "WIP" if git("log", "-1", "--format=%s", tip).startswith("WIP") else runs(tip)[1]
        yield name, tip, state


def look():
    git("fetch", "-q", "--prune", "origin")
    for name, tip, state in waiting():
        behind = git("rev-list", "--count", f"{tip}..{MAIN}")
        files = git("diff", "--name-only", f"HEAD...{tip}").split("\n")
        print(f"\n{name}  {tip[:7]}  {state}  {git('log', '-1', '--format=%cr: %s', tip)}  ({len(files)} files, {behind} behind)")
        count = collections.Counter(what for what, *_ in findings(name, tip, "HEAD"))
        if count:
            print("    " + ", ".join(f"{n} {what}" for what, n in count.items()))


def show(name):
    tip = git("rev-parse", PREFIX + name)
    print(git("log", "--no-merges", "--format=%h %s%n%w(0,8,8)%b", f"HEAD..{tip}"))
    print(git("diff", "--stat=120", f"HEAD...{tip}"))
    for what, path, text in findings(name, tip, "HEAD"):
        print(f"{what}: {path}: {text[:220]}")


def board(names):
    if not os.environ.get("TRAIN_TRAILER"):
        sys.exit("set TRAIN_TRAILER to the lines that end a commit message")
    if git("status", "--porcelain", "--untracked-files=no"):
        sys.exit("commit what is changed here first")
    git("fetch", "-q", "--prune", "origin")
    git("config", "rerere.enabled", "true")
    git("config", "rerere.autoupdate", "true")
    if git("rev-list", "-1", f"HEAD..{MAIN}"):
        git("merge", "--no-ff", "-m", f"Merge the main line\n\n{os.environ['TRAIN_TRAILER']}", MAIN)
    # Whoever played a package left files, which outlast it where a branch does not have it.
    git("clean", "-fdxq", "registry", "examples")
    ready = {n: (t, s) for n, t, s in waiting()}
    # In the order asked for: whoever comes first has no conflicts.
    for name in names:
        tip, state = ready.get(name, ("", "nothing new"))
        if state in ("WIP", "red", "nothing new"):
            print(f"{name}: {state}, not taken")
            continue
        # Its own last commit, not one of the main line, which may say that nothing is to be tested.
        last = git("log", "-1", "--no-merges", "--format=%s", tip, f"^{MAIN}") or tip[:7]
        subject = f"Merge {name}: {last}".replace(" [skip ci]", "")
        merge = ["git", "merge", "--no-ff", "-m", f"{subject}\n\n{os.environ['TRAIN_TRAILER']}", tip]
        if subprocess.run(merge, capture_output=True).returncode == 0:
            print(f"{name}: {tip[:7]} taken")
            continue
        left = git("diff", "--name-only", "--diff-filter=U").split("\n")
        if left == ["Cargo.lock"]:
            # Generated: ours, and what the manifests want besides.
            git("checkout", "--ours", "Cargo.lock")
            sh("cargo", "metadata", "--format-version", "1")
            git("add", "Cargo.lock")
        elif left != [""]:
            print(f"{name}: conflicts in {', '.join(left)}")
            git("merge", "--abort")
            continue
        git("commit", "--no-edit", "--cleanup=strip")
        print(f"{name}: {tip[:7]} taken, conflict resolved as before")


def check():
    bad = 0
    ours = [f for f in git("ls-files", "*.c", "*.h").split("\n") if not f.endswith("font8x8.h")]
    for step in (
        ["cargo", "fmt", "--check"],
        ["clang-format-18", "--dry-run", "-Werror", *ours],
        ["cargo", "+1.100.0", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
        ["cargo", "+1.89.0", "check", "--workspace", "--locked", "--target-dir", "target/oldest"],
        [sys.executable, ".github/parts.py", TRAIN, MAIN],
    ):
        r = subprocess.run(step, capture_output=True, text=True)
        print(f"{' '.join(step[:3])}: {'ok' if r.returncode == 0 else 'FAILED'}")
        if r.returncode:
            bad += 1
            print("\n".join((r.stdout + r.stderr).split("\n")[-40:]))
    for line in git("grep", "-nE", "^(<{7}|>{7}) ", check=False).splitlines():
        bad += 1
        print(f"left over from a merge: {line}")
    codes = re.findall(r"^### ([A-Z]\d{3})\b", pathlib.Path("docs/DIAGNOSTICS.md").read_text(), re.M)
    for code, n in collections.Counter(codes).items():
        if n > 1:
            bad += 1
            print(f"{code} is explained {n} times: the later branch takes another number")
    sys.exit(bool(bad))


def push(now):
    last = git("rev-parse", "origin/" + TRAIN)
    state = runs(last)[1]
    if state == "running" and not now:
        sys.exit(f"GitHub still tests {last[:7]}, and a push would stop that")
    print(sh("git", "push", "origin", f"HEAD:{TRAIN}") or f"pushed {git('rev-parse', '--short', 'HEAD')}")


def ci(commit):
    number, state = runs(commit)
    print(f"{commit[:7]}: {state}")
    if not number:
        return
    jobs = json.loads(api(f"{REPO}/actions/runs/{number}/jobs?per_page=100", "[.jobs[] | {id, name, status, conclusion, started_at, completed_at}]"))
    for job in jobs:
        print(f"  {job['name']}: {job['conclusion'] or job['status']}")
        if job["conclusion"] != "failure":
            continue
        log = sh("gh", "api", f"{REPO}/actions/jobs/{job['id']}/logs", check=False)
        lines = [re.sub(r"\x1b\[[\d;]*m", "", l.split("Z ", 1)[-1]) for l in log.split("\n")]
        for i, l in enumerate(lines):
            if re.search(r"^test .* FAILED$|^error(\[|:)|##\[error\]", l):
                print(f"    {l[:200]}")
            elif "panicked at" in l:
                print("    " + "\n      ".join(x[:300] for x in lines[i : i + 4]))
                source = re.search(r"panicked at (crates/[^/]+/|registry/[^/]+/[^/]+/)", l)
                if source:
                    who = git("log", "--first-parent", "--merges", "--format=%s", f"{MAIN}..{commit}", "--", source[1])
                    print("      touched by: " + ("; ".join(who.split("\n")) if who else "nobody in this batch"))


def main(command="look", *rest):
    if command == "look":
        look()
    elif command == "show":
        show(*rest)
    elif command == "board":
        board(rest)
    elif command == "check":
        check()
    elif command == "push":
        push("--now" in rest)
    elif command == "ci":
        ci(git("rev-parse", rest[0] if rest else "origin/" + TRAIN))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
