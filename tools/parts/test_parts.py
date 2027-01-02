#!/usr/bin/env python3
"""Tests of parts.py: python3 tools/parts/test_parts.py

The tables in examples/ are of invented parts. Whether the packages compile and do what the tables say is tried by
`cargo test -p nihilo --test packages tables_become_packages`."""

import contextlib
import csv
import io
import math
import os
import re
import shutil
import sys
import tempfile
import types
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import analog_switch  # noqa: E402
import case  # noqa: E402
import current_sense_amplifier  # noqa: E402
import efuse  # noqa: E402
import lacking  # noqa: E402
import ntc  # noqa: E402
import parts  # noqa: E402
import step_down  # noqa: E402
import witness  # noqa: E402
from logic import level, line_through  # noqa: E402
from package import cheapest_first, lockout, stocked  # noqa: E402
from sheet import Missing, Open, Product, Sheet, Trouble, fill, number, si  # noqa: E402

EXAMPLES = os.path.join(HERE, "examples")
SHOP = parts.table(os.path.join(EXAMPLES, "shop.csv"))


class Changed:
    """An example with some of its text replaced."""

    def __init__(self, name, file=None, old="", new=""):
        self.room = tempfile.TemporaryDirectory()
        self.home = os.path.join(self.room.name, name)
        shutil.copytree(os.path.join(EXAMPLES, name), self.home)
        if file:
            path = os.path.join(self.home, file)
            with open(path, encoding="utf-8") as one:
                text = one.read()
            assert old in text, old
            with open(path, "w", encoding="utf-8") as one:
                one.write(text.replace(old, new, 1))

    def __enter__(self):
        return self.home

    def __exit__(self, *_):
        self.room.cleanup()


def written(home):
    return parts.package(home, SHOP)[1]


