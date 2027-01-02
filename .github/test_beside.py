#!/usr/bin/env python3
"""Tests of beside.py: python3 .github/test_beside.py"""
import pathlib
import re
import subprocess
import sys
import tempfile
import time
import unittest

import beside

# A test program as libtest speaks: so many tests, each as long as its number says, side by side.
PROGRAM = r"""
import sys, threading, time, os
name, *seconds = sys.argv[1:]
log = open(os.environ["LOG"], "a")
def say(*x): print(*x, file=log, flush=True)
say("begin", name, time.monotonic())
print("     Running", name, flush=True)
print(f"running {len(seconds)} tests", flush=True)
gate, lock = threading.Semaphore(int(os.environ["RUST_TEST_THREADS"])), threading.Lock()
def test(i, s):
    with gate:
        say("+"); time.sleep(float(s)); say("-")
    with lock: print(f"test {name}{i} ... ok", flush=True)
all = [threading.Thread(target=test, args=x) for x in enumerate(seconds)]
[t.start() for t in all]; [t.join() for t in all]
say("end", name, time.monotonic())
print("test result: ok.", flush=True)
sys.exit(name == "bad")
"""


class Beside(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.at = pathlib.Path(self.dir.name)
        (self.at / "program.py").write_text(PROGRAM)

    def command(self, name, *seconds):
        return f"LOG={self.at}/log {sys.executable} {self.at}/program.py {name} {' '.join(map(str, seconds))}"

    def run_all(self, *commands):
        said = []
        good = beside.run(commands, said.append)
        log = (self.at / "log").read_text().split("\n")[:-1]
        times = {tuple(x.split()[:2]): float(x.split()[2]) for x in log if x[0] in "be"}
        most = now = 0
        for x in log:
            now += {"+": 1, "-": -1}.get(x, 0)
            most = max(most, now)
        return good, times, most, "".join(said)

    def test_the_next_begins_while_the_longest_test_is_still_at_work(self):
        good, times, most, said = self.run_all(self.command("a", 0.1, 0.1, 0.1, 0.1, 1.5), self.command("b", *[0.1] * 8))
        self.assertTrue(good)
        self.assertLess(times["end", "b"], times["end", "a"])
        self.assertLessEqual(most, 6)
        # Each in one piece.
        self.assertRegex(said, r"Running b\nrunning 8 tests\n(test b\d \.\.\. ok\n){8}test result: ok\.\n")
        self.assertRegex(said, r"Running a\nrunning 5 tests\n(test a\d \.\.\. ok\n){5}test result: ok\.\n")

    def test_no_more_than_six_at_once(self):
        good, times, most, _ = self.run_all(self.command("a", 0.3, 0.3, 0.9), self.command("b", *[0.3] * 9), self.command("c", *[0.1] * 5))
        self.assertTrue(good)
        self.assertLessEqual(most, 6)
        self.assertGreaterEqual(times["begin", "b"], times["begin", "a"] + 0.3)

    def test_who_wants_to_be_alone_is(self):
        _, times, _, _ = self.run_all(self.command("a", 0.5), beside.ALONE + self.command("b", 0.5), self.command("c", 0.1))
        self.assertGreaterEqual(times["begin", "b"], times["end", "a"])
        self.assertGreaterEqual(times["begin", "c"], times["end", "b"])

    def test_one_that_fails_stops_nobody_and_is_told(self):
        good, times, _, said = self.run_all(self.command("bad", 0.1), self.command("b", 0.1), "exit 3")
        self.assertFalse(good)
        self.assertIn(("end", "b"), times)
        self.assertEqual(len(re.findall("FAILED after", said)), 2)

    def test_the_command(self):
        for last, code in (("true", 0), ("false", 1)):
            out = subprocess.run([sys.executable, beside.__file__, "echo one", last], capture_output=True, text=True)
            self.assertEqual(out.returncode, code, out)
            self.assertIn("\none\n", out.stdout)

    def test_who_is_stopped_tells_what_it_knows(self):
        p = subprocess.Popen([sys.executable, beside.__file__, "echo; echo so far; sleep 60"], stdout=subprocess.PIPE, text=True)
        p.stdout.readline()
        time.sleep(0.5)
        p.terminate()
        self.assertIn("\nso far\n", p.communicate(timeout=10)[0])


if __name__ == "__main__":
    unittest.main()
