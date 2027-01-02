#!/usr/bin/env python3
"""A machine that does what stands in a list, and needs next to nobody's thinking.

    worker.py setup             once on a new machine: compiler, referees, directories
    worker.py serve N           does what the lists have for machine N, and says what is over and for whom. It ends when the lists are done, when something has
                                failed, or after 50 minutes, so that somebody tells those who wait; started again it goes on where it was
    worker.py wait N ID         for whoever has asked: waits for the result and prints it

A list is `plan/queue.txt` on one of the BRANCHES, a line for each piece of work, and whoever wants something adds a line on a branch of their own:

    N ID part COMMIT NAME       a part of CI as .github/parts.py names it, such as `program 1`
    N ID test COMMIT WORDS      cargo test --locked WORDS
    N ID judge COMMIT DEVICE WORDS     nihilo -C DEVICE WORDS, with the program of that commit; settings such as NIHILO_EVERY_BOARD=1 stand before the words
    N ID stop OTHER             ends OTHER, or never begins with it

What came out lies on the branch claude/nihilo-worker-N: results/ID.txt, and the package of a device that has passed.
"""
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import time

BRANCHES = ["trusting-ride-beymu0", "nihilo-router", "nihilo-power-physics", "nihilo-cortex", "nihilo-parts-base", "nihilo-arm",
            "nihilo-page", "nihilo-judge", "nihilo-make", "nihilo-read", "nihilo-world", "nihilo-steps", "nihilo-side-by-side"]
HERE = pathlib.Path(os.environ.get("NIHILO_WORKER_HERE", pathlib.Path(__file__).resolve().parents[2]))
HOME = pathlib.Path(os.environ.get("NIHILO_WORKER", "/opt/nihilo-worker"))
TREE, OUT, JOBS = HOME / "tree", HOME / "out", HOME / "jobs"
# A machine of which nobody has heard for long is taken away. What `serve` has begun goes on when it ends.
TURN = float(os.environ.get("NIHILO_WORKER_TURN", 50 * 60))
LIMIT = {"part": 3 * 3600, "test": 3 * 3600, "judge": 48 * 3600}
WORD = re.compile(r"[\w.,:+/='()-]+")
ENV = {"NIHILO_CLANG": "clang-18", "NIHILO_PYTHON": "/opt/nihilo-python/bin/python", "CARGO_INCREMENTAL": "0", "CARGO_TERM_COLOR": "never",
       "CARGO_TARGET_DIR": str(HOME / "target"), "NIHILO_COMPILED": str(HOME / "compiled"), "NIHILO_CACHE_MB": "8192"}


def git(*words, at=HERE, check=True):
    return subprocess.run(["git", *words], cwd=at, check=check, capture_output=True, text=True).stdout


def fetch(*branches):
    # One that is gone or not there yet stops none of the others, and a line that is down for a moment stops nobody.
    for b in branches:
        subprocess.run(["git", "fetch", "-q", "origin", f"+refs/heads/claude/{b}:refs/remotes/origin/claude/{b}"], cwd=HERE, capture_output=True)


def setup():
    for d in (OUT, JOBS, HOME / "bin", HOME / "compiled"):
        d.mkdir(parents=True, exist_ok=True)
    with open(HOME / "setup.log", "w") as log:
        subprocess.run([HERE / "tools/setup.sh"], check=True, stdout=log, stderr=log)
    if not TREE.is_dir():
        git("worktree", "add", "--detach", str(TREE), "HEAD")
    print("ready")


def lines(me):
    """What the lists have for this machine, the coordinator's first, and on whose branch it stands."""
    fetch(*BRANCHES)
    found, whose = {}, {}
    for b in BRANCHES:
        for line in git("show", f"origin/claude/{b}:plan/queue.txt", check=False).splitlines():
            words = line.split()
            if len(words) > 3 and words[0] == me and all(WORD.fullmatch(w) for w in words):
                found.setdefault(words[1], words[2:])
                whose.setdefault(words[1], b)
    return found, whose


def command(verb, commit, words, job):
    """The script of a piece of work. Words from the list go into it as arguments, never as text of the shell."""
    tree = f"cd {TREE} && git checkout -q --force --detach {commit} && git clean -xdfq registry examples"
    if verb == "part":
        return f"""{tree} && python3 .github/parts.py main main > {job}/parts.json &&
run=$(python3 -I -c 'import json, sys; print(next(p["run"] for p in json.load(open(sys.argv[1]))["include"] if p["part"] == sys.argv[2]))' {job}/parts.json "$*") &&
bash -c "$run\""""
    if verb == "test":
        # As in .github/parts.py: this program looks at what clang is asked to do, and nobody is asked for what another test has had made.
        counts = "nihilo-native" in words and ("firmware_build" in words or "--test" not in words)
        own = "env -u NIHILO_COMPILED " if counts else ""
        return f'{tree} && {own}cargo test --locked --no-fail-fast "$@"'
    program = HOME / "bin" / f"nihilo-{commit}"
    return f"""{tree} && {{ [ -x {program} ] || {{ cargo build --release --locked -p nihilo && cp {HOME}/target/release/nihilo {program}; }}; }} &&
device=$1 && shift && set=() && while [[ "$1" == NIHILO_*=* ]]; do set+=("$1"); shift; done && env "${{set[@]}}" NIHILO_CACHE={HOME}/cache-{commit[:12]} {program} -C "$device" "$@\""""