class Tables(unittest.TestCase):
    def test_units(self):
        for text, value in (("17mohm", 0.017), ("5500mV", 5.5), ("0.02%/V", 2e-4), ("0.001%/mA", 0.01), ("6nC", 6e-9), ("0.95mm", 0.95), ("2x", 2.0), ("193.4C/W", 193.4)):
            self.assertAlmostEqual(number(text), value, delta=abs(value) * 1e-9)
        for value, unit, text in ((0.0173, "ohm", "17.3mohm"), (3.3, "V", "3.3V"), (8.13e-10, "F", "813pF"), (1e6, "ohm", "1Mohm"), (0, "V", "0V"), (30, "V", "30V")):
            self.assertEqual(si(value, unit), text)

    def test_a_resistor_of_a_bench_can_be_had(self):
        # There is none of 270 kohm in the registry, and of 27 kohm there is one.
        self.assertAlmostEqual(stocked(27.5e3), 27e3)
        self.assertAlmostEqual(stocked(270e3), 330e3)
        # Two of 2.2 uF side by side.
        with Changed("step-down/DOWN2", "values.csv", "all,input_capacitor,-,10uF", "all,input_capacitor,-,4.4uF") as home:
            text = written(home)["package.nhl"]
        self.assertIn("need decoupling VIN 4.7uF", text)
        self.assertIn("The document has 4.4 uF", text)

    def test_what_is_in_doubt_or_missing_gets_no_package(self):
        for name, file, old, new, kind, told in (
            ("mosfet/COOL60", "values.csv", "2400pF", "?", Open, "input_capacitance"),
            ("mosfet/COOL60", "limits.csv", "all,volts,,-,60V", "all,volts,,-,?", Open, "volts"),
            ("mosfet/COOL60", "pins.csv", "all,4,G,passive", "all,4,?,passive", Open, "pins"),
            ("mosfet/COOL60", "limits.csv", "all,theta-ja,,-,50C/W", "all,theta-ja,,-,-", Missing, "theta-ja"),
            ("mosfet/COOL60", "case.csv", "DFN-8,span,5.9,6,6.1", "DFN-8,span,-,-,-", Missing, "span"),
            ("linear-regulator/REG89", "values.csv", "all,dropout,-,300mV", "all,dropout,-,-", Missing, "dropout"),
            ("diode/ONE40", "limits.csv", "all,amps,,-,1A", "all,amps,,-,-", Missing, "amps"),
        ):
            with self.subTest(name + " " + told), Changed(name, file, old, new) as home:
                with self.assertRaisesRegex(kind, told):
                    written(home)

    def test_a_dissipation_stands_for_a_thermal_resistance(self):
        # Half a watt lifts the junction from 25 C to its 125 C.
        with Changed("linear-regulator/REG89", "limits.csv", "all,theta-ja,,-,180C/W", "all,theta-ja,,-,-") as home:
            text = written(home)["package.nhl"]
        self.assertIn("theta-ja 200C/W", text)
        self.assertIn("has no thermal resistance, only that it takes 0.5W", text)

    def test_a_doubt_that_no_number_hangs_on_is_told_and_does_no_harm(self):
        with Changed("mosfet/COOL60", "source.csv", "May 2024", "?") as home:
            _, files, notes, _ = parts.package(home, SHOP)
            self.assertIn("not needed, and still open: source.csv: date", notes)
            self.assertNotIn("?", files["package.nhl"])

    def test_the_same_tables_give_the_same_bytes(self):
        for home in parts.homes([EXAMPLES]):
            self.assertEqual(written(home), written(home))

    def test_the_model_has_the_numbers_of_the_table(self):
        text = written(os.path.join(EXAMPLES, "mosfet/COOL60"))["package.nhl"]
        vto, kp, rds = (number(re.search(r"%s (\S+)" % key, text).group(1)) for key in ("vto", "kp", "rds"))
        for vgs, ohms in ((10, 3.5e-3), (4.5, 4.8e-3)):
            self.assertAlmostEqual(rds + 1 / (kp * (vgs - vto)), ohms, delta=0.02 * ohms)
        # 6.3 mohm at 150 C over 3.5 at 25: 1.8 times, 1.64 at 125.
        self.assertIn("hot 1.64;", text)
        # The charge of the gate, 20 nC at 4.5 V and 30 V.
        cgs, cgd = (number(re.search(r"%s (\S+)" % key, text).group(1)) for key in ("cgs", "cgd"))
        self.assertAlmostEqual(cgs * 4.5 + cgd * 34.5, 20e-9, delta=2e-10)

    def test_a_junction_is_as_steep_as_one(self):
        """Two highest voltages far apart are a resistance: a diode through them with `n` 7 would leak milliamperes."""
        with Changed("diode/ONE40", "values.csv", "all,forward_curve,-,250mV,-,if=10mA,2\n", "") as home:
            text = written(home)["package.nhl"]
        start, n, rs = (number(re.search(r"diode d A K .*?\b%s (\S+)" % key, text).group(1)) for key in ("is", "n", "rs"))
        self.assertLessEqual(n, 2)
        self.assertLess(start, 1e-5)
        for amps, volts in ((1, 0.55), (3, 0.85)):
            self.assertAlmostEqual(n * 0.02585 * math.log(amps / start) + amps * rs, volts, delta=0.01)

    def test_a_charger_that_steps_down_has_shares_of_its_own_numbers(self):
        """What the table has in volts, in per cent or at one current becomes what the model counts with."""
        files = written(os.path.join(EXAMPLES, "charger/BUCK1"))
        text = files["package.nhl"]
        said = lambda key: re.search(r"param %s \S+ (\S+)" % key, text).group(1)
        self.assertEqual([said(key) for key in ("full", "sense", "hertz", "slow", "slow_share", "end_share", "again", "after")], ["4.1V", "100mV", "400kHz", "0.665", "0.175", "0.16", "0.955", "0"])
        # 50 mV at 10 mA, and 40 ns from 90 to 10 % of 2 nF: 2.2 times 9.09 ohm times that.
        self.assertIn("switch d_up VCC DRV ron 5ohm", text)
        self.assertIn("switch d_down DRV VG ron 9.09ohm", text)
        self.assertIn("scenario tracks", files["test/main.nhl"])
        self.assertIn("net B1 7.15V", files["test/wrong/too-many-cells.nhl"])
        with Changed("charger/BUCK1", "values.csv", "all,frequency,-,400kHz,-,-,1\n", "") as home:
            with self.assertRaises(Missing):
                written(home)

    def test_one_number_below_ground_is_no_highest_voltage(self):
        """A table with a single column says "output to ground, -1 V": the switch pin goes up to the supply all the same."""
        with Changed("step-down/DOWN2", "limits.csv", "all,absolute,SW,-0.3V,-,1\n", "all,absolute,SW,-1V,-1V,1\n") as home:
            files = written(home)
        self.assertNotIn("-1V", files["package.nhl"])
        self.assertNotIn(",SW,", files["test/limits.csv"])

    def test_a_diode_leaks_no_more_than_its_table_allows(self):
        """One buys it for that: a start current from the forward curve alone may be a thousand times as large."""
        line = "all,capacitance,-,-,2pF,vr=0V,2\n"
        for usual, most in (("3pA", "5nA"), ("-", "10pA")):
            with Changed("diode/TWO70", "values.csv", line, line + "all,reverse,-,%s,%s,vr=70V tj=25C,2\n" % (usual, most)) as home:
                text = written(home)["package.nhl"]
            start, n, rs = (number(re.search(r"diode d1 .*?\b%s (\S+)" % key, text).group(1)) for key in ("is", "n", "rs"))
            self.assertLessEqual(start, number(most))
            for amps, volts in ((1e-3, 0.715), (0.15, 1.25)):
                self.assertAlmostEqual(n * 0.02585 * math.log(amps / start) + amps * rs, volts, delta=0.01)

    def test_versions_are_a_catalog(self):
        files = written(os.path.join(EXAMPLES, "linear-regulator/REG89"))
        self.assertEqual([line.split(",")[0] for line in files["reg89.csv"].splitlines()], ["mpn", "REG89-33", "REG89-50"])
        self.assertIn('catalog "reg89.csv"', files["package.nhl"])

    def test_a_number_that_carries_less_says_so(self):
        """What one chooses with an order number may be an item or a limit, and several at once."""
        with Changed("linear-regulator/REG89", "source.csv", "output_voltage=5V", "output_voltage=5V amps=600mA") as home:
            rows = written(home)["reg89.csv"].splitlines()
            self.assertIn("600mA", rows[2])
            self.assertNotIn("600mA", rows[1])

    def test_what_nobody_can_use_is_not_passed_over(self):
        for new, why in (("?", "open: what REG89-50 differs in"), ("colour=red", "missing: a use for colour")):
            with self.subTest(new), Changed("linear-regulator/REG89", "source.csv", "output_voltage=5V", new) as home:
                _, files, notes, _ = parts.package(home, SHOP)
                self.assertTrue(any(why in note for note in notes), notes)
                self.assertNotIn("REG89-50", files["package.nhl"])

    def test_a_condition_in_doubt_stops_only_who_asks_for_it(self):
        with Changed("linear-regulator/REG89", "values.csv", "iout=0", "iout=?") as home:
            written(home)
        with Changed("mosfet/COOL60", "values.csv", "vgs=4.5V", "vgs=?") as home:
            with self.assertRaisesRegex(Open, "at which vgs"):
                written(home)

    def test_a_connector_alone_has_a_second_one_to_lead_to(self):
        main = written(os.path.join(EXAMPLES, "connector/SHELL4"))["test/main.nhl"]
        self.assertIn("j11.", main)
        self.assertIn("j12.", main)

    def test_a_connector_whose_maker_names_no_current(self):
        with Changed("connector/SHELL4", "limits.csv", "all,amps,,-,1A,1", "all,amps,,-,-,-") as home:
            package = written(home)["package.nhl"]
        self.assertIn("names no current", package)
        self.assertNotRegex(package, r"passive max|amps")

    def test_supplies_on_both_sides_of_ground_count_together(self):
        with Changed("analog-switch/PAIR2", "values.csv", "vcc=4.5V..5.5V", "vcc=±2.5V") as home:
            self.assertIn("param volts_3 voltage 5V", written(home)["package.nhl"])

    def test_a_switch_between_the_lines_of_its_table(self):
        """A straight line over 1 / V: 60 ohm at 2 V and 10 ohm at 4 V are 26.667 ohm at 3 V."""
        points = [(2.0, 60.0), (4.0, 10.0), (4.0, 10.0)]
        self.assertAlmostEqual(analog_switch.resistance(points, 3.0), 26.6667, 3)
        self.assertEqual(analog_switch.resistance(points, 4.0), 10.0)

    def test_a_regulator_that_wants_ohms_in_series_gets_them_in_its_test(self):
        line = "all,output_capacitor,1uF,-,-,-,1"
        with Changed("linear-regulator/REG89", "values.csv", line, line + "\nall,output_esr,0.3ohm,-,22ohm,-,1") as home:
            files = written(home)
        for name in ("test/main.nhl", "test/wrong/too-much-current.nhl"):
            self.assertIn("Vzh(100uF)", files[name])
            self.assertIn("place w", files[name])
        with Changed("linear-regulator/REG89", "values.csv", line, line + "\nall,output_esr,5ohm,-,22ohm,-,1") as home:
            with self.assertRaisesRegex(Missing, "so much in series"):
                written(home)

    def test_a_lying_connector_opens_downwards(self):
        """However the maker has drawn it: contact 1 is on the left then."""
        case_file = "case,pad,x,y,width,height,drill,page\n"
        for rows, first in ((((0, 0), (2, 0)), "left"), (((2, 0), (0, 0)), "left"), (((0, 2), (0, 0)), "left"), (((0, 0), (0, 2)), "left"), (((0, 0), (2, 0)), "right")):
            with self.subTest(str(rows) + first), tempfile.TemporaryDirectory() as room:
                home = os.path.join(room, "connector", "X")
                os.makedirs(home)
                for name, text in (("source", "item,value,case,ambient,packing,differs,page\nnumber,X,c,-,-,-,1\n"),
                                   ("lands", case_file + "".join("c,%d,%g,%g,1,2,-,1\n" % (i + 1, x, y) for i, (x, y) in enumerate(rows))),
                                   ("values", "item,least,typical,most,unit,condition,page\nfirst,-,%s,-,-,-,1\nfacing,-,side,-,-,-,1\n" % first)):
                    with open(os.path.join(home, name + ".csv"), "w", encoding="utf-8") as file:
                        file.write(text)
                sheet = Sheet(home)
                pads = case.turned(Product(sheet, sheet.numbers[0]), ["1", "2"])
                sign = -1 if first == "left" else 1
                self.assertEqual([(round(p[1], 6), round(p[2], 6) + 0.0) for p in pads], [(sign, 0), (-sign, 0)])
                # A pad that was drawn upright lies across after a quarter.
                self.assertEqual(tuple(pads[0][3:5]), (1, 2) if rows[0][1] == rows[1][1] else (2, 1))

    def test_the_lower_end_of_what_counts_from_another_pin_may_stay_open(self):
        with Changed("step-down/DOWN2", "limits.csv", "over-supply,BST,-,6V", "over-supply,BST,?,6V") as home:
            self.assertIn("over-supply 6V", written(home)["package.nhl"])
        with self.assertRaises(Open), Changed("step-down/DOWN2", "limits.csv", "over-supply,BST,-,6V", "over-supply,BST,-,?") as home:
            written(home)

    def test_a_network_at_comp_needs_both_slopes(self):
        for item in ("amplifier_gm,-,300uA/V", "power_gm,-,8A/V"):
            with self.assertRaises(Missing), Changed("step-down/COMP2", "values.csv", "all,%s,-,-,2" % item, "") as home:
                written(home)

    def test_levels_as_shares_name_their_supply(self):
        self.assertIn("pin 3 EN input supply IN vih 0.7 vil 0.3", written(os.path.join(EXAMPLES, "reference", "SHARE25"))["package.nhl"])

    def test_a_level_at_one_supply_is_no_share_of_it(self):
        # In volts at 12 V alone: nothing says that it moves with the supply. A share is one at any supply.
        self.assertEqual(level("vih", line_through([(12.0, 2.2), (12.0, 2.2)], True)), "vih 2.2V")
        self.assertEqual(level("vil", line_through([(12.0, 0.8)], False)), "vil 800mV")
        with Changed("gate-driver/HALF100", "values.csv", "all,input_high,2.2V,-,-,vcc=8V..14V,2", "all,input_high,0.7xVCC,-,-,vcc=12V,2") as home:
            self.assertIn("pin 5 HI input supply VDD vih 0.7 vil 800mV", written(home)["package.nhl"])

    def test_what_was_looked_up_fills_open_cells_only(self):
        rows = [{"item": "on_delay", "least": "-", "typical": "?", "most": "3ms", "page": "6"}]
        entry = {"at": "item=on_delay", "is": "typical=2ms", "page": "7"}
        fill(rows, entry)
        self.assertEqual((rows[0]["typical"], rows[0]["most"], rows[0]["page"]), ("2ms", "3ms", "7"))
        for wrong in ({"at": "item=on_delay", "is": "most=4ms"}, {"at": "item=off_delay", "is": "most=4ms"}, {"at": "item=on_delay", "is": "mots=4ms"}):
            with self.assertRaises(Trouble):
                fill(rows, dict(wrong, page="7"))
        # Two readers have meanwhile read the same.
        fill(rows, entry)
        fill(rows, {"at": "+ item=off_delay", "is": "most=4ms", "page": "8"})
        self.assertEqual(rows[1], {"part": "all", "item": "off_delay", "least": "-", "typical": "-", "most": "4ms", "page": "8"})
        # What two readers agree about only gives way when the line says what it was.
        fill(rows, {"at": "item=off_delay", "is": "most=4ms->5ms", "page": "9"})
        self.assertEqual((rows[1]["most"], rows[1]["page"]), ("5ms", "9"))
        with self.assertRaises(Trouble):
            fill(rows, {"at": "item=off_delay", "is": "most=4.5ms->6ms", "page": "9"})
        # Of the lands there may be none yet.
        lands = []
        fill(lands, {"at": "+ pad=1", "is": "x=-2 y=-1.2 width=1.8 height=1.2", "page": "3"})
        self.assertEqual(lands, [{"part": "all", "pad": "1", "x": "-2", "y": "-1.2", "width": "1.8", "height": "1.2", "drill": "-", "page": "3"}])

    def test_a_crystal_with_four_pads_needs_to_tell_where_they_are(self):
        """In two rows across its long side the pads 2 and 4 would change places, and with them ground and the crystal."""
        written(os.path.join(EXAMPLES, "crystal/XTAL32"))
        with Changed("crystal/XTAL32", "case.csv", "body_across,-,2.5", "body_across,-,5") as home:
            self.assertRaises(Missing, written, home)

    def test_a_lockout_that_is_printed_is_no_estimate(self):
        """Falling edge and hysteresis give the rising one; the falling edge alone stays, and only the other is an estimate."""

        class Printed:
            def __init__(self, **printed):
                self.printed = printed

            def value(self, item):
                return self.printed.get(item)

            def lines(self, item):
                return []

        class Piece:
            def __init__(self, **printed):
                self.product, self.told, self.notes = Printed(**printed), [], []

            def estimate(self, text):
                self.told.append(text)

        both, one, none = Piece(lockout_fall=1.9, lockout_hysteresis=0.3), Piece(lockout_fall=1.7), Piece()
        self.assertEqual((tuple(round(x, 6) for x in lockout(both, 2.5)), both.told), ((2.2, 1.9), []))
        begins, ends = lockout(one, 1.8)
        self.assertEqual((ends, len(one.told)), (1.7, 1))
        self.assertGreater(begins, ends)
        self.assertEqual((lockout(none, 2.0), len(none.told)), ((1.9, 1.76), 1))

    def test_which_way_a_phase_drives_is_not_guessed(self):
        with self.assertRaises(Missing), Changed("h-bridge/BRIDGE3", "values.csv", "all,phase_forward,-,low,-,-,2\n", "") as home:
            written(home)
        for name, ahead in (("BRIDGE3", 0), ("BRIDGE4", 1)):
            self.assertIn("param ahead number %d" % ahead, written(os.path.join(EXAMPLES, "h-bridge", name))["package.nhl"])

    def test_the_points_of_a_hall_switch(self):
        """Those of one piece go together: of a latch the most sensitive has both closest to zero, and never one beyond the other."""
        text = written(os.path.join(EXAMPLES, "hall-switch/LATCH3"))["package.nhl"]
        for line in ("operate-least number 0.3", "release-least number -0.1", "operate-most number 2.4", "release-most number -2.2", "either number 0"):
            self.assertIn("param " + line, text)
        self.assertNotIn("stimulus begins", text)
        files = written(os.path.join(EXAMPLES, "hall-switch/POLE2"))
        self.assertTrue(files["pole2.csv"].splitlines()[2].endswith("8,5,5,13,2,8"), files["pole2.csv"])
        self.assertIn("stimulus begins", files["package.nhl"])
        for old, new, item in (("all,kind,-,latch", "all,kind,-,-", "kind"), ("axis,-,through", "axis,-,along", "along"), ("-,open-drain,", "-,push-pull,", "open drain"), ("0.4mT,1.8mT", "-,1.8mT", "hysteresis")):
            with self.assertRaisesRegex(Missing, item), Changed("hall-switch/LATCH3", "values.csv", old, new) as home:
                written(home)

    def test_a_row_that_stands_upright_in_the_drawing(self):
        """The body goes with its contacts, and an opening at the edge is not guessed."""
        old = "".join("side-4,%d,%d,0,0.6,1.5,-,1\n" % (i + 1, i) for i in range(4))
        new = "".join("side-4,%d,0,%d,1.5,0.6,-,1\n" % (i + 1, -i) for i in range(4))
        with Changed("connector/SHELL4", "lands.csv", old, new) as home:
            sheet = os.path.join(home, "values.csv")
            with open(sheet, encoding="utf-8") as file:
                table = file.read().replace("all,first,-,left,-,-,1\n", "")
            with open(sheet, "w", encoding="utf-8") as file:
                file.write(table)
            with self.assertRaisesRegex(Missing, "upright"):
                written(home)
            with open(sheet, "w", encoding="utf-8") as file:
                file.write(table.replace("all,facing,-,side", "all,facing,-,top"))
            upright = re.search(r"body ([\d.]+)mm x ([\d.]+)mm", written(home)["package.nhl"]).groups()
        flat = re.search(r"body ([\d.]+)mm x ([\d.]+)mm", written(os.path.join(EXAMPLES, "connector/SHELL4"))["package.nhl"]).groups()
        self.assertEqual(upright, flat[::-1])

    def test_the_voltage_of_a_hall_sensor(self):
        """What the document has for its drift widens the rest, and each number has the lines of its own."""
        text = written(os.path.join(EXAMPLES, "hall-linear/SOUTH1"))["package.nhl"]
        for line in ("rest-least voltage 420mV", "rest-most voltage 580mV", "low-sense number 25", "highest voltage -200mV", "one-pole number 1", "bare number 1", "warms number 0.001"):
            self.assertIn("param " + line, text)
        self.assertIn("operating 3V..5.5V", text)
        files = written(os.path.join(EXAMPLES, "hall-linear/FIELD2"))
        self.assertEqual([line.split(",")[-3:] for line in files["field2.csv"].splitlines()[1:]], [["-30", "-40", "-20"], ["60", "45", "75"]])
        self.assertNotIn("one-pole", files["package.nhl"])
        with self.assertRaisesRegex(Missing, "supply_gap"), Changed("hall-linear/SOUTH1", "values.csv", "all,supply_gap,3.6V,-,4.5V,-,2\n", "") as home:
            written(home)
        both = "all,rest,2.4V,2.5V,2.6V,vcc=5V,2\nall,rest,1.6V,1.65V,1.7V,vcc=3.3V,2\nall,ratiometric"
        with Changed("hall-linear/SOUTH1", "values.csv", "all,rest_drift,-,0.03V,-,-,2\nall,ratiometric", "all,ratiometric") as home:
            sheet = os.path.join(home, "values.csv")
            with open(sheet, encoding="utf-8") as file:
                table = file.read()
            with open(sheet, "w", encoding="utf-8") as file:
                file.write(table.replace("all,rest,0.45V,0.5V,0.55V,vcc=3V..5.5V,2\nall,ratiometric", both).replace("all,startup_time,-,100us,200us,-,2\n", ""))
            files = written(home)
        for line in ("param low-rest voltage 1.65V", "param rest voltage 2.5V", "param starts time 150us", "is an estimate after other linear Hall sensors"):
            self.assertIn(line, files["package.nhl"])
        self.assertIn("set s111.volts 5.25V", files["test/main.nhl"])

    def test_a_divider_that_chooses_becomes_a_table(self):
        """From the lowest share on, and each voltage at MODE that the page asks for lies closest to its own row."""

        class Waits:
            def need(self, _):
                return 2e-4

        rows = [row for row in step_down.MODES if row["sheet"] == "step-down/TPS56C215"]
        found = [tuple(float(v) for v in line) for line in re.findall(r"\{([\d.]+), (\d+), ([\d.]+)\}", step_down.chooses(Waits(), rows, "VREG5", 4.25))]
        self.assertEqual((len(found), found), (12, sorted(found)))
        for row in rows:
            share = float(row["below"]) / (float(row["below"]) + float(row["above"]))
            nearest = min(found, key=lambda one: abs(one[0] - share))
            self.assertEqual(nearest[1:], (number(row["frequency"]), number(row["limit"])))

    def test_the_metal_below_gets_windows_of_paste(self):
        """Rows that are not alike: the case lies in the middle of the copper, and no window over 2 mm covers the metal."""
        lands = [("1", -2.8, 0.6, 1.4, 0.7), ("2", -2.8, -0.6, 1.4, 0.7), ("3", 3.2, -0.6, 0.6, 0.7), ("4", 3.2, 0.6, 0.6, 0.7), ("EP", 0.9, 0.0, 3.8, 4.5)]

        class Drawn:
            def of(self, _):
                return [dict(zip(("pad", "x", "y", "width", "height", "drill"), [pad] + [str(v) for v in at] + ["-"])) for pad, *at in lands]

            told = staticmethod(Product.told)

            def text(self, _):
                return None

        pads = case.turned(Drawn(), ["1", "2", "3", "4", "EP"])
        self.assertAlmostEqual(min(p[1] - p[3] / 2 for p in pads), -max(p[1] + p[3] / 2 for p in pads))
        found = [line for line in case.lines(pads)[0] if line.startswith("pad EP")]
        self.assertEqual((len(found), found[0].endswith("no-paste")), (7, True))
        sizes = [tuple(float(v[:-2]) for v in re.findall(r"[\d.]+mm", line)[:2]) for line in found[1:]]
        self.assertAlmostEqual(sum(w * h for w, h in sizes) / (3.8 * 4.5), case.COVER, places=2)

    def test_an_input_may_go_as_low_as_the_negative_supply(self):
        """A document counts from V-, the package from ground: at -18 V below, -18.5 V harm nothing."""
        with Changed("op-amp/AMP36", "limits.csv", "all,operating", "all,absolute,IN+ A IN- A IN+ B IN- B,-0.5V,-,1\nall,over-supply,IN+ A IN- A IN+ B IN- B,-,0.5V,1\nall,operating") as home:
            text = written(home)["package.nhl"]
        self.assertEqual(text.count("absolute -18.5V.. over-supply 0.5V"), 4)
        # Nor does the simulation find a diode from an output to ground.
        self.assertEqual(len(re.findall(r"pin \d+ OUT[AB] analog absolute -18V\.\. *\n", text)), 2)
        self.assertIn("absolute -0.5V.. over-supply 0.5V", written(os.path.join(EXAMPLES, "op-amp/AMP5"))["package.nhl"])

    def test_a_swing_belongs_to_the_supply_it_was_measured_at(self):
        """100 mV with 10 kohm on the middle of 36 V, where 1.8 mA flow, are 56 ohm; at 5 V they would be 400."""
        text = written(os.path.join(EXAMPLES, "op-amp/AMP36"))["package.nhl"]
        self.assertAlmostEqual(number(re.search(r" ohms (\S+)", text).group(1)), 0.1 / (17.9 / 1e4), delta=0.5)
        with Changed("op-amp/AMP36", "values.csv", "250mV,rl=10kohm", "250mV,rl=10kohm vs=5V") as home:
            text = written(home)["package.nhl"]
        self.assertAlmostEqual(number(re.search(r" ohms (\S+)", text).group(1)), 0.1 / (2.4 / 1e4), delta=5)

    def test_an_input_with_a_clamp_and_no_highest_voltage_has_a_limit(self):
        """Such documents name a current for what stands more than a diode beyond the supply: 5 V at a gate of 3.3 V is not harmless."""
        with Changed("logic/BUF4", "limits.csv", "VCC 1A 2A 3A 4A 1OE 2OE 3OE 4OE,-0.5V,7V", "VCC,-0.5V,7V") as home:
            pins = [line for line in written(home)["package.nhl"].splitlines() if re.match(r" *pin .* input ", line)]
        self.assertEqual(len(pins), 8)
        for line in pins:
            self.assertIn("absolute -0.5V.. over-supply 0.5V", line)

    def test_an_amplifier_may_have_pads_without_a_function(self):
        """One in a case of eight, with several that are named NC."""
        with Changed("op-amp/AMP36", "pins.csv", "all,5,IN+ B,analog\nall,6,IN- B,analog\nall,7,OUT B,analog", "all,5,NC,no-connect\nall,6,NC,no-connect\nall,7,NC,no-connect") as home:
            path = os.path.join(home, "values.csv")
            with open(path, encoding="utf-8") as one:
                values = one.read()
            with open(path, "w", encoding="utf-8") as one:
                one.write(values.replace("all,amplifiers,-,2x", "all,amplifiers,-,1x"))
            text = written(home)["package.nhl"]
        self.assertEqual(re.findall(r"pin (\d+) (NC\d) no-connect", text), [("5", "NC1"), ("6", "NC2"), ("7", "NC3")])
        self.assertIn("one amplifier", text)

    def test_the_slope_of_every_amplifier_is_looked_at(self):
        """Also where the slew rate and the bandwidth have a like share in it."""
        for slew, times in (("10V/us", 1), ("4V/us", 1), ("40V/us", 1)):
            with self.subTest(slew), Changed("op-amp/AMP36", "values.csv", "10V/us", slew) as home:
                self.assertEqual(len(re.findall(r"expect volts O11_1 .* from \S+us to \S+us", written(home)["test/main.nhl"])), times)

    def test_a_drain_of_several_lands_counts_whole(self):
        """The copper of a power case is often drawn as a block with ears: the case lies in the middle of all of it."""
        lands = [("1", -2.8, 0.6, 1.0, 0.7), ("2", -2.8, -0.6, 1.0, 0.7), ("EP", 0.7, 0.0, 4.0, 4.5), ("EP", 3.0, 1.5, 0.6, 0.7), ("EP", -0.5, -2.5, 0.9, 0.5)]

        class Drawn:
            def of(self, _):
                return [dict(zip(("pad", "x", "y", "width", "height", "drill"), [pad] + [str(v) for v in at] + ["-"])) for pad, *at in lands]

            def told(self, text, _):
                return None if text == "-" else text

            def text(self, _):
                return None

        pads = case.turned(Drawn(), ["1", "2", "EP"])
        self.assertAlmostEqual(min(p[1] - p[3] / 2 for p in pads), -max(p[1] + p[3] / 2 for p in pads))

    def test_a_case_with_a_tab_lies_on_its_metal(self):
        """TO-263: the legs reach out of the case on one side, and its back lies where the copper of the tab ends."""

        class Drawn:
            def of(self, _):
                rows = [("1", -7, 2.5, 4, 1), ("3", -7, -2.5, 4, 1), ("4", 3.5, 0, 7, 8)]
                return [dict(zip(("pad", "x", "y", "width", "height", "drill"), [pad] + [str(v) for v in at] + ["-"])) for pad, *at in rows]

            told = staticmethod(Product.told)

            def text(self, _):
                return None

            def size(self, item, _=None):
                return {"tab_length": 7, "body_across": 9, "body_along": 10, "height": 4.5}.get(item)

        pads = case.turned(Drawn(), ["1", "3", "4"])
        self.assertEqual(case.behind(Drawn(), ["1", "3", "4"]) + 4.5, max(p[1] + p[3] / 2 for p in pads))
        found, _ = case.footprint(Drawn(), ["1", "3", "4"], "1")
        self.assertEqual([line.endswith("no-paste") for line in found if line.startswith("pad 4")], [True] + 16 * [False])

    def test_a_pin_has_the_name_that_its_model_knows(self):
        """Documents write an enable that is active low with a bar, `nOE`; the C calls it OE, whatever level it wants."""
        plain = written(os.path.join(EXAMPLES, "logic/BUF4"))["package.nhl"]
        with Changed("logic/BUF4") as home:
            for file in ("pins.csv", "limits.csv", "values.csv"):
                path = os.path.join(home, file)
                with open(path, encoding="utf-8") as one:
                    text = re.sub(r"\b([1-4])OE\b", r"\1nOE", one.read())
                with open(path, "w", encoding="utf-8") as one:
                    one.write(text)
            self.assertEqual(written(home)["package.nhl"], plain)
        p = Product(Sheet(os.path.join(EXAMPLES, "logic/BUF4")), Sheet(os.path.join(EXAMPLES, "logic/BUF4")).numbers[0])
        p.known = ("TXD", "RE", "OUT")
        self.assertEqual([p.named(name) for name in ("TxD", "nRE", "VOUT", "nFAULT")], ["TXD", "RE", "OUT", "nFAULT"])

    def test_what_breaks_down_takes_nothing_while_it_is_saturated(self):
        """The diode for the breakdown lies across the junction of the collector: its share has to be small beside that of the transistor."""
        for volts in ("1.2V", "1.35V"):
            with self.subTest(volts), Changed("bipolar/BIP45", "values.csv", "base_voltage,-,-,1.2V,ic=500mA", "base_voltage,-,%s,-,ic=100mA" % volts) as home:
                text = written(home)["package.nhl"]
                own, breaks = (float(number(re.search(words, text).group(1))) for words in (r" q1 .* is (\S+) bf", r"diode breaks1 .* is (\S+) bv"))
                self.assertLess(breaks, 0.11 * own)

    def test_an_output_without_a_load_says_nothing_about_a_load(self):
        text = written(os.path.join(EXAMPLES, "op-amp/AMP36"))["package.nhl"]
        with Changed("op-amp/AMP36", "values.csv", "all,swing_low", "all,swing_low,-,1mV,2mV,rl=open,3\nall,swing_low") as home:
            self.assertEqual(written(home)["package.nhl"], text)

    def test_a_thermistor_follows_its_table(self):
        """At 60 C, which its table does not have, Steinhart and Hart's equation gives 2.4901 kohm: the table was made by it."""
        a, b, c = 1.1244e-3, 2.3476e-4, 0.8553e-7
        low, high = 1.0, 20.0
        for _ in range(100):
            middle = (low + high) / 2
            low, high = (middle, high) if a + b * middle + c * middle ** 3 < 1 / 333.15 else (low, middle)
        there = math.exp(low)
        low, high = 1.0, 20.0
        for _ in range(100):
            middle = (low + high) / 2
            low, high = (middle, high) if a + b * middle + c * middle ** 3 < 1 / 298.15 else (low, middle)
        rows = list(csv.DictReader(io.StringIO(written(os.path.join(EXAMPLES, "ntc/WARM10K"))["warm10k.csv"])))
        own = ntc.share(60.0, *(float(rows[0][name]) for name in ("beta", "bend", "twist")))
        self.assertAlmostEqual(own / (there / math.exp(low)), 1, delta=0.002)
        # Another material has no part in that table: from its B value alone.
        self.assertEqual([float(rows[1][name]) for name in ("beta", "bend", "twist")], [4050, 0, 0])

    def test_an_optocoupler_has_the_numbers_of_its_document(self):
        text = written(os.path.join(EXAMPLES, "optocoupler/DIM35"))["package.nhl"]
        start, n, rs = (number(re.search(what + r" (\S+)", text).group(1)) for what in (r"diode glows lamp K is", r"diode glows .*? n", "resistor light A lamp ohms"))
        for amps, volts in ((1e-3, 1.1), (10e-3, 1.25)):
            self.assertAlmostEqual(n * 0.02585 * math.log(amps / start) + amps * rs, volts, delta=0.002)
        # Its curve ends at 20 mA: with more light nothing is known, and nothing is added.
        self.assertIn("param share-50ma number 1.1\n", text)
        # Half of the way from 25 C to 75 C.
        self.assertIn("param share-50c number 0.9\n", text)
        # 80 us from 90 to 10 % with 10 kohm are a time constant of 36.4 us, 300 times 12.1 pF.
        text = written(os.path.join(EXAMPLES, "optocoupler/LIGHT80"))["package.nhl"]
        self.assertAlmostEqual(300 * number(re.search(r"cbc (\S+)", text).group(1)) * 1e4 * math.log(9), 80e-6, delta=1e-6)
        # Two ranks have two ranges.
        self.assertIn("ratio 1.95 1.3..2.6", text)
        self.assertIn("3 2..4", text)

    def test_how_much_comes_over_with_other_light_is_not_guessed(self):
        for old, told in (("all,transfer_over_current,-,1.1x,-,if=20mA,4\n", "twice"), ("all,transfer_over_temperature,-,0.8x,-,t=75C,4\n", "warmth"), ("transistor", "darlington")):
            with self.subTest(told), Changed("optocoupler/DIM35", "values.csv", old, "darlington" if told == "darlington" else "") as home:
                with self.assertRaisesRegex(Missing, told):
                    written(home)

    def test_a_coupler_with_a_gate_turns_where_its_document_says(self):
        text = written(os.path.join(EXAMPLES, "optocoupler/GATE8"))["package.nhl"]
        self.assertIn("stimulus threshold 2.5mA 2.5mA..5mA", text)
        # Half of the supply after the mean of 50 and 30 ns, through 1 Mohm.
        self.assertAlmostEqual(number(re.search(r"waits gate GND farads (\S+)", text).group(1)) * 1e6 * math.log(2), 40e-9, delta=0.1e-9)
        # 0.3 V with 10 mA, of which 1 ohm is behind VE.
        self.assertIn("rds 29ohm", text)
        text = written(os.path.join(EXAMPLES, "optocoupler/GATE6"))["package.nhl"]
        self.assertIn("pmos up VO gate VCC vto 1V kp 5 rds 50ohm", text)
        for old, new, told in (("lit,-,low", "lit,-,high", "lit"), ("all,saturation_high,-,0.2V,0.7V,ic=4mA,3\n", "", "saturation_high")):
            with self.subTest(told), Changed("optocoupler/GATE6", "values.csv", old, new) as home:
                with self.assertRaisesRegex(Missing, told):
                    written(home)

    def test_a_diode_with_nothing_but_the_way_to_its_leads_says_so(self):
        with Changed("diode/ONE40", "limits.csv", "all,theta-ja,,-,200C/W,1\n", "") as home:
            with self.assertRaisesRegex(Missing, "theta_jl"):
                written(home)
            with open(os.path.join(home, "values.csv"), "a", encoding="utf-8") as more:
                more.write("all,theta_jl,-,15C/W,-,-,2\n")
            text = written(home)["package.nhl"]
        self.assertIn("theta-jb 15C/W", text)
        self.assertNotIn("theta-ja", text)
        self.assertNotIn("watts", text)
        self.assertIn("with the copper of the board", text)

    def test_a_capacitor_that_nobody_has_gives_way_to_the_next_larger_one(self):
        from package import capacitor_above
        self.assertAlmostEqual(capacitor_above(1e-6), 1e-6)
        self.assertAlmostEqual(capacitor_above(2.7e-6), 4.7e-6)
        self.assertIsNone(capacitor_above(1.0))

    def test_what_a_case_usually_takes_is_an_estimate_where_the_document_is_silent(self):
        from package import THETA, usual_theta
        for case, theta in (("SOT-23-6L", 200.0), ("SOIC-8", 170.0), ("TO-92", None)):
            self.assertEqual(usual_theta(types.SimpleNamespace(case_name=case)), theta)
        self.assertLess(max(THETA.values()), 250)

    def test_a_lamp_of_three_colours_has_a_diode_for_each(self):
        files = written(os.path.join(EXAMPLES, "led/LAMP3"))
        text = files["package.nhl"]
        for line in ("diode red A R ", "diode green A G ", "diode blue A B ", "rating { watts 190mW; volts 5V; amps 20mA; peak-amps 40mA;"):
            self.assertIn(line, text)
        self.assertIn("expect volts R11 -2.412V..-1.7V", files["test/main.nhl"])
        self.assertTrue(files["test/wrong/straight.nhl"].startswith("// C020"))
        for file, old, new, told in (("pins.csv", "3,G", "3,X", "pins"), ("values.csv", "red,colour,-,red", "red,colour,-,green", "its pin says red"), ("limits.csv", "LAMP3-A:red,watts,,-,50mW,1\n", "", "watts of each")):
            with self.subTest(told), Changed("led/LAMP3", file, old, new) as home:
                with self.assertRaisesRegex(Missing, told):
                    written(home)

    def test_a_gate_driver_behind_a_light_keeps_what_its_document_says(self):
        text = written(os.path.join(EXAMPLES, "optocoupler/DRIVE8"))["package.nhl"]
        start, n = (number(re.search(what, text).group(1)) for what in (r"diode keeps tall VO is (\S+)", r"diode keeps tall VO is \S+ n (\S+)"))
        ohms = number(re.search(r"pmos up .* rds (\S+)", text).group(1)) + 1 / (5 * 2.5)
        for amps, volts in ((0.1, 2.0), (1.0, 3.0)):
            self.assertAlmostEqual(n * 0.02585 * math.log(amps / start) + amps * ohms, volts, delta=0.01)
        self.assertIn("supply VCC on 12V off 10V", text)
        with Changed("optocoupler/DRIVE8", "values.csv", "all,saturation_high,-,3V,4V,ic=1A,3\n", "") as home:
            with self.assertRaisesRegex(Missing, "saturation_high"):
                written(home)

    def test_an_isolator_for_a_bus_does_not_hold_itself(self):
        text = written(os.path.join(EXAMPLES, "digital-isolator/BUS2"))["package.nhl"]
        start = number(re.search(r"diode keeps_sda1 SDA1 x_sda1 is (\S+)", text).group(1))
        # 0.7 V in the middle of 1 mA to 4 mA, and with the least of them still above the 0.55 V from which on side 1 is low.
        self.assertAlmostEqual(0.02585 * math.log(2e-3 / start), 0.7, delta=0.002)
        self.assertGreater(0.02585 * math.log(1e-3 / start), 0.55)
        # Half of the swing after the mean of 40 and 60 ns, through 1 Mohm.
        self.assertAlmostEqual(number(re.search(r"waits_sda2 gate_sda2 GND2 farads (\S+)", text).group(1)) * 1e6 * math.log(2), 50e-9, delta=0.1e-9)
        self.assertIn("SDA2 open-drain against GND2 supply VCC2 vih 0.7 vil 0.3 drive 10ohm max 30mA", text)
        # The clock of the other one goes one way.
        both, one = text.split("part Bus1T")
        self.assertIn("nmos down_scl1", both)
        self.assertNotIn("nmos down_scl1", one)
        self.assertIn("nmos down_scl2", one)
        with Changed("digital-isolator/BUS2", "values.csv", "600mV,700mV,800mV", "500mV,560mV,800mV") as home:
            with self.assertRaisesRegex(Missing, "not taken as low"):
                written(home)

    def test_an_isolator_for_signals_stands_on_two_grounds(self):
        text = written(os.path.join(EXAMPLES, "digital-isolator/WAY2"))["package.nhl"]
        self.assertIn("pin 6 VOB output against GND2 supply VDD2 drive 50ohm max 4mA", text)
        self.assertIn("pin 3 VIB input supply VDD1 vih 0.7 vil 0.3 required", text)
        # VIB is held against half of VDD1, and VOB moves between VDD2 and GND2; 0.24 V at 4 mA are 60 ohm, of which 1 ohm is before it.
        self.assertIn("opamp sees_vib at1 far_vib says_vib on2 GND2", text)
        self.assertIn("pmos up_vib VOB gate_vib on2 vto 1V kp 5 rds 59ohm", text)
        for old, new, told in (("all,back,-,1x", "all,back,-,0x", "forward, back"), ("rest_level,-,high", "rest_level,-,low", "not high"), ("pin=VOB,2", "pin=VOX,2", "counts_from of VOB")):
            with self.subTest(told), Changed("digital-isolator/WAY2", "values.csv", old, new) as home:
                with self.assertRaisesRegex(Missing, told):
                    written(home)

    def test_a_line_driver_leaves_what_its_document_says(self):
        text = written(os.path.join(EXAMPLES, "rs232/LINE1"))["package.nhl"]
        inside = number(re.search(r"opamp send1 .* ohms (\S+)", text).group(1))
        self.assertAlmostEqual(5.5 * 3000 / (3000 + inside), 5.4, delta=0.01)
        # A third of the capacitor would leave less than three quarters after 100 us.
        self.assertAlmostEqual(number(re.search(r"pull1 C1N GND ohms (\S+)", text).group(1)), 1e4, delta=1)
        self.assertIn("param sleeps current 1uA", text)
        with Changed("rs232/LINE1", "pins.csv", "all,12,FORCEON,input", "all,12,NC,no-connect") as home:
            with self.assertRaisesRegex(Missing, "it knows nEN, FORCEON"):
                written(home)

    def test_a_wire_of_lin_has_its_levels_from_the_battery(self):
        text = written(os.path.join(EXAMPLES, "lin/WIRE1"))["package.nhl"]
        # Half of the 1.2 V that 5.8 V behind 500 ohm may leave.
        self.assertAlmostEqual(number(re.search(r"LIN open-drain supply VSUP vih 0.6 vil 0.4 drive (\S+)", text).group(1)), 1.2 / (5.8 / 500) / 2, delta=0.1)
        self.assertIn("param remote time 90us", text)
        self.assertIn("param waits number 0", text)
        with Changed("lin/WIRE1", "values.csv", "all,start_mode,-,sleep,-,-,4\n", "") as home:
            with self.assertRaisesRegex(Missing, "start_mode"):
                written(home)

    def test_a_fan_takes_the_most_until_it_turns(self):
        files = written(os.path.join(EXAMPLES, "fan/BLOW30"))
        self.assertIn("param amps current 80mA\n    param amps_most current 100mA", files["package.nhl"])
        self.assertIn("supply PLUS on 4.95V off 4V", files["package.nhl"])
        # At half of its voltage a quarter of the current, and 100 Hz from two pulses in a turn.
        self.assertIn("expect current p1 19.4mA..20.6mA from 7.5s to 8s", files["test/main.nhl"])
        self.assertIn("expect frequency T1 98Hz..102Hz from 7.5s to 8s", files["test/main.nhl"])
        with Changed("fan/BLOW30", "values.csv", "all,tach_pulses,-,2x,-,-,1\n", "") as home:
            with self.assertRaisesRegex(Missing, "tach_pulses"):
                written(home)

    def test_a_relay_has_the_volts_of_its_coil(self):
        """Its document has them as shares of the nominal voltage."""
        rows = list(csv.DictReader(io.StringIO(written(os.path.join(EXAMPLES, "relay/CLICK10"))["click10.csv"])))
        self.assertEqual([(row["pull-in"], row["drop-out"], row["coil-most"]) for row in rows], [("3.75V", "500mV", "6.5V"), ("18V", "2.4V", "31.2V")])
        text = written(os.path.join(EXAMPLES, "relay/PAIR2"))["package.nhl"]
        self.assertIn("switch nc2 COM2 NC2 ron 75mohm roff 1Gohm closed 1 arc 30V", text)
        self.assertIn("pin 5 EMPTY5 no-connect", text)
        # Pad 1 at 0, 0 lies 7.1 mm left of the middle of the pads, and the case ends 1.5 mm left of it.
        self.assertIn("taken for the middle", written(os.path.join(EXAMPLES, "relay/CLICK10"))["package.nhl"])
        with Changed("relay/CLICK10", "values.csv", "all,latching", "all,case_x,-,8mm,-,-,2\nall,case_y,-,0mm,-,-,2\nall,latching") as home:
            text = written(home)["package.nhl"]
            self.assertIn("body 19mm x 15.5mm x 15.5mm at 0.9mm 0mm 0mm", text)
            self.assertNotIn("taken for the middle", text)
        # Counted along the drawing instead of along lands.csv: the case would stand beside its own pins.
        for name, x, y in (("CLICK10", 0, 9), ("PAIR2", 5.08, 4.78)):
            with self.subTest(name), Changed("relay/" + name, "values.csv", "all,latching", "all,case_x,-,%smm,-,-,2\nall,case_y,-,%smm,-,-,2\nall,latching" % (x, y)) as home:
                with self.assertRaisesRegex(Missing, "beside its pads"):
                    written(home)
        with Changed("relay/PAIR2", "values.csv", "latching,-,no", "latching,-,yes") as home:
            with self.assertRaisesRegex(Missing, "stays"):
                written(home)

    def test_a_dropout_without_a_load_says_nothing(self):
        """REF31, SBVS046E, page 6, has it at 0 mA alone."""
        with Changed("reference/SER25", "values.csv", "all,dropout,-,60mV,120mV,iout=10mA,2\n", "all,dropout,-,60mV,120mV,iout=0mA,2\n") as home:
            with self.assertRaisesRegex(Missing, "dropout with its current"):
                written(home)

    def test_a_comparator_says_how_it_ends(self):
        two = written(os.path.join(EXAMPLES, "comparator/CMP2"))["package.nhl"]
        # The longer edge: 1.4 us with 5 mV, and 160 mV at 4 mA.
        for text in ("pin 1 OUTA open-drain drive 40ohm", "param slow time 1.4us", "param fast time 300ns", "param quiet current 600uA", "param headroom voltage 1.5V", "param inside voltage 0V"):
            self.assertIn(text, two)
        one = written(os.path.join(EXAMPLES, "comparator/CMP1"))["package.nhl"]
        for text in ("pin 1 OUT1 output drive 37.5ohm", "param inside voltage 6mV", "param headroom voltage -200mV"):
            self.assertIn(text, one)
        with Changed("comparator/CMP2", "values.csv", "isink=4mA", "isink=?") as home, self.assertRaises(Open):
            written(home)
        with Changed("comparator/CMP2", "values.csv", "supply_current_of,-,all", "supply_current_of,-,one") as home:
            self.assertIn("param quiet current 1.2mA", written(home)["package.nhl"])

    def test_a_button_knows_which_of_its_legs_are_one(self):
        text = written(os.path.join(EXAMPLES, "switch/KEY4"))["package.nhl"]
        for line in ("pin 1 2 A passive", "pin 3 4 B passive", "stimulus bounce 5ms 0ms..10ms", "body 3.2mm x 4.2mm x 2.5mm"):
            self.assertIn(line, text)
        with Changed("switch/KEY4", "values.csv", "1-2/3-4", "1-4/2-3") as home:
            self.assertIn("pin 1 4 A passive", written(home)["package.nhl"])
        for old, new, why in (("joined,-,1-2/3-4", "joined,-,-", Missing), ("closes,-,1-3", "closes,-,?", Open), ("kind,-,button", "kind,-,slide", Missing), ("momentary,-,yes", "momentary,-,no", Missing)):
            with self.subTest(old), Changed("switch/KEY4", "values.csv", old, new) as home, self.assertRaises(why):
                written(home)
        with Changed("switch/KEY4", "values.csv", "all,force", "all,cycles,-,200000x,-,-,1\nall,force") as home:
            self.assertIn("param presses number 200000", written(home)["package.nhl"])
        with Changed("switch/KEY4", "values.csv", "force,-,1.6N", "force,-,160gf") as home:
            self.assertIn("push button, 1.57 N", written(home)["package.nhl"])

    def test_contacts_change_over(self):
        text = written(os.path.join(EXAMPLES, "switch/SLIDE2"))
        for line in ("pin 2 COM_A passive", "pin 4 ONE_B passive", "switch three COM_A THREE_A ron 50mohm roff 100Mohm closed 1", "switch one_b COM_B ONE_B", "body 10mm x 4mm x 6mm leads 3.2mm",
                     # Its lever is 2 mm wide and goes 3 mm.
                     "opening plug 6mm x 2.8mm at 0mm 0mm 6mm"):
            self.assertIn(line, text["package.nhl"])
        with Changed("switch/SLIDE2", "values.csv", "1-2/2-3/4-5/5-6", "2-3/1-2/5-6/4-5") as home:
            self.assertIn("pin 1 THREE_A passive", written(home)["package.nhl"])
        for old, new, why in (("1-2/2-3/4-5/5-6", "?", Open), ("1-2/2-3/4-5/5-6", "1-2/2-3/4-5", Missing), ("positions,-,2x", "positions,-,3x", Missing), ("momentary,-,no", "momentary,-,yes", Missing)):
            with self.subTest(new), Changed("switch/SLIDE2", "values.csv", old, new) as home, self.assertRaises(why):
                written(home)
        text = written(os.path.join(EXAMPLES, "switch/EDGE3"))
        for line in ("pin 2 NO passive", "switch one COM NO", "switch three COM NC ron 60mohm roff 100Mohm closed 1", "stimulus pressed 0 0..1", "stimulus bounce 4ms 0ms..8ms"):
            self.assertIn(line, text["package.nhl"])
        with Changed("switch/EDGE3", "values.csv", "1-3/1-2", "1-2/1-3") as home, self.assertRaises(Missing):
            written(home)

    def test_a_knob_has_a_pulse_for_each_detent(self):
        text = written(os.path.join(EXAMPLES, "switch/KNOB20"))
        for line in ("pin 1 D passive", "pin M1 M2 FRAME passive", "param detents number 20", "stimulus chatter 3ms", "drill 1.9mm x 3.9mm", "body 12mm x 13mm x 6mm at 0mm 0.25mm 0mm leads 3.5mm"):
            self.assertIn(line, text["package.nhl"])
        # The body of 6 mm, and a shaft of 15 mm on it; where two lengths are sold, each has its own opening.
        self.assertIn("    opening shaft 7.5mm x 7.5mm at 0mm 0.25mm 21mm", text["package.nhl"].splitlines())
        row = "all,number,KNOB20-T,KN-7,-20C..70C,-,%s,1"
        with Changed("switch/KNOB20", "source.csv", row % "-", "\n".join((row % "shaft=15mm", row.replace("20-T", "20-U") % "shaft=20mm"))) as home:
            two = written(home)
        tips = [line.split()[-1] for line in two["package.nhl"].splitlines() if line.startswith("        opening shaft")]
        self.assertEqual(tips, ["21mm", "26mm"])
        self.assertIn("KN-7-20mm", two["knob20.csv"])
        with Changed("switch/KNOB20", "values.csv", "shaft,-,15mm", "shaft,-,-") as home, self.assertRaises(Missing):
            written(home)
        # A detent takes 50 ms: A closes after an eighth of it.
        self.assertIn("expect volts Ak11 ..54uV from 19.35ms to 41.15ms", text["test/main.nhl"])
        with Changed("switch/KNOB20", "values.csv", "detents,-,20x", "detents,-,40x") as home, self.assertRaises(Missing):
            written(home)

    def test_a_protector_opens_where_its_table_says(self):
        text = written(os.path.join(EXAMPLES, "cell-protector/GUARD2"))
        for line in ("param full voltage 4.3V", "param full-over voltage 4.1V", "param full-spread voltage 30mV", "param empty-late time 60ms", "param charging voltage 90mV", "param asleep current 100nA",
                     # 30 V below two cells of 4.33 V.
                     "absolute -21.34V..", "pin 4 VC analog required"):
            self.assertIn(line, text["package.nhl"])
        # 100 mV at twice 17.3 mohm are 2.9 A: seven tenths of that pass, and 1.4 times the limit does not.
        for line in ("set l111.amps 2.02A", "set l111.amps 4.04A", "at 5ms set a112.volts 4.33V"):
            self.assertIn(line, text["test/main.nhl"])
        with Changed("cell-protector/GUARD2", "values.csv", "all,charge_trip,-,90mV", "all,charge_trip,-,-") as home:
            self.assertIn("names no limit for the current of a charger", written(home)["package.nhl"])
        for file, old, new in (("values.csv", "switch,-,outside", "switch,-,inside"), ("values.csv", "cells,-,2x", "cells,-,1x"), ("values.csv", "pin=OC,1", "pin=OD,1"), ("values.csv", "full_release,4.05V,4.1V,4.15V", "full_release,-,-,-")):
            with self.subTest(new), Changed("cell-protector/GUARD2", file, old, new) as home, self.assertRaises(Missing):
                written(home)

    def test_one_gate_has_an_enable_or_two_outputs(self):
        with Changed("gate-driver/ONELOW", "pins.csv", "all,4,IN-,input", "all,4,EN,input") as home:
            text = written(home)
            self.assertIn("OUT is high while INP is high and EN is high or open", text["package.nhl"])
            # INP moves while EN lets it through, and the other way round.
            self.assertIn("u111.EN -- V5", text["test/main.nhl"])
            self.assertIn("p112.HI -- u112.EN", text["test/main.nhl"])
        with Changed("gate-driver/ONELOW", "pins.csv", "all,5,OUT,passive", "all,5,OUTH,passive\nall,6,OUTL,passive") as home, open(os.path.join(home, "case.csv"), "r+", encoding="utf-8") as one:
            six = one.read().replace("pads,-,5,", "pads,-,6,")
            one.seek(0)
            one.write(six)
            one.truncate()
            one.flush()
            text = written(home)
            self.assertIn("switch down OUTL GND", text["package.nhl"])
            self.assertIn("u111.OUTH -- u111.OUTL", text["test/main.nhl"])
        with Changed("gate-driver/ONELOW", "pins.csv", "all,4,IN-,input", "all,4,XX,input") as home, self.assertRaises(Missing):
            written(home)

    def test_two_resistors_set_an_output(self):
        text = written(os.path.join(EXAMPLES, "linear-regulator/SET1"))
        for line in ("param reference voltage 1.2V", "param quiet current 50uA", "param rest current 1uA", "sense follow WANTED FB HELD MADE IN GND", "switch discharge OUT GND ron 200ohm", "pin 4 FB analog absolute -0.3V..5V required",
                     "1 ms is an estimate", "SET1T, 1.2 V to 12 V, 300 mA"):
            self.assertIn(line, text["package.nhl"])
        # 18 kohm over 10 kohm: 1.2 V times 2.8, 2 % either way, and what the two take beside the chip.
        for line in ("a_u11: Res(18kohm) -- u11.FB -- b_u11: Res(10kohm) -- GND", "OUT_U11 3.2928V..3.4272V", "expect current s_u11 165uA..175uA"):
            self.assertIn(line, text["test/main.nhl"])
        for file, old, new in (("pins.csv", "all,4,FB,analog", "all,4,SET,analog"), ("values.csv", "adjust_range,1.2V,-,12V", "adjust_range,-,-,-"), ("pins.csv", "all,3,EN,input", "all,3,STBY,input")):
            with self.subTest(new), Changed("linear-regulator/SET1", file, old, new) as home, self.assertRaises(Missing):
                written(home)
        with Changed("linear-regulator/SET1", "values.csv", "all,enable_active", "all,startup_time,-,200us,-,-,2\nall,enable_active") as home:
            self.assertIn("param rise time 200us", written(home)["package.nhl"])

    def test_a_switch_chooses_what_its_truth_table_says(self):
        text = written(os.path.join(EXAMPLES, "analog-switch/WAY4"))["package.nhl"]
        for line in ("switch x0 S1 D ron 10ohm", "switch x3 S4 D ron 10ohm", "param enable number 1", "param ron_1 resistance 60ohm", "param on time 40ns"):
            self.assertIn(line, text)
        text = written(os.path.join(EXAMPLES, "analog-switch/TWIN2"))["package.nhl"]
        for line in ("switch x1 D2P DP ron", "switch y1 D2N DN ron", "param enable number 0"):
            self.assertIn(line, text)
        # Normally closed and normally open are names that say it, others are not.
        self.assertIn("switch y0 NC2 COM2 ron", written(os.path.join(EXAMPLES, "analog-switch/PAIR2"))["package.nhl"])
        # Three with an address each: the bench has every one of them at both of its pins.
        text = written(os.path.join(EXAMPLES, "analog-switch/TRIO2"))
        for line in ("switch x1 X1 X ron", "switch y0 Y0 Y ron", "switch z1 Z1 Z ron", "pin 6 INH input", "param enable number 0"):
            self.assertIn(line, text["package.nhl"])
        self.assertIn("    at 4ms set cC_11.volts 2.14V\n", text["test/main.nhl"])
        with Changed("analog-switch/TRIO2", "pins.csv", "all,9,C,input", "all,9,S,input") as home, self.assertRaises(Missing):
            written(home)
        with Changed("analog-switch/WAY4", "values.csv", "S1/S2/S3/S4", "S4/S3/S2/S1") as home:
            self.assertIn("switch x0 S4 D ron", written(home)["package.nhl"])
        # A lower supply beside a ground keeps its name, and nothing is above the supply of the bench before that has come up.
        with Changed("analog-switch/WAY4", "pins.csv", "all,8,S4,analog", "all,8,VSS,power-in") as home, open(os.path.join(home, "values.csv"), "r+", encoding="utf-8") as one:
            three = one.read().replace("S1/S2/S3/S4", "S1/S2/S3/-")
            one.seek(0)
            one.write(three)
            one.truncate()
            one.flush()
            text = written(home)
            self.assertIn("pin 8 VSS ground", text["package.nhl"])
            self.assertIn("u11.VSS -- GND", text["test/main.nhl"])
        self.assertIn("    set cA0_11.volts 0V\n", written(os.path.join(EXAMPLES, "analog-switch/WAY4"))["test/main.nhl"])
        # One time for both ways of a new address: the old one opens before it by what the document promises between the two.
        with Changed("analog-switch/WAY4", "values.csv", "all,off_time,-,10ns,25ns,vcc=4.5V..5.5V,2", "all,off_time,-,-,-,-,-\nall,break_time,4ns,9ns,-,-,5") as home:
            text = written(home)["package.nhl"]
            self.assertIn("param off time 36ns", text)
            self.assertIn("one time from address to address", text)
        for name, old, new in (("WAY4", "chooses,-,S1/S2/S3/S4", "chooses,-,-"), ("WAY4", "S1/S2/S3/S4", "S1/S2/S3"), ("WAY4", "S1/S2/S3/S4", "S1/S2/S3/S3"), ("TWIN2", "enable_active,-,low", "enable_active,-,-")):
            with self.subTest(new), Changed("analog-switch/" + name, "values.csv", old, new) as home, self.assertRaises(Missing):
                written(home)

    def test_a_level_shifter_is_asked_for_its_direction(self):
        text = written(os.path.join(EXAMPLES, "level-shifter/SHIFT2"))["package.nhl"]
        # 0.55 V at 32 mA.
        for word in ("pin 2 A1 bidir supply VCCA vih 0.65 vil 0.35", "drive 17.2ohm", "logic/translator/transceiver.c", "param delay_4 time 4ns"):
            self.assertIn(word, text)
        with Changed("level-shifter/AUTO2", "limits.csv", "what,pin,low,high,page\n", "what,pin,low,high,page\nall,max,A1,-,20uA,1\n") as home:
            # Whoever drives a line takes more than what its hold bears.
            weak = written(home)["package.nhl"]
            self.assertIn("no more than 20 uA is taken from an output", weak)
            self.assertNotIn("max 20uA", weak)
        text = written(os.path.join(EXAMPLES, "level-shifter/AUTO2"))["package.nhl"]
        for word in ("pull 4kohm", "logic/translator/weak_buffer.c", "param delay time 4ns", "param quiet current 5uA"):
            self.assertIn(word, text)
        for name, old, new in (("SHIFT2", "direction_high,-,a-to-b", "direction_high,-,-"), ("SHIFT2", "direction_high,-,a-to-b", "direction_high,-,b-to-a"), ("AUTO2", "enable_active,-,high", "enable_active,-,low"),
                               ("AUTO2", "drives,-,weak", "drives,-,pass"), ("AUTO2", "lines,-,2x", "lines,-,4x")):
            with self.subTest(new), Changed("level-shifter/" + name, "values.csv", old, new) as home, self.assertRaises(Missing):
                written(home)

    def test_wide_leads_without_lands_need_a_narrower_clearance(self):
        # Leads of 0.22 mm to 0.38 mm on a pitch of 0.65 mm: the copper that the language makes of them is 0.5 mm wide.
        self.assertIn("rules { clearance 0.1495mm }", written(os.path.join(EXAMPLES, "level-shifter/SHIFT2"))["test/main.nhl"])

    def test_a_cell_keeps_what_its_table_says(self):
        text = written(os.path.join(EXAMPLES, "cell/ROUND1"))["package.nhl"]
        # 0.2 C are 0.56 A, which lose 14 mV in 25 mohm; 2.8 Ah are 10080 C.
        for word in ("v80 3.964V v100 4.194V ohms 25mohm coulombs 10080", "param charge_amps current 4A", "charge-ambient 0C..45C", 'supplier "Example Shop"', "body 65.2mm x 18.5mm x 18.5mm"):
            self.assertIn(word, text)
        self.assertNotIn("footprint", text)
        text = written(os.path.join(EXAMPLES, "cell/ROUND2"))
        self.assertIn("param charge_amps current 0A", text["package.nhl"])
        self.assertIn("test/wrong/charged.nhl", text)
        for old, new in (("dc_ohms,-,25mohm", "dc_ohms,-,-"), ("used=40%", "used=41%"), ("protection,-,no", "protection,-,yes"), ("3.75V", "3.45V"), ("charge_ambient,0C", "charge_ambient,-")):
            with self.subTest(new), Changed("cell/ROUND1", "values.csv", old, new) as home, self.assertRaises(Missing):
                written(home)
        with self.assertRaisesRegex(Missing, "who sells"):
            parts.package(os.path.join(EXAMPLES, "cell/ROUND1"), [])

    def test_what_a_catalog_has_in_common_is_a_column_too(self):
        """A parameter with a value beside a catalog is refused: E023."""
        rows = [{"number": number} for number in ("KEY4-160", "KEY4-260")]
        with Changed("switch/KEY4", "values.csv", "all,force", "all,cycles,-,200000x,-,-,1\nall,force") as home:
            text = parts.package(home, rows)[1]
        self.assertIn("mpn,newtons,presses\nKEY4-160,1.6,200000\nKEY4-260,2.6,200000", text["key4.csv"])
        self.assertIn("param presses number\n", text["package.nhl"])

    def test_a_step_up_with_its_network_outside(self):
        home = os.path.join(EXAMPLES, "step-up/UP24")
        files = written(home)
        # 300 kHz with 320 kohm and 1.2 MHz with 80: 2.5 us more for 240 kohm. The ramp of 40 kV/s is for 80 kohm, a quarter is left at 320.
        for word in ("set_ohms resistance 320kohm", "set_delay time 0s", "set_slope number 1.042e-11", "ramp_set number 10000\n", "ramp_fixed number 80000", "comp_amps number 20",
                     "slow current 6uA", "slow_clamps number 1", "feedback voltage 600mV", 'behavior "model/step-up-comp/diode.c"'):
            self.assertIn(word, files["package.nhl"])
        self.assertIn("BenchOhms(320kohm)", files["test/main.nhl"])
        with Changed("step-up/UP24", "values.csv", "all,ramp_fixed,", "all,network_ohms,-,1kohm,-,-,2\nall,network_farads,-,33nF,-,-,2\nall,network_volts,-,24V,-,-,2\nall,ramp_fixed,") as home:
            test = written(home)["test/main.nhl"]
        for word in ("BenchOhms(1kohm)", "BenchFarads(33nF)", "net O11 24V"):
            self.assertIn(word, test)
        for old, new in (("all,power_gm,-,20A/V", "all,power_gm,-,-"), ("all,frequency,-,1.2MHz,-,rt=80kohm,2\n", ""), ("all,frequency_range,200kHz,-,2MHz,-,2\n", ""), ("all,softstart_current,-,6uA", "all,softstart_current,-,-")):
            with self.subTest(old), Changed("step-up/UP24", "values.csv", old, new) as home, self.assertRaises(Missing):
                written(home)

    def test_a_step_up_without_a_clock(self):
        with Changed("step-up/UP5", "values.csv", "all,frequency,-,1MHz,-,rt=-,2", "all,ripple_current,-,500mA,-,-,2") as home:
            files = written(home)
        # Half of the output at the input is where it is quickest: 5 V / 4 / (1 uH x 0.5 A).
        self.assertIn("net O11 5V", files["test/main.nhl"])
        self.assertIn("hertz frequency 2.5MHz", files["package.nhl"])
        self.assertIn("It has no clock: it keeps the ripple of its coil at 500 mA", files["package.nhl"])
        with Changed("step-up/UP5", "values.csv", "all,enable_active,", "all,enable_dims,-,yes,-,-,2\nall,enable_active,") as home:
            self.assertIn("Left out: that pulses at its enable lower the voltage at FB", written(home)["package.nhl"])
        with Changed("step-up/UP5", "values.csv", "all,frequency,-,1MHz,-,rt=-,2\n", "") as home, self.assertRaises(Missing):
            written(home)

    def test_a_pin_by_another_name_is_told(self):
        name = next(one for one in sorted(os.listdir(os.path.join(EXAMPLES, "step-up"))))
        with open(os.path.join(EXAMPLES, "step-up", name, "pins.csv"), encoding="utf-8") as one:
            self.assertIn(",EN,", one.read())
        with Changed("step-up/" + name) as home:
            for file in ("pins.csv", "limits.csv", "values.csv"):
                path = os.path.join(home, file)
                with open(path, encoding="utf-8") as one:
                    text = re.sub(r"(?<=[, =])EN(?=[, \n])", "nSHDN", one.read())
                with open(path, "w", encoding="utf-8") as one:
                    one.write(text)
            text = written(home)["package.nhl"]
        self.assertIn("EN input", text)
        self.assertIn('assumes "EN is what the document calls nSHDN."', text)

    def test_an_oscillator_with_and_without_its_enable(self):
        text = written(os.path.join(EXAMPLES, "oscillator/CLOCK25"))["package.nhl"]
        # 3 ns with 15 pF: 90.9 ohm. 50 and 5 millionths. Open, it runs, so something holds it up.
        for word in ("drive 90.9ohm", "param hertz frequency 25MHz", "param starts time 3ms", "stimulus off 0 -55..55", "param enable number 1", "resistor hold VCC OE", "OE is what the document calls Standby."):
            self.assertIn(word, text)
        text = written(os.path.join(EXAMPLES, "oscillator/TICK32"))["package.nhl"]
        self.assertIn("param hertz frequency 32.768kHz", text)
        self.assertNotIn("param enable", text)
        for old, new, why in (("waveform,-,cmos", "waveform,-,lvds", Missing), ("cl=15pF", "cl=?", Open), ("stability,-50ppm,-,50ppm", "stability,-,-,-", Missing), ("startup_time,-,1.5ms,3ms", "startup_time,-,1.5ms,?", Open)):
            with self.subTest(new), Changed("oscillator/CLOCK25", "values.csv", old, new) as home, self.assertRaises(why):
                written(home)

    def test_a_switch_whose_gate_has_a_supply_of_its_own(self):
        files = written(os.path.join(EXAMPLES, "load-switch/BIAS6"))
        # 50 uA, less the half of 2 uA at the most that it takes while it is off; its current is judged at the supply of the model.
        for word in ("VIN power-in operating 0.8V..5.5V", "VBIAS power-in draws 75uA operating 2.5V..5.5V", "GND RUN volts 6.6V", "en_volts 2.38V", "supply VIN on 0.5V", "ldo own VBIAS RUN"):
            self.assertIn(word, files["package.nhl"])
        self.assertIn("set q11.volts 0V", files["test/main.nhl"])
        with Changed("load-switch/BIAS6", "limits.csv", "VBIAS,2.5V,5.5V", "VBIAS,-,5.5V") as home, self.assertRaises(Missing):
            written(home)

    def test_two_banks_of_buffers_let_go_one_after_the_other(self):
        files = written(os.path.join(EXAMPLES, "logic/BANK8"))
        for word in ("2Y4 output", "off-while 2OE high", "off-while 1OE high", '"model/gate-banks/banks.c"'):
            self.assertIn(word, files["package.nhl"])
        # While 1OE is off and 2OE is not, the first bank is pulled up and the second still drives.
        self.assertIn("expect volts Y11_4 4.9V..5.05V from 4.1ms to 4.9ms", files["test/main.nhl"])
        self.assertIn("expect volts Y11_5 0V..", files["test/main.nhl"])
        with Changed("logic/BANK8", "pins.csv", "2Y4,", "2Y5,") as home, self.assertRaises(Missing):
            written(home)

    def test_a_transceiver_with_one_supply(self):
        files = written(os.path.join(EXAMPLES, "logic/SWAP8"))
        # 20 uA, and 1.5 mA for each of ten inputs that is high but not as high as the supply.
        for word in ("VCC power-in draws 15mA", "A8 bidir supply VCC", "transceiver.c", "param volts_1 voltage 4.5V", "param volts_4 voltage 5V"):
            self.assertIn(word, files["package.nhl"])
        with Changed("logic/SWAP8", "values.csv", "a-to-b", "b-to-a") as home, self.assertRaises(Missing):
            written(home)
        with Changed("logic/SWAP8", "values.csv", "direction_high,-,a-to-b", "direction_low,-,a-to-b") as home, self.assertRaises(Missing):
            written(home)

    def test_gates_whose_pins_are_letters(self):
        files = written(os.path.join(EXAMPLES, "logic/OLD2"))
        # The weaker of 0.4 V at 0.4 mA and 1.5 V at 2 mA: 1 kohm, not 750 ohm.
        for word in ("pin 1 1A input", "pin 3 1Y output", "pin 4 2Y output", "pin 8 3A input", "pin 11 4Y output", "pin 14 VCC", "drive 1kohm", "J for 1Y"):
            self.assertIn(word, files["package.nhl"])
        with Changed("logic/OLD2", "pins.csv", ",M,", ",Q1,") as home, self.assertRaises(Missing):
            written(home)

    def test_a_cell_that_one_person_read(self):
        rows = [{"part": "all", "item": "output_low", "least": "-", "typical": "-", "most": "-", "condition": "vcc=5V isink=-", "page": "8"}]
        fill(rows, {"at": "+ item=output_low condition=vcc=5V|isink=1mA", "is": "most=0.4V", "page": "3"})
        self.assertEqual((rows[1]["condition"], rows[1]["most"], rows[1]["page"], rows[0]["most"]), ("vcc=5V isink=1mA", "0.4V", "3", "-"))

    def test_prices_lie_beside_the_packages(self):
        """A new price changes the table and no package; of rows that can stand for each other the cheapest comes first."""
        home = os.path.join(EXAMPLES, "bipolar/BIP45")
        sold = [{"number": "BIP45-16", "lcsc": "C2", "usd": "1:0.2 10:0.1", "as_of": "2026-12-26"}, {"number": "BIP45-25", "lcsc": "C1", "usd": "1:0.3", "as_of": "2026-12-27"}]
        _, files, _, rows = parts.package(home, sold)
        self.assertEqual([row["usd"] for row in rows], ["1:0.2 10:0.1", "1:0.3"])
        self.assertFalse([name for name, text in files.items() if "2026-12-2" in text or "0.3" in text and "usd" in text])
        later = parts.package(home, [dict(row, usd="1:7") for row in sold])
        self.assertEqual(later[1], files)
        with tempfile.TemporaryDirectory() as place:
            path = os.path.join(place, "prices.csv")
            parts.keep_prices(rows, path)
            parts.keep_prices([dict(later[3][0], maker="A, Ltd."), dict(later[3][1], as_of="2026-12-01")], path)
            with open(path, encoding="utf-8") as file:
                lines = file.read().splitlines()
        self.assertEqual([line.split(",")[0] for line in lines[1:]], ["lcsc", "C1", "C2"])
        self.assertIn(',"A, Ltd.",BIP45-16,2026-12-26,1:7,', lines[3])
        self.assertIn(",2026-12-27,1:0.3,", lines[2])
        part = lambda number: types.SimpleNamespace(product=types.SimpleNamespace(number=number, sheet=types.SimpleNamespace(about={"maker": "M"})))
        shop = [{"number": n, "usd": "1:%s" % usd} for n, usd in (("a", 3), ("b", 2), ("c", 1))]
        order = lambda kind: cheapest_first([part(n) for n in "abcd"], {"volts": ["1V", "2V", "1V", "1V"]}, [("volts", kind)], shop)
        self.assertEqual((order("voltage"), order("voltage at-least")), ([2, 1, 0, 3], [2, 1, 0, 3]))
        self.assertEqual(cheapest_first([part(n) for n in "ab"], {"volts": ["1V", "2V"]}, [("volts", "voltage")], shop), [0, 1])

    def test_an_order_number_is_written_as_its_maker_writes_it(self):
        """The tables have `_` for a blank, and some numbers have a real one: the shop's list says which it is."""
        with Changed("switch/KEY4", "source.csv", "KEY4-160", "KEY4_160_LFS") as home:
            row = {"number": "KEY4_160_LFS", "mpn": "KEY4 160 LFS", "lcsc": "C1", "usd": "1:0.1", "as_of": "2026-12-27"}
            text = parts.package(home, [row])[1]["package.nhl"]
            self.assertIn('mpn "KEY4 160 LFS"; lcsc "C1"', text)
            self.assertIn('brief "KEY4 160 LFS, push', text)
            self.assertNotIn("_160", text)
            self.assertIn('mpn "KEY4_160_LFS"', parts.package(home, [dict(row, mpn="")])[1]["package.nhl"])

    def test_a_varistor_goes_through_the_points_of_its_curve(self):
        """Each of its branches with both of its diodes, against the numbers of the drawing."""
        text = written(os.path.join(EXAMPLES, "varistor/DISC26"))["package.nhl"].split("\npart ")[1]
        parts = [(number(bv), number(ohms)) for bv, ohms in re.findall(r"diode up\d m\d A .*? bv (\S+) rbv (\S+)", text)]
        self.assertEqual(len(parts), 3)
        for amps, volts in ((1, 65), (10, 94), (100, 175)):
            low, high = 0.0, 400.0
            for _ in range(60):
                middle = (low + high) / 2
                # The other diode of the branch conducts forwards with 0.5 V to 0.9 V.
                flows = sum(max(middle - bv - 0.75, 0) / ohms for bv, ohms in parts)
                low, high = (middle, high) if flows < amps else (low, middle)
            self.assertAlmostEqual(low / volts, 1, delta=0.01)

    def test_a_thermometer_without_a_table_follows_its_slope(self):
        text = written(os.path.join(EXAMPLES, "temperature-sensor/FALLS"))["falls.csv"]
        first, other = csv.DictReader(io.StringIO(text))
        # 1.05 V + 50 x 5.5 mV, and 1.4 V - 120 x 8 mV.
        self.assertEqual((first["v1"], other["v2"]), ("1.325V", "440mV"))
        with Changed("temperature-sensor/FALLS", "source.csv", " at_zero=1.4V", "") as home:
            self.assertIn("at_zero", " ".join(parts.package(home, SHOP)[2]))

    def test_a_thermometer_that_an_input_switches_off(self):
        with Changed("temperature-sensor/WARM10", "pins.csv", "all,3,GND,ground", "all,3,GND,ground\nall,4,nSHUTDOWN,input") as home:
            with self.assertRaisesRegex(Missing, "levels of nSHUTDOWN"):
                written(home)
            with open(os.path.join(home, "values.csv"), "a", encoding="utf-8") as table:
                table.write("all,enable_high,1.8V,-,-,-,3\nall,enable_low,-,-,0.4V,-,3\nall,shutdown_current,-,-,0.5uA,-,3\n")
            files = written(home)
        self.assertIn("nSHUTDOWN input supply VDD vih 1.8V vil 400mV required", files["package.nhl"])
        self.assertIn("switch joins INNER OUT", files["package.nhl"])
        self.assertIn("param rests current 0.5uA", files["package.nhl"])
        self.assertRegex(files["test/main.nhl"], r"set e11.volts 0V\n    expect volts R11 ..5mV")

    def test_a_photorelay_needs_both_ends_of_its_light(self):
        """The document of the second one does not tell when it goes back: that is an estimate, and said to be one."""
        self.assertIn("a twentieth of the one that surely moves it is an estimate", written(os.path.join(EXAMPLES, "photorelay/REST40"))["package.nhl"])
        with Changed("photorelay/GLOW60", "values.csv", "all,light_on,-,1mA,3mA,-,5\n", "") as home:
            with self.assertRaisesRegex(Missing, "light_on"):
                written(home)

    def test_how_long_an_electronic_fuse_bears_its_watts(self):
        """SLVSCE1C, page 22, for the TPS25921 in 85 C: 0.17 s, 60 ms and 1 s. Its curves were not used, those of a larger chip were."""
        for watts, seconds in ((2.72, 0.17), (3.72, 0.06), (1.61, 1.0)):
            self.assertAlmostEqual(math.log(efuse.lasts(120.8, watts, 155 - 85) / seconds), 0, delta=math.log(1.5))
        self.assertIsNone(efuse.lasts(120.8, 0.5, 70))

    def test_an_electronic_fuse_that_does_something_else_is_told(self):
        for old, new, told in (("after_fault,-,retry", "after_fault,-,pin", "hangs on a pin"), ("overload,-,limit", "overload,-,breaker", "breaker"), ("all,slope_gain,-,4.9x,-,-,5\n", "", "slope_gain")):
            with self.subTest(told), Changed("efuse/GUARD18", "values.csv", old, new) as home:
                with self.assertRaisesRegex(Missing, told):
                    written(home)

    def test_another_rate_or_mode_needs_numbers_of_its_own(self):
        """THVD1450 stood in the catalog of THVD1410 with the 250 ns of that one; its own are 10 ns."""
        for name, how in (("rs485/PAIR5", "data_rate=500kbit/s"), ("can/BUS5V", "data_rate=1Mbit/s"), ("can/BUS33", "modes=sleep")):
            number = name.split("/")[1]
            line = "all,number,%s,SO-8,-40C..125C,reel 2500,%%s,1" % number
            with self.subTest(how, name=name), Changed(name, "source.csv", line % "-", line % how) as home:
                with self.assertRaisesRegex(Missing, "of its own"):
                    written(home)
        line = "all,number,PAIR5,SO-8,-40C..125C,reel 2500,%s,1"
        with Changed("rs485/PAIR5", "source.csv", line % "-", line % "data_rate=500kbit/s") as home:
            with open(os.path.join(home, "values.csv"), "a", encoding="utf-8") as file:
                file.write("PAIR5,driver_delay,-,200ns,450ns,-,2\n")
            self.assertIn("RS-485 up to 0.5 Mbit/s", written(home)["package.nhl"])

    def test_an_electronic_fuse_that_holds_its_output(self):
        text = written(os.path.join(EXAMPLES, "efuse/CLAMP5"))["package.nhl"]
        self.assertIn("its output 5.45 V at the most", text)
        self.assertIn("param over voltage 0V", text)
        # A supply far beyond what its output is held at opens it: TPS25200, 5.4 V and 7.6 V.
        with Changed("efuse/CLAMP5", "values.csv", "all,clamp_voltage", "all,overvoltage_rise,-,7.6V,-,-,5\nall,clamp_voltage") as home:
            self.assertIn("param over voltage 7.6V", written(home)["package.nhl"])
        # The voltage at which it begins to hold is no such one: TPS259531, 5.45 V and 5.7 V.
        with Changed("efuse/CLAMP5", "values.csv", "all,clamp_voltage", "all,overvoltage_rise,-,5.7V,-,-,7\nall,clamp_voltage") as home:
            self.assertIn("param over voltage 0V", written(home)["package.nhl"])
        # 42000 pF V/ms, and nothing on how much flows out of the pin.
        with Changed("efuse/CLAMP5", "values.csv", "all,slope_current,-,2uA,-,-,7\nall,slope_gain,-,20x,-,-,7", "all,slope_constant,-,42uA,-,-,20") as home:
            text = written(home)["package.nhl"]
            self.assertIn("param slope_gain number 21\n", text)
            self.assertIn("2 uA of it flow out of the pin is an estimate", text)
        # It waits for nothing but to be cool; without the number nobody knows whether it waits.
        with Changed("efuse/CLAMP5", "values.csv", "retry_time,-,90ms", "retry_time,-,0ms") as home:
            files = written(home)
            self.assertIn("closes again as soon as it has cooled", files["package.nhl"])
            self.assertIn("expect pulses F11 2..", files["test/main.nhl"])
        with Changed("efuse/CLAMP5", "values.csv", "retry_time,-,90ms", "retry_time,-,-") as home, self.assertRaisesRegex(Missing, "retry_time"):
            written(home)

    def test_an_isolated_converter_keeps_its_two_grounds_apart(self):
        text = written(os.path.join(EXAMPLES, "isolated-converter/WIDE24"))["package.nhl"]
        # `GND` stands beside VIN; `0V` is beside VO by its pad, though not by its place on the case.
        self.assertIn("load take VIN GND", text)
        self.assertIn("supply turns TOP 0V" if "TOP 0V" in text else "supply turns TOP N0V", text)
        # 5 V and 0.2 A from 5 V with 84 %: 238 mA, less the 6 mA that flow without a load, for each ampere.
        text = written(os.path.join(EXAMPLES, "isolated-converter/APART5"))["package.nhl"]
        self.assertAlmostEqual(float(re.search(r"param ratio number (\S+)", text).group(1)), (0.2 / 0.84 - 0.006) / 0.2, delta=1e-3)
        # A row of seven places of which four have a lead.
        self.assertEqual(re.findall(r"pad (\d) tht \w+ \S+ x \S+ at (\S+)mm", text), [("1", "-5.08"), ("2", "-2.54"), ("4", "2.54"), ("5", "5.08")])
        with Changed("isolated-converter/APART5", "values.csv", "outputs,-,1x", "outputs,-,2x") as home:
            with self.assertRaisesRegex(Missing, "one input and one output"):
                written(home)

    def test_a_loss_becomes_a_resistance(self):
        """tan = 2 pi f C R: 0.1 at 120 Hz and 1000 uF are 133 mohm."""
        text = written(os.path.join(EXAMPLES, "aluminium-capacitor/CAN63"))["package.nhl"]
        self.assertAlmostEqual(number(re.search(r"esr (\S+)", text.split("model {")[1]).group(1)), 0.1 / (2 * math.pi * 120 * 1e-3), delta=5e-4)
        self.assertIn("no series resistance", text)

    def test_wires_get_holes(self):
        """7.5 mm between wires of 0.8 mm: holes of 1.1 mm, pin 1 with a square pad; and a body that is as thick as the document has it."""
        text = written(os.path.join(EXAMPLES, "aluminium-capacitor/CAN63"))["package.nhl"]
        self.assertIn("pad 1 tht rect 1.8mm x 1.8mm at -3.75mm 0mm drill 1.1mm", text)
        self.assertIn("pad 2 tht oval 1.8mm x 1.8mm at 3.75mm 0mm drill 1.1mm", text)
        with Changed("aluminium-capacitor/CAN63", "case.csv", "body_across,-,16", "body_across,-,9") as home:
            self.assertIn("body 16mm x 9mm x 27mm", written(home)["package.nhl"])

    def test_what_measures_a_current_knows_its_pins(self):
        for raw, what in (("IN+", ("plus", 0)), ("RS-", ("minus", 0)), ("VIN+", ("plus", 0)), ("IN2-", ("minus", 1)), ("INP", ("plus", 0)), ("RSN", ("minus", 0)), ("OUT", ("out", 0)),
                          ("VOUT2", ("out", 1)), ("REF", ("ref", 0)), ("VREF2", ("ref", 1)), ("EN", (None, None)), ("SHDN", (None, None))):
            self.assertEqual(current_sense_amplifier.role(raw), what, raw)
        # Its reference is the middle between both, and nothing else.
        self.assertIn("sense amplifier INP INN OUT middle VP GND", written(os.path.join(EXAMPLES, "current-sense-amplifier/PHASE80"))["package.nhl"])
        with Changed("current-sense-amplifier/PHASE80", "values.csv", "output_kind,-,voltage", "output_kind,-,current") as home:
            self.assertRaises(Missing, written, home)

    def test_the_legs_of_a_shell_have_no_say_where_the_middle_is(self):
        text = written(os.path.join(EXAMPLES, "connector/SHELL4"))["package.nhl"]
        for pad in ("pad 1 rect 0.6mm x 1.5mm at -1.5mm 0mm", "pad 4 rect 0.6mm x 1.5mm at 1.5mm 0mm", "hole 0.8mm at 0mm -3mm"):
            self.assertIn(pad, text)

    def test_a_gain_that_falls_at_a_small_current_is_told_and_not_tried(self):
        line = "all,gain,-,30x,-,ic=10uA vce=10V,2\nall,gain,35x,60x,-,ic=5mA vce=10V,2"
        with Changed("bipolar/RES50", "values.csv", "all,gain,35x,60x,-,ic=5mA vce=10V,2", line) as home:
            files = written(home)
            self.assertIn("At 10 uA its typical gain is 30; this one keeps that of larger currents.", " ".join(files["package.nhl"].split()))
            self.assertNotIn("8.5uA", files["test/main.nhl"])

    def test_a_bench_asks_no_more_heat_than_the_case_takes(self):
        self.assertIn("amps 150mA", written(os.path.join(EXAMPLES, "linear-regulator/REG89"))["test/main.nhl"])
        with Changed("linear-regulator/REG89", "limits.csv", "all,watts,,-,0.5W,1", "all,watts,,-,0.05W,1") as home:
            self.assertNotIn("at 20ms set l_u11.amps 150mA", written(home)["test/main.nhl"])
        # Forwards it is held at a current that it bears for some time only.
        with Changed("zener/ZEN", "limits.csv", "all,watts,,-,500mW,1", "all,watts,,-,500mW,1\nall,amps,,-,5mA,1") as home:
            self.assertIn("scenario clamps for 8ms", written(home)["test/main.nhl"])

    def test_the_sensors_of_a_motor_stand_where_its_table_says(self):
        home = os.path.join(EXAMPLES, "brushless/TURN24")
        text = written(home)["package.nhl"]
        # Current from U to V pulls best at the magnets that lie 90 degrees behind its field, which lies at -30; H1 and H3 see them there.
        for line in ("param at-1 number -60", "param at-2 number 60", "param at-3 number 180", "ohms 500mohm henries 500uH kt 0.04534 poles 10", "pin 1 VHALL power-in", "pin 2 H1 open-drain"):
            self.assertIn(line, text)
        with Changed("brushless/TURN24", "values.csv", "all,step,-,UW,-,halls=100,1", "all,step,-,UW,-,halls=101,1") as other:
            self.assertRaises(Missing, written, other)
        with Changed("brushless/TURN24", "values.csv", "4400rpm", "3000rpm") as other:
            self.assertIn("does not agree with itself", " ".join(written(other)["package.nhl"].split()))

    def test_what_a_hand_has_written_stays(self):
        with tempfile.TemporaryDirectory() as room:
            path = os.path.join(room, "diode", "two70")
            os.makedirs(path)
            with open(os.path.join(path, "package.nhl"), "w", encoding="utf-8") as file:
                file.write('package "1.0.0"\n')
            with contextlib.redirect_stdout(io.StringIO()) as said:
                parts.main(["write", os.path.join(EXAMPLES, "diode/TWO70"), "--to", room])
            self.assertIn("was written by hand and stays", said.getvalue())
            self.assertEqual(os.listdir(path), ["package.nhl"])


    def test_a_deviation_in_percent_is_told_in_ppm(self):
        text = " ".join(written(os.path.join(EXAMPLES, "crystal/CERAM8"))["package.nhl"].split())
        self.assertIn("It may be off by 5000 ppm at 25 C, 3000 ppm more over its range of temperature.", text)

    def test_a_resonator_brings_its_capacitors(self):
        files = written(os.path.join(EXAMPLES, "crystal/CERAM8"))
        self.assertIn("capacitor at_x1 X1 GND farads 33pF", files["package.nhl"])
        self.assertNotIn("Cap(", files["test/main.nhl"])
        self.assertNotIn("need load", files["package.nhl"])
        with Changed("crystal/CERAM8", "pins.csv", "GND,ground", "NC,no-connect") as home:
            self.assertRaises(Missing, written, home)

    def test_a_darlington_needs_what_its_curves_show(self):
        text = written(os.path.join(EXAMPLES, "bipolar/DARL60"))["package.nhl"]
        for line in ("Darlington", "resistor first B m ohms 10kohm", "resistor second m e1 ohms 500ohm", "diode back E C"):
            self.assertIn(line, text)
        with Changed("bipolar/DARL60", "values.csv", "all,polarity,-,npn", "all,polarity,-,pnp") as home:
            self.assertIn("diode back C E", written(home)["package.nhl"])
        for old, new in (("all,gain,-,950x", "all,gain,500x,-"), ("0.95V,1.3V", "-,1.3V"), ("all,inner_ohms,-,10kohm,-,-,1\n", "")):
            with Changed("bipolar/DARL60", "values.csv", old, new) as home:
                self.assertRaises(Missing, written, home)

    def test_a_choke_tells_which_ends_are_one_wire(self):
        text = written(os.path.join(EXAMPLES, "choke/PAIRED4"))["package.nhl"]
        self.assertIn('resistor wire1 "1A" "1B" ohms 0.4ohm', text)
        self.assertIn('resistor wire2 "2A" "2B" ohms 0.4ohm', text)
        with Changed("choke/PAIRED4", "pins.csv", "1,1A", "1,A") as home:
            self.assertRaises(Missing, written, home)

    def test_a_clamp_whose_ends_have_one_name_has_two_pins(self):
        with Changed("tvs/SURGE", "pins.csv") as home:
            with open(os.path.join(home, "pins.csv"), "w", encoding="utf-8") as one:
                one.write("part,pad,name,kind\nall,1,IO,passive\nall,2,IO,passive\n")
            values = os.path.join(home, "values.csv")
            with open(values, encoding="utf-8") as one:
                text = one.read()
            with open(values, "w", encoding="utf-8") as one:
                one.write(text.replace("direction,-,one", "direction,-,both"))
            self.assertIn("through IO1 IO2", written(home)["package.nhl"])

    def test_transistors_between_two_lines_share_their_gate(self):
        text = written(os.path.join(EXAMPLES, "level-shifter/PASS2"))["package.nhl"]
        for line in ("nmos hold VREF2 EN VREF1 vto 750mV", "nmos pass1 SCL2 EN SCL1", "nmos pass2 SDA2 EN SDA1", "in the table 20 ohm"):
            self.assertIn(line, " ".join(text.split()))
        for file, old, new in (("values.csv", "5.5ohm,-,ven=3V", "3ohm,-,ven=3V"), ("pins.csv", "SDA2,bidir", "SDA3,bidir"), ("values.csv", "all,threshold,-,0.6V,-,-,2\n", "")):
            with Changed("level-shifter/PASS2", file, old, new) as home:
                self.assertRaises(Missing, written, home)

    def test_a_bridge_that_tells_of_a_short_is_asked_for_it(self):
        files = written(os.path.join(EXAMPLES, "h-bridge/BRIDGE5"))
        self.assertIn("param limit_constant voltage 300mV", files["package.nhl"])
        self.assertIn("nFAULT open-drain absolute -0.3V..6V drive 100ohm", files["package.nhl"])
        self.assertIn("expect volts uF ..200mV", files["test/wrong/shorted.nhl"])
        self.assertNotIn("test/wrong/shorted.nhl", written(os.path.join(EXAMPLES, "h-bridge/BRIDGE1")))
        for old in ("all,limit_constant,-,0.3V,-,-,2\n", "all,fault_low,-,-,0.4V,isink=4mA,2\n"):
            with Changed("h-bridge/BRIDGE5", "values.csv", old, "") as home:
                self.assertRaises(Missing, written, home)

    def test_one_input_drives_both_sides_with_the_dead_time_of_a_resistor(self):
        files = written(os.path.join(EXAMPLES, "gate-driver/ONEIN"))
        # 90 ns at 10 kohm and 270 at 100: 2 ns a kiloohm from 70 on.
        for line in ("param dead_slope number 0.002", "param dead time 70ns", "param off time 30ns", "supply dt RDT VSS volts 3V ohms 2kohm", "HO follows IN"):
            self.assertIn(line, files["package.nhl"])
        # Up: 30 ns until the other one goes low, 90 of dead time and 4.7 to half of the gate; a tolerance of this writer on both sides.
        least, most = re.search(r"expect volts h111.UP (\S+)mV\.\.(\S+)mV", files["test/main.nhl"]).groups()
        self.assertTrue(float(least) < 124.7 < float(most))
        for old in ("all,dead_ohms,5kohm,-,100kohm,-,2\n", "all,dead_time,-,270ns,-,rdt=100kohm,2\n"):
            with Changed("gate-driver/ONEIN", "values.csv", old, "") as home:
                self.assertRaises(Missing, written, home)

    def test_a_bipolar_switch_loses_a_voltage_and_a_low_level_may_switch_it_on(self):
        files = written(os.path.join(EXAMPLES, "step-down/DOWN4"))
        for line in ("supply saturation VIN TOP volts 1V", "bridge stage TOP HALF FOOT", "param on_low number 1", "resistor en_pull EN GND", "need decoupling VIN 10uF"):
            self.assertIn(line, files["package.nhl"])
        # 5 V and 0.9 A from 12 V: 375 mA, and 1 V of the switch and 0.3 V of the diode cost 10 % of it at least.
        least = re.findall(r"expect current s11 ([0-9.]+)mA", files["test/main.nhl"])[1]
        self.assertTrue(375 < float(least) < 450)
        self.assertIn("set e11.volts 0V", files["test/main.nhl"])
        for line in ("1.25V", "2V", "5V"):
            self.assertNotIn("at 1ms set e11.volts " + line, files["test/main.nhl"])
        # Without that pin it runs with its supply.
        with Changed("step-down/DOWN4", "pins.csv", "all,4,EN,input", "all,4,GND,ground") as home:
            files = written(home)
            self.assertNotIn("param on_low", files["package.nhl"])
            self.assertNotIn("e11", files["test/main.nhl"])
        with Changed("step-down/DOWN4", "values.csv", "all,saturation_volts,-,1V,1.2V,-,2\n", "") as home:
            self.assertRaises(Missing, written, home)

    def test_one_output_gets_one_of_two_supplies(self):
        files = written(os.path.join(EXAMPLES, "load-switch/MUX2"))
        # 800 us from a tenth to nine tenths of 5 V are 1 ms for all of it, and 1.32 ms for the 6.6 V of the element.
        for line in ("param change time 10us", "param ramp time 1.32ms", "vih 1.1V vil 900mV", "ldo pass_2 VIN2 VOUT GND RUN_2", "need decoupling VIN2 1uF"):
            self.assertIn(line, files["package.nhl"])
        # 500 us and half of 1 ms after it was switched on at 2 ms the output is half way up.
        least, most = (float(one) for one in re.search(r"expect volts O1 1.9V..3.1V from (\S+)ms to (\S+)ms", files["test/main.nhl"]).groups())
        self.assertTrue(least < 3 < most < 3.1)
        # While nothing holds 22 uF at 0.5 A for 10 us they lose 0.23 V; half as much again is allowed.
        self.assertIn("expect volts O1 %s.." % si(4.6 - 0.05 - 1.5 * 0.5 * 10e-6 / 22e-6, "V", 4), files["test/main.nhl"])
        for old in ("all,switch_time,-,10us,-,-,2\n", "all,threshold_mode,0.4V,-,1.2V,-,2\n"):
            with Changed("load-switch/MUX2", "values.csv", old, "") as home:
                self.assertRaises(Missing, written, home)

    def test_a_switch_to_the_supply_tells_its_current_and_lets_a_coil_go(self):
        files = written(os.path.join(EXAMPLES, "load-switch/HIGH4"))
        for line in ("param mirror number 0.002", "param most current 10A", "param set_share number 2500", "switch pass VS OUT ron 80mohm roff 1Gohm limit 10A closed 0",
                     "diode back OUT VS is 1e-9A rs 40mohm bv 45V", "diode ends GND IS is 1e-12A rs 10ohm bv 4.7V"):
            self.assertIn(line, files["package.nhl"])
        # 2 A make 4 mA, which are 2 V on 500 ohm; 2500 V over 5 kiloohm are half an ampere; 45 V below 12 V are -33 V.
        for line in ("r1: BenchOhms(500ohm)", "q2: BenchOhms(5kohm)", "expect volts O3 -35.5V..-33V"):
            self.assertIn(line, files["test/main.nhl"])
        # Without that clamp the pages say so, and no coil is tried.
        with Changed("load-switch/HIGH4", "values.csv", "all,clamp,40V,45V,50V,-,2\n", "") as home:
            files = written(home)
            self.assertIn("Give it a diode.", files["package.nhl"])
            self.assertNotIn("BenchCoil", files["test/main.nhl"])
        for old in ("all,sense_ratio,-,500x,-,-,2\n", "all,limit_volts,-,1.25V,-,-,2\n"):
            with Changed("load-switch/HIGH4", "values.csv", old, "") as home:
                self.assertRaises(Missing, written, home)

    def test_two_bridges_of_a_chip_have_their_own_shunts_and_one_sleep(self):
        files = written(os.path.join(EXAMPLES, "h-bridge/BRIDGE6"))
        for line in ("switch lb2 BOUT2 BISEN ron low_ohms", "switch ha1 VM AOUT1 ron high_ohms", "symbol h_bridge_pair_model", "supply inside VINT GND volts 0V", "need decoupling VINT 2.2uF within 4mm"):
            self.assertIn(line, files["package.nhl"])
        # One chip with a winding at each bridge, and in the wrong device the other bridge rests.
        self.assertIn("u11.BOUT1 -- x11P", files["test/main.nhl"])
        self.assertIn("u.BIN1 -- GND", files["test/wrong/shorted.nhl"])
        for file, old in (("values.csv", "all,inner_voltage,-,3.3V,-,-,2\n"), ("pins.csv", "all,8,nFAULT,open-drain\n")):
            with Changed("h-bridge/BRIDGE6", file, old, "") as home:
                self.assertRaises(Missing, written, home)

    def test_a_motor_supply_and_a_shunt_may_have_other_names(self):
        with Changed("h-bridge/BRIDGE5", "pins.csv", "ISEN,passive", "LSS,passive") as home:
            text = written(home)["package.nhl"]
            self.assertIn("switch l1 OUT1 LSS ron low_ohms", text)
            self.assertIn("when the voltage at LSS is 300 mV", " ".join(text.split()))

    def test_a_coupler_may_bring_out_its_base_and_promise_only_the_least(self):
        with Changed("optocoupler/LIGHT80", "values.csv", "LIGHT80-B,transfer,130%,-,260%,if=5mA vce=5V,3", "LIGHT80-B,transfer,130%,-,-,if=5mA vce=5V,3") as home:
            text = written(home)["package.nhl"]
            self.assertIn("% and more", text)
            self.assertIn("up to 2.5 times as much is an estimate", " ".join(text.split()))
            with open(os.path.join(home, "pins.csv"), "w", encoding="utf-8") as one:
                one.write("part,pad,name,kind\nall,1,A,passive\nall,2,K,passive\nall,3,NC,no-connect\nall,4,E,passive\nall,5,C,passive\nall,6,B,passive\n")
            size = os.path.join(home, "case.csv")
            with open(size, encoding="utf-8") as one:
                text = one.read()
            with open(size, "w", encoding="utf-8") as one:
                one.write(text.replace("pads,-,4x", "pads,-,6x"))
            self.assertIn("load photo warm B amps 0A", written(home)["package.nhl"])

    def test_a_watchdog_by_itself_is_no_supervisor(self):
        text = written(os.path.join(EXAMPLES, "supervisor/DOG5"))["package.nhl"]
        self.assertIn("stimulus timeout 120ms 90ms..160ms", text)
        self.assertIn("stimulus active 50ms 30ms..70ms", text)
        self.assertIn("supply VCC on 2.1V", text)
        for file, old, new in (("values.csv", "90ms,120ms,160ms", "-,120ms,160ms"), ("pins.csv", "nEN,input", "MODE,input"), ("values.csv", "all,valid_from,1.8V,2.1V,2.6V,-,2\n", "")):
            with Changed("supervisor/DOG5", file, old, new) as home:
                self.assertRaises(Missing, written, home)


    def test_the_same_thing_in_other_words(self):
        """What readers write in more than one way makes the same package."""
        for name, file, old, new in (
                ("mosfet/COOL60", "values.csv", "vgs=4.5V vds=30V id=20A", "vgs=0V..4.5V vds=30V id=20A"),
                ("op-amp/AMP36", "pins.csv", "IN+ B", "IN+2"),
                ("op-amp/AMP36", "pins.csv", "IN- B", "IN-_B"),
        ):
            with self.subTest(new), Changed(name, file, old, new) as home:
                self.assertEqual(written(home)["package.nhl"], written(os.path.join(EXAMPLES, name))["package.nhl"])
        with Changed("op-amp/AMP36", "pins.csv", "IN+ A", "IN+1") as home, open(os.path.join(home, "pins.csv"), "r+") as file:
            text = file.read().replace("IN- A", "IN-1")
            file.seek(0)
            file.write(text)
            file.truncate()
            file.flush()
            self.assertIn("INAN", written(home)["package.nhl"])
        with Changed("hall-linear/FIELD2", "pins.csv", "OUT", "OUTPUT") as home:
            self.assertIn("OUT is what the document calls OUTPUT.", written(home)["package.nhl"])
        self.assertEqual([number("10G"), number("1Mbps")], [1e-3, 1e6])

    def test_a_number_may_differ_in_both_ends(self):
        sheet = Sheet(os.path.join(EXAMPLES, "bipolar/BIP45"))
        product = Product(sheet, {**sheet.numbers[0], "differs": "gain=250..600"})
        product.number = "BIP45-40"
        product.who = {"all", "", "BIP45-40"}
        line = product.lines("gain")[0]
        self.assertEqual((line.least, line.typical, line.most), ("250", None, "600"))

    def test_throws_are_numbered_by_their_switch(self):
        with Changed("analog-switch/TWIN2", "values.csv", "D1+ D1-/D2+ D2-", "D/E") as home:
            for file in ("pins.csv", "limits.csv", "values.csv"):
                path = os.path.join(home, file)
                with open(path) as one:
                    text = one.read()
                with open(path, "w") as one:
                    for old, new in (("D1+", "Da"), ("D1-", "Db"), ("D2+", "Ea"), ("D2-", "Eb")):
                        text = text.replace(old, new)
                    for old, new in (("Da", "D1"), ("Db", "D2"), ("Ea", "E1"), ("Eb", "E2")):
                        text = text.replace(old, new)
                    one.write(text)
            short = written(home)["package.nhl"]
            self.assertIn("D1", short)

    def test_a_half_bridge_with_other_names_has_the_same_numbers(self):
        def made(*names):
            with Changed("gate-driver/HALF100") as home:
                for file in ("pins.csv", "limits.csv", "values.csv"):
                    with open(os.path.join(home, file), encoding="utf-8") as one:
                        text = one.read()
                    for old, new in zip(("HI", "LI", "HO", "LO", "HB", "HS"), names):
                        text = re.sub(r"\b%s\b" % old, new, text)
                    with open(os.path.join(home, file), "w", encoding="utf-8") as one:
                        one.write(text)
                return written(home)["package.nhl"].split("\n")

        usual, other = made("HIN", "LIN", "HO", "LO", "VB", "VS"), made("IN_HI", "IN_LO", "DRV_HI", "DRV_LO", "VBOOT", "BRIDGE")
        told = [line for line in other if "is what the document calls" in line]
        self.assertEqual(len(told), 6)
        self.assertEqual([line for line in other if line not in told], usual)

    def test_supplies_that_are_given_for_each_side_bear_their_sum(self):
        with open(os.path.join(EXAMPLES, "op-amp/AMP36/limits.csv"), encoding="utf-8") as one:
            line = next(line for line in one if line.startswith("all,absolute,V+,"))
        with Changed("op-amp/AMP36", "limits.csv", line, "all,absolute,V+,-,18V,1\n") as home:
            text = written(home)
            self.assertIn("operating 2.25V..36V absolute ..36V", text["package.nhl"])
            self.assertIn("absolute,VCC,,36V,1", text["test/limits.csv"])
            self.assertIn("net MAIN 39.6V", text["test/wrong/too-high.nhl"])

    def test_what_is_lacking_is_told_to_the_end(self):
        """Two numbers taken out of one part, of which the program that writes packages asks for the first alone."""
        with open(os.path.join(EXAMPLES, "motor/SPIN/values.csv"), encoding="utf-8") as one:
            text = one.read()
        for old, new in (("SPIN12,inductance,-,400uH", "SPIN12,inductance,-,?"), ("all,mass,-,100g,-,-,1", "all,mass,-,-,-,-,-")):
            self.assertIn(old, text)
            text = text.replace(old, new)
        with tempfile.TemporaryDirectory() as room:
            other, home = os.path.join(room, "motor", "WHOLE"), os.path.join(room, "motor", "SPIN")
            shutil.copytree(os.path.join(EXAMPLES, "motor/SPIN"), other)
            shutil.copytree(os.path.join(EXAMPLES, "motor/SPIN"), home)
            with open(os.path.join(home, "values.csv"), "w", encoding="utf-8") as one:
                one.write(text)
            lines = lacking.lines_of([other, home], [], "")
        self.assertEqual([(line[0], line[1], line[3], line[4], line[5], line[7], line[9]) for line in lines], [
            (2, "motor/SPIN", "values.csv", "inductance", "typical", "the two readers differ", "yes"),
            (2, "motor/SPIN", "values.csv", "mass", "least typical most condition", "no reader found it", "yes")])
        # A name of a pin that no model knows is not a number.
        with Changed("motor/SPIN", "pins.csv", "all,2,M2,passive", "all,2,M2,passive\nall,3,A,output") as home:
            self.assertEqual(lacking.lines_of([home], [], ""), [])

    def test_a_motor_keeps_to_its_own_line(self):
        with Changed("motor/SPIN") as home:
            files = written(home)
            self.assertIn('supplier "Example Shop"', files["package.nhl"])
            # kg m2, N m/A, and N m: what 0.1 A make of 20 mNm/A.
            self.assertIn("12V,2ohm,400uH,0.000001,0.02,0.002,", files["spin.csv"])
        with Changed("motor/SPIN", "values.csv", "20mNm/A", "23mNm/A") as home, self.assertRaisesRegex(Missing, "a free_speed that fits"):
            written(home)
        with Changed("motor/SPIN", "pins.csv", "all,2,M2,passive", "all,2,M2,passive\nall,3,A,output") as home, self.assertRaisesRegex(Missing, "more than two wires"):
            written(home)

    def test_a_stepping_motor_has_one_constant_for_torque_and_voltage(self):
        with Changed("stepper/STEP42") as home:
            files = written(home)
            # 0.3 Nm with 1.5 A in both windings, whose fields stand square to each other.
            for line in ("param kt number 0.1414", "param rotor number 0.000005", "param detent number 0.01", "param teeth number 50", "pin 4 BN passive", "AP AN BP BN, as the document has them: black/green/red/blue"):
                self.assertIn(line, files["package.nhl"])
            # sin(x) - sin(4 x) / 30 = 0.9 -+ 0.02, 90 degrees to a step, and a hundredth of a step to either side.
            self.assertIn("expect volts PLACE -206.5mV..-140.4mV from 950ms to 999ms", files["test/main.nhl"])
        with Changed("stepper/STEP42", "values.csv", "1.8deg", "0.9deg") as home, self.assertRaisesRegex(Missing, "steps of 0.9 degrees"):
            written(home)
        with Changed("stepper/STEP42", "values.csv", "rotor_inertia,-,50gcm2", "rotor_inertia,-,-") as home, self.assertRaisesRegex(Missing, "rotor_inertia"):
            written(home)


