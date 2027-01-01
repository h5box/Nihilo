#!/usr/bin/env python3
"""Tests of gaps.py: python3 plan/reading/test_gaps.py"""

import contextlib
import csv
import io
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import facts  # noqa: E402
import gaps  # noqa: E402

FAN = "fan/TEST"
ASKED = [
    dict(part=FAN, number="F1", table="values.csv", item="current", cells="typical condition", meaning="current", page="2", then="yes", document="-", first="1", second="2"),
    dict(part=FAN, number="F1", table="lands.csv", item="1", cells="x width", meaning="the pad", page="-", then="yes", document="-", first="1", second="2"),
]
GOOD = {("current", "typical"): ("120mA", "2", "Input current"), ("current", "condition"): ("-", "", ""), ("1", "x"): ("-1.27", "3", "P"), ("1", "width"): ("0.6", "3", "W")}


def run(act, *words):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = act(*words)
    return code, out.getvalue()


class Gaps(unittest.TestCase):
    def setUp(self):
        self.old, self.list = os.getcwd(), gaps.LIST
        self.dir = tempfile.TemporaryDirectory()
        os.chdir(self.dir.name)
        gaps.LIST = os.path.join(self.dir.name, "gaps.csv")
        facts.write(gaps.LIST, [gaps.HEAD] + [[row[name] for name in gaps.HEAD] for row in ASKED])

    def tearDown(self):
        os.chdir(self.old)
        gaps.LIST = self.list
        self.dir.cleanup()

    def fill(self, where, values):
        facts.write(os.path.join(where, FAN + ".csv"), [gaps.FORM] + [line[:3] + list(values.get(tuple(line[1:3]), ("", "", ""))) for line in gaps.blank(FAN)])

    def test_who_is_asked_gets_an_empty_list(self):
        self.assertIn("F1", run(gaps.next_part, 1, 1)[1])
        self.assertEqual([row["value"] for row in gaps.rows("gaps/%s.csv" % FAN)], [""] * 4)
        self.assertIn("4 faults", run(gaps.next_part, 1, 1)[1])
        self.assertIn("Nothing is left", run(gaps.next_part, 3, 1)[1])
        self.fill("gaps", GOOD)
        self.assertEqual(run(gaps.check, []), (0, "1 parts, 0 faults\n"))
        self.assertIn("Nothing is left", run(gaps.next_part, 1, 1)[1])

    def test_what_cannot_be(self):
        for cell, value in [
            (("current", "typical"), ("120", "2", "Input current")),
            (("current", "typical"), ("120mV", "2", "Input current")),
            (("current", "typical"), ("120mA", "", "")),
            (("current", "typical"), ("?", "2", "Input current")),
            (("current", "condition"), ("at 12 V", "2", "VCC")),
            (("1", "x"), ("1.27mm", "3", "P")),
            (("1", "width"), ("0.6", "3", "a b c d e f g h i j k l m")),
        ]:
            self.fill("gaps", {**GOOD, cell: value})
            self.assertIn("1 parts, 1 faults", run(gaps.check, [])[1], value)
        with open("gaps/%s.csv" % FAN, "a", encoding="utf-8") as file:
            file.write("values.csv,current,most,1A,2,more\n")
        self.assertIn("its lines are others", run(gaps.check, [])[1])

    def test_only_what_two_have_alike_counts(self):
        places = ["r%d" % number for number in facts.READERS]
        self.fill("r1", GOOD)
        self.assertIn("wait 4", run(gaps.settle, places, "out.csv")[1])
        self.fill("r2", {**GOOD, ("current", "typical"): ("0.12A", "2", "I"), ("1", "width"): ("0.65", "3", "W")})
        said = run(gaps.settle, places, "out.csv")[1]
        self.assertIn("differ 1, nothing there 1, settled 2", said)
        self.assertIn("`0.6` on page 3, `0.65` on page 3", said)
        with open("out.csv", encoding="utf-8") as file:
            got = [(row["item"], row["cell"], row["value"]) for row in csv.DictReader(file)]
        self.assertEqual(got, [("current", "typical", "120mA"), ("current", "condition", "-"), ("1", "x", "-1.27")])

    def test_nobody_is_asked_who_has_read_the_part(self):
        for number in (1, 2, 3):
            os.makedirs("f%d/%s" % (number, FAN))
        os.remove("gaps.csv")
        facts.write("missing.csv", [list(ASKED[0])[:-2]] + [list(row.values())[:-2] for row in ASKED])
        with contextlib.redirect_stderr(io.StringIO()):
            out = run(gaps.give, "missing.csv", ["f%d" % number for number in facts.READERS])[1]
        self.assertEqual({(row["first"], row["second"]) for row in csv.DictReader(out.splitlines())}, {("4", "5")})


if __name__ == "__main__":
    unittest.main()