def tidy():
    """Room for the next piece: what cargo made can be made again, and so can results, the oldest first."""
    caches = sorted(HOME.glob("cache-*"), key=lambda p: p.stat().st_mtime)
    for old in [HOME / "target/debug", *caches[:-1]]:
        if shutil.disk_usage(HOME).free < 12e9:
            shutil.rmtree(old, ignore_errors=True)


def begin(name, what):
    verb, commit, words = what[0], what[1], what[2:]
    job = JOBS / name
    began = (job / "began").read_text() if (job / "began").exists() else str(time.time())
    shutil.rmtree(job, ignore_errors=True)
    job.mkdir(parents=True)
    (job / "began").write_text(began)
    tidy()
    if re.fullmatch("[0-9a-f]{40}", commit) and not git("cat-file", "-t", commit, check=False):
        subprocess.run(["git", "fetch", "-q", "origin", commit], cwd=HERE, capture_output=True)
    known = verb in LIMIT and words and re.fullmatch("[0-9a-f]{40}", commit) and git("cat-file", "-t", commit, check=False).strip() == "commit"
    if not known:
        (job / "log").write_text("this needs one of part, test, judge, a commit with its 40 digits that is on one of the branches, and words\n")
        (job / "code").write_text("2")
        return
    (job / "run.sh").write_text(command(verb, commit, words, job) + "\n")
    wrap = 'timeout --kill-after 60 "$1" bash "$2/run.sh" "${@:3}" > "$2/log" 2>&1; echo $? > "$2/code.new"; mv "$2/code.new" "$2/code"'
    node = subprocess.run(["npm", "root", "--global"], capture_output=True, text=True).stdout.strip()
    child = subprocess.Popen(["bash", "-c", wrap, "job", str(LIMIT[verb]), str(job), *words], env={**os.environ, **ENV, "NODE_PATH": node}, stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    (job / "group").write_text(str(child.pid))


def alive(job):
    try:
        os.killpg(int((job / "group").read_text()), 0)
        return True
    except (OSError, ValueError):
        return False


def end_all_of(job):
    """Everything that began with the job: `timeout` has a group of its own, so the session says who belongs to it."""
    leader, again = (job / "group").read_text().strip(), True
    while again:
        again = False
        for stat in pathlib.Path("/proc").glob("[0-9]*/stat"):
            try:
                state, _, _, session = stat.read_text().rpartition(")")[2].split()[:4]
                if session == leader and state != "Z":
                    os.kill(int(stat.parent.name), signal.SIGKILL)
                    again = True
            except OSError:
                pass  # It has ended meanwhile.
        time.sleep(0.1)


def worth_reading(text):
    """Of a long log what somebody wants to know: what failed with what stands below it, how each program of tests ended, and the end."""
    text = re.sub(r"\x1b\[[0-9;]*m", "", text)
    rows = [r for r in re.split(r"[\r\n]+", text) if r.strip()]
    keep = set(range(max(0, len(rows) - 70), len(rows)))
    for i, r in enumerate(rows):
        if re.search(r"^test result:|^error(\[|:)|^warning\[|not tried|not installed", r):
            keep.add(i)
        if re.search(r"\.\.\. FAILED|panicked at", r):
            # What Python was at stands above its error, and the error last: up to the next test.
            end = next((k for k in range(i + 1, min(i + 80, len(rows))) if re.match(r"test \S+ \.\.\.|---- |failures:", rows[k])), i + 12)
            keep.update(range(i, min(end, len(rows))))
    return "\n".join(rows[i][:600] for i in sorted(keep)[-1500:])


def publish(me, files, say):
    """Puts files on the branch of this machine, which nobody merges."""
    branch = f"claude/nihilo-worker-{me}"
    if not (OUT / ".git").exists():
        fetch(f"nihilo-worker-{me}")
        shutil.rmtree(OUT, ignore_errors=True)
        there = git("rev-parse", "--verify", "-q", f"origin/{branch}", check=False).strip()
        git("worktree", "prune")
        git("worktree", "add", "--detach", str(OUT), there or "HEAD")
        if not there:
            git("checkout", "-q", "--orphan", f"results-{me}", at=OUT)
            git("rm", "-rfq", ".", at=OUT)
    for name, data in files.items():
        path = OUT / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data) if isinstance(data, bytes) else path.write_text(data)
    git("add", "-A", at=OUT)
    git("commit", "-q", "--allow-empty", "-m", f"{say} [skip ci]", at=OUT)
    for wait in (0, 5, 20, 60):
        time.sleep(wait)
        if subprocess.run(["git", "push", "-q", "origin", f"HEAD:refs/heads/{branch}"], cwd=OUT, capture_output=True).returncode == 0:
            return
    print(f"could not push: {say}", flush=True)