class AWitness(unittest.TestCase):
    """What witness.py takes for the number that two readers have, and what not."""

    def test_a_number_is_known_by_its_looks(self):
        for cell, printed in (
            ("130mV", "typ 0.13 V"), ("0.13V", "130 mV"), ("4.242V", "4.2 \u00b1 1 %"), ("6.35mm", "0.250 in"), ("12.60mm", "12.80\u00b10.20"),
            ("94uF", "2 x 47 uF"), ("7890rpm", "7 890 rpm"), ("0.0138A", "0,0138"), ("191C/W", "(SOT23-5)......191"), ("-40C", "\u221240 to 85"),
            ("1e6Hz", "1,000,000"), ("21600s", "6 h"),
        ):  # fmt: skip
            with self.subTest(cell):
                self.assertTrue(witness.stands(cell, witness.numbers(printed)))

    def test_another_number_is_not(self):
        for cell, printed in (("3.8V", "3.6 V"), ("150C", "0.15"), ("4.4V", "4.1 \u00b1 0.2"), ("230C/W", "300 mW"), ("60mA", "30 mA")):
            with self.subTest(cell):
                self.assertFalse(witness.stands(cell, witness.numbers(printed)))

    def test_what_does_not_go_together_is_told(self):
        for file, old, new, told in (
            ("values.csv", "all,dropout,-,300mV", "all,dropout,9V,300mV", "9V above 300mV"),
            ("limits.csv", "all,watts,,-,0.5W", "all,watts,,-,5W", "warms the junction"),
        ):
            with self.subTest(file), Changed("linear-regulator/REG89", file, old, new) as home:
                before = witness.strange(os.path.join(EXAMPLES, "linear-regulator/REG89"))
                more = [line for line in witness.strange(home) if line not in before]
                self.assertRegex(" ".join(more[0]), told)

    def test_what_is_no_number_is_not_asked_for(self):
        for cell in ("-", "?", "0V", "high", "20000x"):
            self.assertTrue(witness.stands(cell, set()))


class Mark(unittest.TestCase):
    def test_the_dot_of_pin_1_is_clear_of_the_lands_beside_it(self):
        row = [("1", -1.3, 0, 0.4, 1.35, []), ("2", -0.65, 0, 0.4, 1.35, [])]
        self.assertEqual(case.mark(row, "1"), (-2.2, 0))
        # A tab where the dot would lie, and holes count with the ring of copper around them.
        self.assertEqual(case.mark(row + [("M1", -2.5, 0, 1.45, 1.45, [])], "1"), (-1.3, -1.375))
        self.assertEqual(case.mark(row + [("M1", -2.9, 0, 0, 0, [0.95])], "1"), (-1.3, -1.375))


if __name__ == "__main__":
    unittest.main()
