#!/usr/bin/env python3
"""Tests of facts.py: python3 plan/reading/test_facts.py

The three examples in facts/ are the material. A second reader is made of them who makes the mistakes that people make."""

import contextlib
import csv
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from itertools import combinations

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import facts  # noqa: E402

REGULATOR, TRANSISTOR, CONNECTOR = "linear-regulator/LP5907", "mosfet/AO3400A", "connector/S2B-PH-K-S"
# What the second reader reads wrong: file, what stands there, what it becomes, and where compare has to see it.
MISTAKES = [
    ("a digit", REGULATOR, "values.csv", "quiescent_current,-,12,25,uA", "quiescent_current,-,21,25,uA", {"quiescent_current typical"}),
    ("a unit", REGULATOR, "values.csv", "shutdown_current,-,0.2,1,uA", "shutdown_current,-,0.2,1,mA", {"shutdown_current typical", "shutdown_current most"}),
    ("least and most", REGULATOR, "values.csv", "output_capacitor,0.7,1,10,uF", "output_capacitor,10,1,0.7,uF", {"output_capacitor least", "output_capacitor most"}),
    ("a sign", REGULATOR, "limits.csv", "all,absolute,IN,-0.3V,6V", "all,absolute,IN,0.3V,6V", {"absolute IN low"}),
    ("two pins", REGULATOR, "pins.csv", "3,EN,input\n4,NC,no-connect", "3,NC,no-connect\n4,EN,input", {"pad 3 name", "pad 3 kind", "pad 4 name", "pad 4 kind"}),
    ("the inches", TRANSISTOR, "case.csv", "SOT-23,lead_width,0.30,0.40,0.50", "SOT-23,lead_width,0.012,0.016,0.020", {"lead_width least", "lead_width typical", "lead_width most"}),
    ("the next line", TRANSISTOR, "case.csv", "SOT-23,span,2.60,2.80,3.00", "SOT-23,span,1.40,1.60,1.80", {"span least", "span typical", "span most"}),
    ("a missing line", TRANSISTOR, "values.csv", "on_ohms,-,24,48,mohm,vgs=2.5V id=3A,2\n", "", {"on_ohms vgs=2.5V typical", "on_ohms vgs=2.5V most"}),
    ("a condition", TRANSISTOR, "values.csv", "1.45,V,id=250uA", "1.45,V,id=250mA", {"gate_threshold id"}),
    ("a column", CONNECTOR, "values.csv", "contact_ohms,-,-,10,mohm", "contact_ohms,-,10,-,mohm", {"contact_ohms typical", "contact_ohms most"}),
    ("left and right", CONNECTOR, "values.csv", "first,-,left", "first,-,right", {"first typical"}),
]


def run(*words):
    """Exit code and output of facts.py."""
    told = io.StringIO()
    with contextlib.redirect_stdout(told):
        code = facts.main(list(words))
    return code, told.getvalue()


def rows(*path):
    with open(os.path.join(*path), encoding="utf-8", newline="") as file:
        return list(csv.DictReader(file))


def change(old, new, *path):
    with open(os.path.join(*path), encoding="utf-8") as file:
        text = file.read()
    assert text.count(old) == 1, "%s stands %d times in %s" % (old, text.count(old), path)
    with open(os.path.join(*path), "w", encoding="utf-8") as file:
        file.write(text.replace(old, new))


