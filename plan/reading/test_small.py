#!/usr/bin/env python3
"""Tests of small.py: python3 plan/reading/test_small.py"""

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
import small  # noqa: E402

PART = "mosfet/TEST"
ASKED = [
    ("values.csv", "on_ohms", "least typical most condition"),
    ("values.csv", "on_ohms at vgs=10V id=5A", "most"),
    ("case.csv", "height", "most"),
    ("pins.csv", "1", "name"),
    ("limits.csv", "theta-ja", "high"),
]
OLD = {
    "values.csv": ["part,item,least,typical,most,condition,page", "all,on_ohms,-,?,?,vgs=? id=?,2", "all,input_capacitance,-,1nF,-,-,2"],
    "case.csv": ["part,item,least,typical,most,page", "all,height,0.9mm,-,?,5"],
    "pins.csv": ["part,pad,name,kind", "all,1,?,passive", "all,2,S,passive"],
    "limits.csv": ["part,what,pin,low,high,page", "all,theta-ja,,-,?,-"],
}
GOOD = {
    "values.csv": ["item,least,typical,most,unit,condition,page,words", "on_ohms,-,4,5,mohm,vgs=10V id=5A,2,RDS(on)", "on_ohms,-,6,8,mohm,vgs=4.5V id=4A,2,RDS(on)"],
    "case.csv": ["case,item,least,typical,most,unit,page,words", "asked,height,0.9,-,1.1,mm,5,A"],
    "pins.csv": ["pad,name,kind,words", "1,G,passive,Gate"],
    "limits.csv": ["part,what,pin,low,high,page,words", "all,theta-ja,,-,62C/W,3,steady state"],
}


class Small(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.list, gaps.LIST = gaps.LIST, self.at("gaps.csv")
        facts.write(gaps.LIST, [gaps.HEAD] + [[PART, "T1", table, item, cells, "", "-", "yes", "-", "1", "2"] for table, item, cells in ASKED])
        facts.LIST[PART] = {"numbers": "T1", "block": "0", "maker": "Nobody"}
        self.was, small.NOT = small.NOT, self.at("not-taken.csv")
        self.put("old", OLD)
        self.put("a", GOOD)

    def tearDown(self):
        gaps.LIST, small.NOT = self.list, self.was
        del facts.LIST[PART]
        self.dir.cleanup()

    def at(self, *names):
        return os.path.join(self.dir.name, *names)

    def put(self, where, tables):
        for file, lines in tables.items():
            facts.write(self.at(where, PART, file), [line.split(",") for line in lines])

    def take(self, half=()):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            small.take(self.at("a"), self.at("b"), self.at("old"), self.at("open.csv"), half)
        with open(self.at("open.csv"), encoding="utf-8") as file:
            return out.getvalue(), list(csv.DictReader(file))

    def got(self, file):
        with open(self.at("old", PART, file), encoding="utf-8") as text:
            return text.read().splitlines()[1:]

    def test_the_empty_form_asks_once_for_each_item_and_has_faults(self):
        small.lay(PART, self.at("empty"))
        with open(self.at("empty", PART, "values.csv"), encoding="utf-8") as file:
            self.assertEqual(file.read().splitlines()[1:], ["on_ohms,,,,,vgs= id=,,"])
        self.assertTrue(small.read(self.at("empty"), PART)[1])
        self.assertEqual(small.read(self.at("a"), PART)[1], [])

    def test_what_both_have_alike_fills_the_open_cells(self):
        self.put("b", {**GOOD, "case.csv": [GOOD["case.csv"][0], "asked,height,900,-,1100,um,5,height A"]})
        said, opened = self.take()
        self.assertEqual(opened, [], said)
        self.assertEqual(self.got("values.csv"), ["all,on_ohms,-,4mohm,5mohm,vgs=10V id=5A,2", "all,on_ohms,-,6mohm,8mohm,vgs=4.5V id=4A,2", "all,input_capacitance,-,1nF,-,-,2"])
        self.assertEqual(self.got("case.csv"), ["all,height,0.9mm,-,1.1mm,5"])
        self.assertEqual(self.got("pins.csv"), ["all,1,G,passive", "all,2,S,passive"])
        self.assertEqual(self.got("limits.csv"), ["all,theta-ja,,-,62C/W,3"])

    def test_what_they_have_differently_stays_open(self):
        self.put("b", {**GOOD, "pins.csv": [GOOD["pins.csv"][0], "1,D,passive,Drain"], "limits.csv": [GOOD["limits.csv"][0], "all,theta-ja,,-,50C/W,3,t < 10 s"]})
        opened = self.take()[1]
        self.assertEqual([(row["table"], row["one"], row["other"]) for row in opened], [("pins.csv", "G", "D"), ("limits.csv", "62C/W", "50C/W")])
        self.assertEqual(self.got("pins.csv")[0], "all,1,?,passive")
        self.assertEqual(self.got("limits.csv"), ["all,theta-ja,,-,?,-"])

    def test_what_was_agreed_before_is_not_overwritten(self):
        other = {**GOOD, "case.csv": [GOOD["case.csv"][0], "asked,height,0.8,-,1.1,mm,5,A"]}
        self.put("a", other)
        self.put("b", other)
        opened = self.take()[1]
        self.assertEqual([(row["cell"], row["one"], row["agreed"]) for row in opened], [("least", "0.8mm", "0.9mm")])
        self.assertEqual(self.got("case.csv"), ["all,height,0.9mm,-,1.1mm,5"])

    def test_who_had_one_of_two_documents_does_not_know_what_is_not_there(self):
        nothing = {**GOOD, "limits.csv": [GOOD["limits.csv"][0], "all,theta-ja,,-,-,-,"]}
        self.put("a", nothing)
        self.put("b", nothing)
        self.take([PART])
        self.assertEqual(self.got("limits.csv"), ["all,theta-ja,,-,?,-"])
        self.assertEqual(self.got("case.csv"), ["all,height,0.9mm,-,1.1mm,5"])
        self.take()
        self.assertEqual(self.got("limits.csv"), ["all,theta-ja,,-,-,-"])

    def test_what_was_not_read_but_guessed_twice_is_not_taken(self):
        facts.write(small.NOT, [["part", "table", "item", "why"], [PART, "limits.csv", "theta-ja", "of another case"]])
        self.put("b", GOOD)
        self.take()
        self.assertEqual(self.got("limits.csv"), ["all,theta-ja,,-,?,-"])
        self.assertEqual(self.got("case.csv"), ["all,height,0.9mm,-,1.1mm,5"])

    def test_a_form_with_faults_is_not_taken(self):
        self.put("b", {**GOOD, "limits.csv": [GOOD["limits.csv"][0], "all,theta-ja,,-,62,3,steady state"]})
        self.assertIn("parts with faults 1", self.take()[0])
        self.assertEqual(self.got("limits.csv"), ["all,theta-ja,,-,?,-"])

    def test_an_order_number_may_hold_a_comma(self):
        facts.LIST[PART]["numbers"] = "T1,LF"
        self.assertEqual(small.read(self.at("a"), PART)[1], [])


if __name__ == "__main__":
    unittest.main()
