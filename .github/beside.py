#!/usr/bin/env python3
"""Runs commands of `cargo test` side by side, and ends with 1 if one of them fails.

    beside.py "cargo test ... --test project -- --show-output" "alone: cargo test ... --test dev -- --show-output" ...

Cargo runs one test program after the other, and at the end of each three of four processors wait for its longest test. Here the next
program begins as soon as at most two tests are at work, so that there are never more than six on four processors. They begin in the order
in which they stand. A program keeps to itself what it shares among its tests, for it stays one process. Whoever measures himself against
the clock says "alone: ", and then nothing else is at work.

What a program says comes when it is done, in one piece. Until then the log says what has begun and what takes long."""
import os
import re
import signal
import subprocess
import sys
import threading
import time

THREADS = 4
# So many tests at work leave room for another program.
ROOM = 2
ALONE = "alone: "
BEGINS = re.compile(r"^running (\d+) tests?$")
DONE = re.compile(r"^test .* \.\.\. (ok|FAILED|ignored\b.*)$")
ENDS = re.compile(r"^test result: ")
LONG = re.compile(r"^test .* has been running for over ")
NEWS = 60


class Program:
    """One command and how many of its tests are at work."""

    def __init__(self, command, changed):
        self.alone = command.startswith(ALONE)
        self.command = command.removeprefix(ALONE)
        names = re.findall(r"--test (\S+)|(--lib|--doc)\b", self.command)
        self.name = " ".join(a or b.removeprefix("--") for a, b in names) or self.command
        self.changed, self.lines, self.begun = changed, [], time.monotonic()
        self.over = False
        self.left = None  # Nothing is known while cargo builds, and between two programs of one command.
        self.process = subprocess.Popen(
            ["bash", "-c", self.command], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace",
            env={"RUST_TEST_THREADS": str(THREADS), **os.environ}, start_new_session=True,
        )
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.append(line)
            self.hear(line.rstrip("\n"))
        self.process.stdout.close()
        self.process.wait()
        self.over = True
        self.changed.set()

    def hear(self, line):
        if found := BEGINS.match(line):
            left = int(found[1])
        elif DONE.match(line) and self.left:
            left = self.left - 1
        elif ENDS.match(line):
            left = None
        else:
            if LONG.match(line):
                print(f"{self.name}: {line}", flush=True)
            return
        self.left = left
        self.changed.set()

    def at_work(self):
        return THREADS if self.left is None else min(THREADS, self.left)


def run(commands, say=lambda text: print(text, end="", flush=True)):
    """Whether all of them went well."""
    changed, waiting, working, good = threading.Event(), list(commands), [], True
    try:
        while waiting or working:
            # Before anybody is looked at: what changes meanwhile is looked at again.
            changed.clear()
            for p in [p for p in working if p.over]:
                working.remove(p)
                well = p.process.returncode == 0
                good &= well
                say("".join(p.lines) + f"{p.name}: {'done' if well else 'FAILED'} after {(time.monotonic() - p.begun) / 60:.1f} min\n\n")
            busy = sum(p.at_work() for p in working)
            if waiting and not any(p.alone for p in working) and (not working if waiting[0].startswith(ALONE) else busy <= ROOM):
                p = Program(waiting.pop(0), changed)
                working.append(p)
                say(f"{p.name}: begins, {len(waiting)} wait\n")
                continue
            if working and not changed.wait(NEWS):
                say("".join(f"{p.name}: {p.left} tests left after {(time.monotonic() - p.begun) / 60:.0f} min\n" for p in working if p.left))
    finally:
        # Whoever is stopped tells what it knows and leaves nobody at work.
        for p in working:
            say("".join(p.lines) + f"{p.name}: stopped\n")
            os.killpg(p.process.pid, signal.SIGKILL)
    return good


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    sys.exit(0 if run(sys.argv[1:]) else 1)
