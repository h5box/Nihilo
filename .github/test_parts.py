#!/usr/bin/env python3
"""Tests of parts.py and minutes.py: python3 .github/test_parts.py, from the top of the repository."""
import collections
import pathlib
import re
import shlex
import unittest

import beside
import minutes
import parts

LOG = """\
2027-01-02T10:00:00.0000000Z     Finished `dev` profile [optimized + debuginfo] target(s) in 4m 30s
2027-01-02T10:00:00.0000000Z      Running unittests src/lib.rs (target/debug/deps/nihilo_lab-1)
2027-01-02T10:01:00.0000000Z test a ... ok
2027-01-02T10:01:00.0000000Z test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 60.00s
2027-01-02T10:01:00.0000000Z      Running tests/faults.rs (target/debug/deps/faults-1)
2027-01-02T10:07:00.0000000Z test b ... ok
2027-01-02T10:07:00.0000000Z 796 s  battery/bq24650
2027-01-02T10:07:00.0000000Z test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in {}.00s
"""


def commands(run):
    """Every command of `cargo test` that plays something, also those that beside.py starts."""
    for piece in re.split(r" && |; \}| \|\| |\{ |; ", run.split("python3 .github/beside.py")[0]):
        if "cargo test" in piece and "--no-run" not in piece:
            yield piece
    if " .github/beside.py " in run:
        yield from (c.removeprefix(beside.ALONE) for c in shlex.split(run.split(" .github/beside.py ")[1]))


class Parts(unittest.TestCase):
    def setUp(self):
        self.parts = parts.everything()
        # Who plays what: the program of a crate, how much of it, by what profile.
        self.played = collections.Counter()
        for p in self.parts:
            for c in commands(p["run"]):
                words, _, rest = c.partition(" -- ")
                release, of = "--release" in words, re.findall(r"-p (\S+)", words)
                names = re.findall(r"--test (\S+)", words) + re.findall(r"--(?:lib|doc)\b", words)
                share = tuple(re.findall(r"NIHILO_(?:PACKAGES|DRIVERS)=\S+|--(?:exact|skip) .*", c))
                for crate in of:
                    here = pathlib.Path("crates", crate, "tests")
                    for n in names or ["everything"]:
                        if n.startswith("--") or (here / f"{n}.rs").exists():
                            self.played[crate, n, release, share] += 1

    def test_every_test_is_played_once(self):
        for c in parts.crates():
            crate = parts.package(c)
            for name in ["--lib", "--doc", *parts.programs(c)]:
                whole = self.played[crate, name, False, ()] + sum(n for (k, t, _, share), n in self.played.items() if (k, t) == (crate, name) and share)
                release = self.played[crate, name, True, ()]
                if name in (parts.PACKAGES, parts.TEMPLATES, parts.DRIVERS):
                    continue
                only_release = crate == "nihilo" and name in (parts.FOREIGN, parts.EXAMPLES)
                self.assertEqual((whole, release > 0 or not only_release), (0 if only_release else 1, True), f"{crate} {name}")

    def test_who_is_shared_out_is_played_whole(self):
        shares = [share for (_, name, _, share) in self.played if name == parts.PACKAGES]
        self.assertEqual(sorted(s[-1].split()[0] for s in shares), ["--exact"] * parts.SHARES + ["--skip"])
        named = [n for s in shares for x in s if x.startswith("NIHILO_PACKAGES=") for n in x.split("=")[1].split(",")]
        there = {str(p.parent.relative_to("registry")) for p in pathlib.Path("registry").rglob("package.nhl") if "test" not in p.parts}
        self.assertEqual(sorted(named), sorted(there))
        chips = [n for (_, name, _, share) in self.played if name == parts.DRIVERS for n in share[0].split("=")[1].split(",")]
        self.assertEqual(sorted(chips), sorted(n for some in parts.chips(1) for n in some))
        templates = [n for (_, name, _, share) in self.played if name == parts.TEMPLATES for n in share[0].split()[1:]]
        self.assertEqual(sorted(templates), sorted(n for some in parts.templates(1) for n in some))

    def test_who_measures_against_the_clock_is_alone_and_first(self):
        for p in self.parts:
            if " .github/beside.py " in p["run"]:
                all = shlex.split(p["run"].split(" .github/beside.py ")[1])
                alone = [c.startswith(beside.ALONE) for c in all]
                self.assertEqual(alone, sorted(alone, reverse=True))
                for c, a in zip(all, alone):
                    self.assertEqual(a, any(f"--test {n} " in c and "-p nihilo " in c for n in parts.CLOCK), c)

    def test_what_is_built_first_is_what_is_played(self):
        for p in self.parts:
            first, _, rest = p["run"].partition(" && python3 .github/beside.py ")
            if rest:
                built = set(re.findall(r"--test (\S+)|--lib", first))
                self.assertEqual(built, {n for c in shlex.split(rest) if "--doc" not in c for n in re.findall(r"--test (\S+)|--lib", c)})

    def test_few_machines_that_take_as_long_as_each_other(self):
        self.assertLessEqual(len(self.parts), 20)
        self.assertEqual(len({parts.name_of_cache(p["part"]) for p in self.parts}), len(self.parts))
        # ci.yml has as many steps for them.
        self.assertLessEqual(max(len(p["from"]) for p in self.parts), pathlib.Path(".github/workflows/ci.yml").read_text().count("restore-keys: kept-${{ matrix.from["))
        # Two machines of one kind differ by no more than the test program that came last.
        for kind in ("program", "board", "simulator", "attacks"):
            some = [p["minutes"] - parts.KNOWN["build"].get(p["part"], 0) for p in self.parts if p["part"].startswith(kind)]
            self.assertLess(max(some) - min(some), 3, kind)

    def test_minutes_are_read_from_the_log(self):
        runs = [[("attacks 1", LOG.format(360))], [("attacks 1", LOG.format(420))], [("attacks 1", LOG.format(3600))]]
        before = {"templates": {"arm": 9.0}, "packages": {"battery/bq24650": 800, "mcu/rp2040": 60}}
        found = minutes.gathered(runs, lambda part: ["lab"], before)
        self.assertEqual(found["tests"], {"lab": {"--lib": 1.0, "faults": 7.0}})
        self.assertEqual(found["build"], {"attacks 1": 4.5})
        self.assertEqual((found["packages"], found["templates"]), (before["packages"], before["templates"]))
        self.assertEqual(minutes.gathered(runs, lambda part: [], before)["parts"], {"attacks 1": 8.0})


if __name__ == "__main__":
    unittest.main()