def finish(me, name, what):
    job = JOBS / name
    code = (job / "code").read_text().strip() if (job / "code").exists() else "stopped"
    log = (job / "log").read_text(errors="replace") if (job / "log").exists() else ""
    seconds = int(time.time() - float((job / "began").read_text()))
    told = "passed" if code == "0" else "stopped" if code in ("stopped", "124", "137") else "failed"
    files = {f"results/{name}.txt": f"{' '.join(what)}\n{told}, code {code}, {seconds} s\n\n{worth_reading(log)}\n"}
    package = TREE / what[2] / "build/fab" if what[0] == "judge" and len(what) > 2 else None
    if told == "passed" and package and package.is_dir():
        made = shutil.make_archive(str(job / "package"), "zip", package.parent, "fab")
        if pathlib.Path(made).stat().st_size < 30e6:
            files[f"packages/{name}.zip"] = pathlib.Path(made).read_bytes()
    publish(me, files, f"{name}: {told}")
    (job / "over").write_text(told)
    print(f"{name}: {told}, {seconds} s", flush=True)
    return told


def renew(me):
    """A machine knows this file as it was when its session began: the main line may have a newer one."""
    fetch(BRANCHES[0])
    newer = git("show", f"origin/claude/{BRANCHES[0]}:plan/tools/worker.py", check=False)
    mine = HOME / "worker.py"
    if newer and newer != pathlib.Path(__file__).read_text() and "NIHILO_WORKER_HERE" not in os.environ:
        mine.write_text(newer)
        os.execve(sys.executable, [sys.executable, "-u", str(mine), "serve", me], {**os.environ, "NIHILO_WORKER_HERE": str(HERE)})


def serve(me):
    renew(me)
    end = time.time() + TURN
    said, told = time.time(), []
    # A machine that took the place of another does nothing twice.
    fetch(f"nihilo-worker-{me}")
    done = {pathlib.Path(f).stem for f in git("ls-tree", "--name-only", f"origin/claude/nihilo-worker-{me}", "results/", check=False).split()}
    while time.time() < end:
        wanted, whose = lines(me)
        stopped = {w[1] for w in wanted.values() if w[0] == "stop"}
        waiting = [k for k, w in wanted.items() if w[0] != "stop" and k not in done and not (JOBS / k / "over").exists()]
        # What has begun goes on, also if this program was stopped meanwhile.
        name = next((k for k in waiting if (JOBS / k / "began").exists()), None) or next((k for k in waiting if k not in stopped), None)
        if name is None:
            if told:
                break
            time.sleep(min(20, TURN))
            continue
        job = JOBS / name
        if not (job / "code").exists() and not alive(job) and name not in stopped:
            # New, or gone with its machine: whatever `nihilo` had kept is not computed again.
            begin(name, wanted[name])
            print(f"{name}: begun", flush=True)
        while time.time() < end and not (job / "code").exists() and alive(job) and name not in stopped:
            time.sleep(5)
            if time.time() - said > 600:
                said = time.time()
                rows = [r for r in re.split(r"[\r\n]+", (job / "log").read_text(errors="replace")) if r.strip()]
                publish(me, {"now.txt": f"{name}: {' '.join(wanted[name])}\n" + "\n".join(r[:300] for r in rows[-5:]) + "\n"}, f"{name} goes on")
                stopped = {w[1] for w in lines(me)[0].values() if w[0] == "stop"}
        if name in stopped and alive(job):
            end_all_of(job)
        if (job / "code").exists() or name in stopped:
            how = finish(me, name, wanted[name])
            told.append(f"TELL {whose[name]}: {name} {how}")
            if how == "failed":
                break
    print("\n".join(told or ["nothing to tell"]), flush=True)
    print("start it again", flush=True)


def wait(me, name):
    end = time.time() + 110 * 60
    while time.time() < end:
        fetch(f"nihilo-worker-{me}")
        text = git("show", f"origin/claude/nihilo-worker-{me}:results/{name}.txt", check=False)
        if text:
            print(text)
            return
        time.sleep(30)
    print(f"{name} is not over; last seen:")
    print(git("show", f"origin/claude/nihilo-worker-{me}:now.txt", check=False))


if __name__ == "__main__":
    {"setup": setup, "serve": serve, "wait": wait}[sys.argv[1]](*sys.argv[2:])