class Facts(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.home)
        self.one, self.two, self.out = (os.path.join(self.home, name) for name in ("01", "02", "out"))
        for reader in (self.one, self.two):
            shutil.copytree(os.path.join(HERE, "facts"), reader)

    def compare(self, *readers):
        code, told = run("compare", *(readers or (self.one, self.two)), "--to", self.out)
        self.assertFalse(code)
        return told, rows(self.out, "differ.csv")

    def test_the_examples_are_complete(self):
        code, told = run("check", os.path.join(HERE, "facts"))
        self.assertEqual((code, told), (0, "3 parts, 0 faults\n"))

    def test_a_second_reader_without_mistakes(self):
        told, differ = self.compare()
        self.assertEqual(differ, [])
        self.assertRegex(told, r"(?m)^all +3 +(\d+) +\1 +0 +0$")

    def test_equal_numbers_may_be_written_otherwise(self):
        change("quiescent_current,-,12,25,uA,iout=0mA,5", "quiescent_current,-,0.012,0.025,mA,iout=0A ; no load,6", self.two, REGULATOR, "values.csv")
        change("all,absolute,IN,-0.3V,6V,4\nall,absolute,EN,-0.3V,6V,4", "all,absolute,EN IN,-300mV,6000mV,4", self.two, REGULATOR, "limits.csv")
        change("1,IN,power-in\n2,GND,ground", "2,GND,ground\n1,in,power-in", self.two, REGULATOR, "pins.csv")
        change("all,line_regulation,-,0.02,-,%/V,vin=vout+1V..5.5V", "all,line_regulation,-,0.2,-,mV/V,vin=VOUT+1V..5500mV", self.two, REGULATOR, "values.csv")
        # The same file from another day and address, and a title without its signs: the numbers of the maker tell which document it is.
        for old, new in (
            ("maker,Texas Instruments", "maker,TI"),
            ("Low-Noise, Low-IQ LDO", "Low Noise LDO"),
            ("date,JULY 2025", "date,APRIL 2012 - REVISED JULY 2025"),
            ("symlink/lp5907.pdf", "gpn/lp5907"),
            ("sha256,f5de", "sha256,0000"),
        ):
            change(old, new, self.two, REGULATOR, "source.csv")
        # Several choices may be parted by a blank or by a semicolon.
        change("reel 3000,output_voltage=1.8V,", "reel 3000,output_voltage=1.8V amps=0.2A,", self.one, REGULATOR, "source.csv")
        change("reel 3000,output_voltage=1.8V,", "reel 3000,amps=200mA;output_voltage=1.8V,", self.two, REGULATOR, "source.csv")
        for old, new in (("SOT-23,", "case 1,"),):  # every reader has another name for the case
            for file in ("source.csv", "case.csv"):
                with open(os.path.join(self.two, TRANSISTOR, file), encoding="utf-8") as text:
                    changed = text.read().replace(old, new)
                with open(os.path.join(self.two, TRANSISTOR, file), "w", encoding="utf-8") as text:
                    text.write(changed)
        # 0.2 mV/V are 0.02 % for each volt, and not 0.02 %/V: another unit, another thing.
        self.assertEqual([row["item"] for row in self.compare()[1]], ["line_regulation typical"])

    def test_another_document_is_told(self):
        change("document,SNVS798Q", "document,SNVS798P", self.two, REGULATOR, "source.csv")
        change("revision,Q", "revision,P", self.two, REGULATOR, "source.csv")
        self.assertEqual([row["item"] for row in self.compare()[1]], ["document value", "revision value"])

    def test_each_mistake_is_found_and_nothing_else(self):
        self.assertGreaterEqual(len(MISTAKES), 10)
        for _, part, file, old, new, _ in MISTAKES:
            change(old, new, self.two, part, file)
        told, differ = self.compare()
        expected = sorted((part, file, item) for _, part, file, _, _, items in MISTAKES for item in items)
        self.assertEqual(sorted((row["part"], row["file"], row["item"]) for row in differ), expected)
        lost = [row for row in differ if row["item"] == "on_ohms vgs=2.5V typical"][0]
        self.assertEqual((lost["A"], lost["B"], lost["page_A"], lost["page_B"]), ("24mohm", "-", "2", "-"))
        one_sided = 2 + 2  # the line that is missing, and the number in the wrong column
        self.assertRegex(told, r"(?m)^all +3 +\d+ +\d+ +%d +%d$" % (len(expected) - one_sided, one_sided))
        open_cells = [cell for row in rows(self.out, "agreed", TRANSISTOR, "case.csv") for cell in row.values() if cell == "?"]
        self.assertEqual(len(open_cells), 6)

    def test_the_check_finds_what_no_document_can_say(self):
        faults = {
            ("quiescent_current,-,12,25,uA", "quiescent_current,-,12,25,Hz"): "is no number in A",
            ("quiescent_current,-,12,25,uA", "quiescent_current,-,12uA,25,uA"): "`12uAuA` is no number in A",
            ("quiescent_current,-,12,25,uA", "quiescent_current,-,,25,uA"): "stays open: `typical` empty",
            ("quiescent_current,-,12,25,uA", "quiescent_current,-,25,12,uA"): "do not rise",
            ("quiescent_current,-,12,25,uA,iout=0mA,5", "quiescent_current,-,12,25,uA,iout=0mA,-"): "a number without a page",
            ("quiescent_current,-,12,25,uA,iout=0mA,5", "quiescent_current,-,12,25,uA,iout=0mA,500"): "the document has 52 pages",
            ("quiescent_current,-,12,25,uA,iout=0mA,5", "quiescent_current,-,12,25,uA,-,5"): "has to name `iout`",
            ("quiescent_current,-,12,25,uA,iout=0mA,5", "quiescent_current,-,12,25,uA,no load,5"): "made of `name=value`",
            ("all,quiescent_current,-,12,25,uA,iout=0mA,5\n", ""): "stays open: no line `quiescent_current`",
            ("all,quiescent_current", "all,quiet_current"): "there is no item `quiet_current`",
            ("enable_active,-,high", "enable_active,-,up"): "holds one of: high low",
            ("enable_fall,-,-,-,-,-,-", "enable_fall,0,-,0.4,V,-,6"): "input levels, `enable_low`",
            ("dropout,-,-,250,mV,iout=250mA", "dropout,-,-,250,mV,iout=100mA"): "say the same thing",
            ("pin=OUT", "pin=VOUT"): "there is no pin `VOUT`",
            ("pin=OUT", "pin=OUT-"): "there is no pin `OUT-`",
            ("counts_from,-,IN,-,-,pin=OUT,4", "counts_from,-,-,-,-,pin=-,-"): "no `counts_from` of OUT for its line `over-supply`",
        }
        for (old, new), expected in faults.items():
            with self.subTest(new):
                change(old, new, self.two, REGULATOR, "values.csv")
                code, told = run("check", os.path.join(self.two, REGULATOR))
                self.assertEqual(code, 1)
                self.assertIn(expected, told)
                self.assertRegex(told, r"(?m)%s/values.csv:\d+: " % REGULATOR)
                shutil.copy(os.path.join(self.one, REGULATOR, "values.csv"), os.path.join(self.two, REGULATOR))

    def test_what_a_document_does_not_show_has_no_page(self):
        """Rule 5: `no` stands where the document shows nothing of the thing. `yes` was seen somewhere."""
        change("gate_diode,-,no,-,-,-,1", "gate_diode,-,no,-,-,-,-", self.two, TRANSISTOR, "values.csv")
        self.assertEqual(run("check", os.path.join(self.two, TRANSISTOR))[0], 0)
        change("gate_diode,-,no,-,-,-,-", "gate_diode,-,yes,-,-,-,-", self.two, TRANSISTOR, "values.csv")
        self.assertIn("a number without a page", run("check", os.path.join(self.two, TRANSISTOR))[1])

    def test_the_check_of_the_other_files(self):
        for file, old, new, expected in (
            ("source.csv", "https://www", "http://www", "is not how forms.md writes it"),
            ("source.csv", "f5deda2f", "f5deda2", "is not how forms.md writes it"),
            ("source.csv", "-40C..125C,reel 3000,-,22", "-40C to 125C,reel 3000,-,22", "is not how forms.md writes it"),
            ("source.csv", "3000,output_voltage=1.8V", "3000,volts=1.8V", "there is no item `volts`"),
            ("source.csv", "number,LP5907MFX-3.3/NOPB", "number,LP5907MFX-3.0", "the first lines `number` have to be"),
            ("pins.csv", "5,OUT,power-out", "4,OUT,power-out", "say the same thing"),
            ("pins.csv", "5,OUT,power-out", "5,OUT,power", "is not how forms.md writes it"),
            ("pins.csv", "4,NC,no-connect\n", "", "4 pads, but case.csv has another number"),
            ("limits.csv", "all,absolute,EN,-0.3V,6V,4\n", "", "no line `absolute EN`"),
            ("limits.csv", "all,amps,,-,250mA", "all,amps,,-,250mV", "is no number in A"),
            ("limits.csv", "all,amps,,-,250mA", "all,amps,IN,-,250mA", "there is no limit `amps`"),
            ("limits.csv", "all,esd-hbm", "all,standoff", "there is no limit `standoff`"),
            ("case.csv", "SOT-23-5,pitch,-,0.95,-,mm,37\n", "", "no line `pitch`"),
            ("case.csv", "SOT-23-5,pitch,", "SOT23,pitch,", "there is no case `SOT23`"),
            ("notes.md", "- ISC", "\n".join("- line" for _ in range(9)) + "\n- ISC", "more than ten lines"),
        ):
            with self.subTest(new):
                change(old, new, self.two, REGULATOR, file)
                self.assertIn(expected, run("check", self.two)[1])
                shutil.copy(os.path.join(self.one, REGULATOR, file), os.path.join(self.two, REGULATOR))
        open(os.path.join(self.two, REGULATOR, "lp5907.pdf"), "w").close()
        self.assertIn("stay out of the repository", run("check", self.two)[1])
        os.remove(os.path.join(self.two, CONNECTOR, "lands.csv"))
        self.assertIn("lands.csv:0: stays open: no such file, and notes.md does not say why", run("check", self.two)[1])

    def test_a_form_that_is_still_open_waits(self):
        change("quiescent_current,-,12,25,uA", "quiescent_current,-,,25,uA", self.two, REGULATOR, "values.csv")
        told, differ = self.compare()
        self.assertEqual(differ, [])
        self.assertIn("1 parts wait", told)

    def drawing(self, reader, place):
        """A header with four contacts, two tabs and two holes; `place` says where somebody's drawing has a point."""
        numbers = "".join("%d,P%d,passive\n" % (n, n) for n in range(1, 5))
        with open(os.path.join(reader, CONNECTOR, "pins.csv"), "w", encoding="utf-8") as file:
            file.write("pad,name,kind\n%sM1,TAB1,no-connect\nM2,TAB2,no-connect\n" % numbers)
        change("side-2,pads,-,2,-", "side-2,pads,-,6,-", reader, CONNECTOR, "case.csv")
        pads = [(str(n), 1.25 * n, 0, 0.6, 1.7, "-") for n in range(1, 5)]
        pads += [("M1", -1.2, -2.65, 1.2, 1.8, "-"), ("M2", 7.45, -2.65, 1.2, 1.8, "-"), ("hole", 0.5, -4, "-", "-", "0.6x1.1"), ("hole", 5.7, -4, "-", "-", "0.6x1.1")]
        with open(os.path.join(reader, CONNECTOR, "lands.csv"), "w", encoding="utf-8") as file:
            file.write("case,pad,x,y,width,height,drill,page\n")
            for pad in pads:
                file.write("side-2,%s,%s,%s,%s,%s,%s,3\n" % place(*pad))

    def test_a_drawing_may_be_turned_and_moved(self):
        self.drawing(self.one, lambda *pad: pad)
        turned = {"0.6x1.1": "1.10x0.60"}
        self.drawing(self.two, lambda name, x, y, w, h, drill: (name, round(3 - y, 3), round(x - 7.1, 3), h, w, turned.get(drill, drill)))
        self.assertEqual(self.compare()[1], [])

    def test_a_drawing_seen_from_below_is_found(self):
        self.drawing(self.one, lambda *pad: pad)
        self.drawing(self.two, lambda name, x, y, *rest: (name, -x, y) + rest)
        items = {row["item"] for row in self.compare()[1]}
        self.assertTrue({"pad M1 y", "pad M2 y", "pad HOLE y"} <= items, items)

    def test_the_second_look(self):
        for _, part, file, old, new, _ in MISTAKES:
            change(old, new, self.two, part, file)
        first = self.compare()[1]
        lists = [rows(self.out, "again", name) for name in ("01.csv", "02.csv")]
        # Both hear the same: neither which number the other has, nor whether there is one.
        self.assertEqual(lists[0], lists[1])
        self.assertEqual(set(lists[0][0]), {"part", "file", "item", "said"})
        self.assertIn((TRANSISTOR, "values.csv", "on_ohms", ""), [tuple(row.values()) for row in lists[0]])
        told = " ".join(" ".join(row.values()) for row in lists[0])
        self.assertNotRegex(told, r"\d(mohm|uA|mA|uF|V)\b|least|typical|most|low|high")
        # The first has read well and says so; the second corrects nine of the mistakes and insists on two.
        self.assertEqual({(row["part"], row["file"], row["item"].split(" vgs")[0]) for row in first if "on_ohms" in row["item"]}.pop()[2], "on_ohms")
        for _, part, file, old, new, _ in MISTAKES[2:]:
            if new:
                change(new, old, self.two, part, file)
        shutil.copy(os.path.join(self.one, TRANSISTOR, "values.csv"), os.path.join(self.two, TRANSISTOR))
        for reader, word in ((self.one, "confirmed"), (self.two, "corrected")):
            facts.write(os.path.join(reader, "again.csv"), [facts.AGAIN] + [list(row.values())[:3] + [word] for row in lists[0]])
        left = self.compare()[1]
        self.assertEqual({row["item"].split()[0] for row in left}, {"quiescent_current", "shutdown_current"})
        self.assertEqual({(row["said_A"], row["said_B"]) for row in left}, {("confirmed", "corrected")})
        # Nobody is asked a third time; what is left is decided with the document in hand, and the decision is used.
        self.assertEqual([rows(self.out, "again", name) for name in ("01.csv", "02.csv")], [[], []])
        words = {"quiescent_current typical": "A", "shutdown_current typical": "0.2uA", "shutdown_current most": "B"}
        facts.write(os.path.join(self.out, "differ.csv"), [facts.DIFFER] + [list(row.values())[:-1] + [words[row["item"]]] for row in left])
        self.assertEqual([row["decided"] for row in self.compare()[1]], [words[row["item"]] for row in left])
        agreed = {row["item"]: row for row in rows(self.out, "agreed", REGULATOR, "values.csv")}
        self.assertEqual([agreed["quiescent_current"]["typical"], agreed["shutdown_current"]["typical"], agreed["shutdown_current"]["most"]], ["12uA", "0.2uA", "1mA"])

    def test_the_third_reading(self):
        """What two leave open goes with the one whom a third reader bears out."""
        three = os.path.join(self.home, "03")
        shutil.copytree(self.one, three)
        for _, part, file, old, new, _ in MISTAKES:
            change(old, new, self.two, part, file)
        # The third has a digit that nobody else has, a mistake of the second, and a line at a voltage of their own.
        change("quiescent_current,-,12,25,uA", "quiescent_current,-,13,25,uA", three, REGULATOR, "values.csv")
        change("1.45,V,id=250uA", "1.45,V,id=250mA", three, TRANSISTOR, "values.csv")
        change("on_ohms,-,24,48,mohm,vgs=2.5V", "on_ohms,-,24,48,mohm,vgs=1.8V", three, TRANSISTOR, "values.csv")
        left = self.compare(self.one, self.two, three)[1]
        heard = {row["item"]: (row["C"], row["third"]) for row in left}
        self.assertEqual(heard.pop("quiescent_current typical"), ("13uA", ""))
        self.assertEqual(heard.pop("gate_threshold id"), ("250mA", "B"))
        # A line that one has and two have not would go. Here the third read another one, which nobody bears out: that says nothing.
        self.assertEqual({heard.pop("on_ohms vgs=2.5V " + end) for end in ("typical", "most")}, {("-", "")})
        self.assertEqual({word for _, word in heard.values()}, {"A"})
        self.assertEqual(heard["shutdown_current most"][0], "1uA")
        agreed = {row["item"]: row for row in rows(self.out, "agreed", REGULATOR, "values.csv")}
        self.assertEqual([agreed["quiescent_current"]["typical"], agreed["shutdown_current"]["most"]], ["?", "1uA"])
        self.assertIn("id=250mA", {row["item"]: row for row in rows(self.out, "agreed", TRANSISTOR, "values.csv")}["gate_threshold"]["condition"])
        # Only what is still open goes back to the two, and a word under `decided` counts before the third reader.
        self.assertEqual({row["item"] for row in rows(self.out, "again", "01.csv")}, {"quiescent_current", "on_ohms"})
        self.assertEqual(rows(self.out, "again", "03.csv"), [])
        words = [list(row.values())[:-1] + ["B" if row["item"] == "shutdown_current most" else ""] for row in left]
        facts.write(os.path.join(self.out, "differ.csv"), [facts.DIFFER] + words)
        self.compare(self.one, self.two, three)
        agreed = {row["item"]: row for row in rows(self.out, "agreed", REGULATOR, "values.csv")}
        self.assertEqual(agreed["shutdown_current"]["most"], "1mA")

    def test_a_line_that_two_of_three_do_not_have_is_gone(self):
        three = os.path.join(self.home, "03")
        line = "on_ohms,-,24,48,mohm,vgs=2.5V id=3A,2\n"
        change(line, "", self.two, TRANSISTOR, "values.csv")
        shutil.copytree(self.two, three)
        left = self.compare(self.one, self.two, three)[1]
        self.assertEqual({(row["item"], row["A"], row["C"], row["third"]) for row in left}, {("on_ohms vgs=2.5V typical", "24mohm", "-", "B"), ("on_ohms vgs=2.5V most", "48mohm", "-", "B")})
        told = [row["condition"] for row in rows(self.out, "agreed", TRANSISTOR, "values.csv") if row["item"] == "on_ohms"]
        self.assertTrue(told and not [text for text in told if "vgs=2.5V" in text], told)

    def test_a_third_reading_is_handed_out(self):
        """After the blocks, with the edition to read in the form, and to one who has not read the part."""
        name = next(name for name, row in facts.LIST.items() if row["block"] == "2")
        self.addCleanup(setattr, facts, "THIRD", facts.THIRD)
        facts.THIRD = {name: {"part": name, "reader": "1", "address": "https://example.com/part.pdf", "edition": "DS1, C, May 2024", "look": "case.csv height"}}
        told = {}
        for reader in (1, 2):
            text = io.StringIO()
            with contextlib.redirect_stdout(text):
                facts.next_part(reader, os.path.join(self.home, "facts%d" % reader), len(facts.LIST))
            told[reader] = text.getvalue()
        self.assertNotIn(name + ",", told[2])
        last = told[1][told[1].index("Third reading, part 1 of your 1: " + name) :]
        self.assertNotIn("Block", last)
        for text in ("DS1, C, May 2024", "https://example.com/part.pdf", "case.csv height"):
            self.assertIn(text, last)
        laid = {row["item"]: row["value"] for row in rows(self.home, "facts1", name, "source.csv")}
        self.assertEqual((laid["address"], laid["document"]), ("https://example.com/part.pdf", ""))

    def test_the_third_list(self):
        for name, row in facts.THIRD.items():
            self.assertIn(name, facts.LIST)
            self.assertNotIn(int(row["reader"]), facts.who_reads(int(facts.LIST[name]["block"])), name)
            self.assertIn(int(row["reader"]), facts.READERS)
            self.assertRegex(row["address"], r"^https://\S+$")
            self.assertTrue(row["look"], name)

    def test_a_line_that_was_decided_away_is_gone(self):
        self.drawing(self.one, lambda *pad: pad)
        self.drawing(self.two, lambda name, *rest: (name.replace("M", "S"),) + rest)
        change("M1,TAB1,no-connect\nM2,TAB2,no-connect", "S1,TAB1,no-connect\nS2,TAB2,no-connect", self.two, CONNECTOR, "pins.csv")
        left = self.compare()[1]
        self.assertTrue({"pad M1 x", "pad S1 x", "pad M2 name", "pad S2 name"} <= {row["item"] for row in left}, left)
        decided = [list(row.values())[:-1] + ["-" if row["item"].startswith("pad S") else "A"] for row in left]
        facts.write(os.path.join(self.out, "differ.csv"), [facts.DIFFER] + decided)
        self.compare()
        for file in ("pins.csv", "lands.csv"):
            pads = [row["pad"] for row in rows(self.out, "agreed", CONNECTOR, file)]
            self.assertEqual([pad for pad in pads if pad[0] in "MS"], ["M1", "M2"], file)

    def test_every_family_has_a_form_that_can_be_filled_in(self):
        families = [name for name in facts.FORMS if name not in ("chip", "enable", "inputs", "lockout")]
        self.assertGreater(len(families), 40)
        for family in families:
            with self.subTest(family):
                name = family + "/X1"
                facts.LIST[name] = dict(block="1", family=family, name="X1", maker="M", numbers="X1-A X1-B", why="")
                self.addCleanup(facts.LIST.pop, name)
                facts.lay(name, os.path.join(self.home, "new", name))
                files = facts.load(os.path.join(self.home, "new"))[0][name]
                empty = facts.Part(name, files)
                self.assertIn("stays open", "".join(empty.faults))
                form = facts.FORMS[family]
                self.assertEqual([row.cells["item"] for row in empty.rows["values.csv"]], list(form.items))
                for item in form.items.values():
                    self.assertTrue(item.words or item.units or item == form.items[item.name], item)
                    self.assertEqual([unit for unit in item.units if facts.unit(unit) is None], [], item)
                    self.assertTrue(all(re.fullmatch("[a-z]+", word) for word in item.keys + item.at), item)
                # A document that says nothing: every cell `-`, and the form is complete.
                lines = {"values.csv": [[item, "-", "-", "-", "-", "-", "-"] for item in form.items]}
                lines["limits.csv"] = [["all", what, "", "-", "-", "-"] for what in form.limits if what not in facts.PIN_LIMITS]
                lines["case.csv"] = [["one", item, "-", "2" if item == "pads" else "-", "-", "x" if item == "pads" else "mm", "1" if item == "pads" else "-"] for item in facts.CASE]
                lines["pins.csv"] = [["1", "A", "passive"], ["2", "K", "passive"]]
                if "chip" in form.takes:
                    lines["limits.csv"] += [["all", "absolute", "A K", "-", "-", "-"]]
                source = [["maker", "M"], ["title", "T"], ["document", "-"], ["revision", "-"], ["date", "-"], ["address", "https://a.b/c.pdf"], ["sha256", "0" * 64], ["pages", "3"]]
                lines["source.csv"] = [line + ["", "", "", "", "-"] for line in source] + [["number", n, "one", "-", "-", "-", "-"] for n in ("X1-A", "X1-B")]
                files = {file: "\n".join(",".join(line) for line in [facts.HEADS[file]] + rest) for file, rest in lines.items()}
                files["notes.md"] = "- no pattern, so no lands.csv"
                self.assertEqual(facts.Part(name, files).faults, [])

    def test_the_scheme(self):
        self.assertEqual(sorted(tuple(sorted(pair)) for pair in facts.PAIRS), list(combinations(range(1, 6), 2)))
        blocks = [int(row["block"]) for row in facts.LIST.values() if row["block"] != "0"]
        self.assertEqual(blocks, sorted(blocks))
        self.assertEqual(sorted(set(blocks)), list(range(1, max(blocks) + 1)))
        load = [facts.who_reads(block) for block in blocks]
        parts = [sum(reader in pair for pair in load) for reader in facts.READERS]
        for alike in (parts[:5], parts[5:7], parts[7:]):
            self.assertEqual(max(alike), min(alike), "every reader of a list has as many parts as the others")
            self.assertTrue(min(alike))
        self.assertTrue(all(len(set(pair)) == 2 for pair in load), "two read each part")
        for block, pair in zip(blocks, load):
            self.assertEqual((max(pair) > 5) + (max(pair) > 7), (block > facts.FIRST_LIST) + (block > facts.SECOND_LIST), "nobody reads in the list of others")
        with open(os.path.join(HERE, "README.md"), encoding="utf-8") as file:
            told = re.findall(r"\| *(\d+) *\| *(\d) *\| *(\d) *(?=\|)", file.read())
        self.assertEqual({int(block): (int(a), int(b)) for block, a, b in told}, {block: facts.who_reads(block) for block in set(blocks)})

    def test_the_fourth_list_comes_first(self):
        """And each part whose document is known has its address in the form, the same for both readers."""
        for reader in facts.THIRD_PAIR:
            told, home = io.StringIO(), os.path.join(self.home, "facts%d" % reader)
            with contextlib.redirect_stdout(told):
                facts.next_part(reader, home, len(facts.LIST))
            blocks = [int(block) for block in re.findall("^Block ([0-9]+), ", told.getvalue(), re.M)]
            self.assertEqual(blocks, sorted(blocks, key=lambda block: (block <= facts.THIRD_LIST, block)))
            self.assertGreater(min(blocks), facts.SECOND_LIST)
            known = [name for name in facts.DOCUMENTS if os.path.isdir(os.path.join(home, name))]
            self.assertTrue(known)
            for name in known:
                laid = {row["item"]: row["value"] for row in rows(home, name, "source.csv")}
                self.assertEqual(laid["address"], facts.DOCUMENTS[name]["document"])
                self.assertIn(facts.DOCUMENTS[name]["sha256"], told.getvalue())

    def test_the_list(self):
        self.assertTrue(all(row["family"] in facts.FORMS and row["numbers"] and row["maker"] and row["why"] for row in facts.LIST.values()))
        numbers = [number for row in facts.LIST.values() for number in row["numbers"].split()]
        self.assertEqual(len(numbers), len(set(numbers)), "a number stands twice")
        for name, row in facts.LIST.items():
            self.assertRegex(name, r"^[a-z0-9-]+/[A-Za-z0-9_.+()-]+$")

    def test_score(self):
        """What a reader has against packages: only what the forms ask for, and the pad below under either name."""
        packages = {
            "transistor/pins.csv": "part,pad,name,kind\nQ1,1,G,passive\nQ1,2,S,passive\nQ1,3,DRAIN,passive\nQ2,1,B,passive\n",
            "transistor/limits.csv": "part,what,pin,low,high,page\nQ1,volts,,,30V,1\nQ1,amps,,,5700mA,1\nQ1,gate,,,20V,1\nQ1,ambient,,-55C,150C,1\nQ2,volts,,,1V,1\n",
            "regulator/pins.csv": "pad,name,kind\n1,IN,power-in\n2,GND,ground\n3,EN,input\n4,OUT,power-out\n5,PAD,ground\n",
            "regulator/limits.csv": "part,what,pin,low,high,page\nU1,operating,IN,2.2V,5.5V,5\nU1,operating,OUT,3.234V,3.366V,5\nU1,junction,,-40C,125C,5\n",
        }
        for path, text in packages.items():
            os.makedirs(os.path.join(self.home, "registry", path.split("/")[0], "test"), exist_ok=True)
            with open(os.path.join(self.home, "registry", path.replace("/", "/test/")), "w", encoding="utf-8") as file:
                file.write(text)
        with open(os.path.join(self.home, "known.txt"), "w", encoding="utf-8") as file:
            file.write("# a comment\n%s transistor Q1\n%s regulator U1\nlogic/not-read transistor\n" % (TRANSISTOR, REGULATOR))
        with open(os.path.join(self.one, REGULATOR, "pins.csv"), "w", encoding="utf-8") as file:
            file.write("pad,name,kind\n1,IN,power-in\n2,GND,ground\n3,EN,input\n4,OUT,power-out\nEP,EP,no-connect\n")
        code, told = run("score", self.one, os.path.join(self.home, "registry"), os.path.join(self.home, "known.txt"))
        self.assertFalse(code)
        self.assertIn("%s (-, 3.1): 9 numbers, 2 differ, 0 are missing" % TRANSISTOR, told)
        self.assertIn("pad 3 name: D, known DRAIN", told)
        self.assertIn("gate high: 12V, known 20V", told)
        self.assertNotIn("ambient", told, "a transistor is not asked for it")
        self.assertRegex(told, "%s [(].*[)]: 13 numbers, 1 differ, 0 are missing" % REGULATOR)
        self.assertIn("pad EP kind: no-connect, known ground", told)
        self.assertNotIn("3.234V", told, "our packages compute the range of an output")

    def git(self, *words, where="clone"):
        name = ["-c", "user.name=reader", "-c", "user.email=reader@example.org"]
        subprocess.run(["git", "-C", os.path.join(self.home, where)] + name + list(words), check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def test_what_somebody_else_reads(self):
        """Its reader is led past it, and never to a name that is not in the list."""
        self.assertEqual([name for name in facts.ELSEWHERE if name not in facts.LIST], [])
        left = {row["block"] for name, row in facts.LIST.items() if name not in facts.ELSEWHERE}
        name = next(name for name in sorted(facts.ELSEWHERE) if facts.LIST[name]["block"] in left)
        block = facts.LIST[name]["block"]
        reader = min(facts.who_reads(int(block)))

        def all_of_them():
            told = io.StringIO()
            with contextlib.redirect_stdout(told):
                facts.next_part(reader, os.path.join(self.home, "facts"), len(facts.LIST))
            return told.getvalue()

        self.assertNotIn(name + ",", all_of_them())
        self.assertIn("Block %s, " % block, all_of_them())
        others = facts.ELSEWHERE
        self.addCleanup(setattr, facts, "ELSEWHERE", others)
        facts.ELSEWHERE = others - {name}
        self.assertIn(name + ",", all_of_them())

    def test_a_reader_with_a_clone(self):
        """From `next` to the second look, with branches, as the README tells it."""
        shutil.copytree(HERE, os.path.join(self.home, "main", "plan", "reading"), ignore=shutil.ignore_patterns("__pycache__", "again"))
        self.git("init", "-q", "-b", "main", where="main")
        self.git("add", ".", where="main")
        self.git("commit", "-q", "-m", "list", where="main")
        subprocess.run(["git", "clone", "-q", os.path.join(self.home, "main"), os.path.join(self.home, "clone")], check=True)

        def tool(*words):
            made = subprocess.run([sys.executable, "plan/reading/facts.py"] + list(words), cwd=os.path.join(self.home, "clone"), stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            return made.returncode, made.stdout.decode()

        mine = [name for name, row in facts.LIST.items() if row["block"] == "1"]
        code, told = tool("next", "1", "facts/")
        self.assertIn("Block 1, part 1 of your ", told)
        self.assertIn(mine[0], told)
        self.assertIn("is laid out", told)
        self.assertRegex(tool("next", "1", "facts/")[1], r"%s is begun and has \d+ faults" % mine[0])
        with open(os.path.join(self.home, "clone", "facts", "missing.csv"), "a", encoding="utf-8") as file:
            file.write("%s,%s,no-document\n" % tuple(mine[0].split("/")))
        self.assertIn(mine[1], tool("next", "1", "facts/")[1])
        # With two helpers three parts are read at once: each has its own, and who is done gets the next that nobody has.
        told = tool("next", "1", "facts/", "3")[1]
        self.assertEqual([told.count(name) for name in mine[1:5]], [2, 2, 2, 0], told)
        self.assertEqual((told.count("is begun"), told.count("is laid out")), (1, 2), told)
        with open(os.path.join(self.home, "clone", "facts", "missing.csv"), "a", encoding="utf-8") as file:
            file.write("%s,%s,refused\n" % tuple(mine[2].split("/")))
        told = tool("next", "1", "facts/", "3")[1]
        self.assertEqual([told.count(name) for name in mine[1:5]], [2, 0, 2, 2], told)
        self.assertEqual((told.count("is begun"), told.count("is laid out")), (2, 1), told)
        self.assertEqual([tool("next", "1", "facts/", many)[0] for many in ("0", "x")], [2, 2])
        # Reader 3 has nothing in block 1, reader 7 begins with the second list, and nobody has the number 8.
        self.assertIn("Block 2, part 1 of your ", tool("next", "3", "facts/")[1])
        self.assertIn("Block 26, part 1 of your ", tool("next", "7", "facts/")[1])
        self.assertEqual(tool("next", "10", "facts/")[0], 2)
        shutil.rmtree(os.path.join(self.home, "clone", "facts"))
        for reader, source in (("01", self.one), ("02", self.two)):
            if reader == "02":
                change("quiescent_current,-,12,25,uA", "quiescent_current,-,21,25,uA", source, REGULATOR, "values.csv")
            self.git("checkout", "-q", "-B", "reading/" + reader, "origin/main")
            shutil.copytree(source, os.path.join(self.home, "clone", "facts"))
            self.git("add", "facts")
            self.git("commit", "-q", "-m", "block 1")
            self.git("push", "-q", "origin", "reading/" + reader)
        code, told = tool("compare", "origin/reading/01", "origin/reading/02", "--to", self.out)
        self.assertEqual(code, 0, told)
        self.assertEqual([row["item"] for row in rows(self.out, "differ.csv")], ["quiescent_current typical"])
        # The coordinator puts the lists on the main line, the reader fetches it and asks what is next.
        shutil.copytree(os.path.join(self.out, "again"), os.path.join(self.home, "main", "plan", "reading", "again"))
        self.git("add", ".", where="main")
        self.git("commit", "-q", "-m", "again", where="main")
        self.git("fetch", "-q", "origin", "main")
        told = tool("next", "2", "facts/")[1]
        self.assertIn("1 lines of facts/again.csv", told)
        again = os.path.join(self.home, "clone", "facts", "again.csv")
        self.assertEqual([list(row.values()) for row in rows(again)], [[REGULATOR, "values.csv", "quiescent_current", ""]])
        change("quiescent_current,\n", "quiescent_current,corrected\n", again)
        self.assertNotIn("again.csv", tool("next", "2", "facts/")[1])


if __name__ == "__main__":
    unittest.main()
