"""What `play.py` cannot reach through a terminal: ports that do not open, lines that
come in pieces, lists that a spreadsheet has saved in its own way.

    python3 parts.py
"""

import contextlib
import hashlib
import importlib.util
import io
import json
import os
import struct
import sys
import tempfile
import time
import unittest
from unittest import mock

# The script lies among the sources.
sys.dont_write_bytecode = True
SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "operator", "test.py")
spec = importlib.util.spec_from_file_location("station", SCRIPT)
script = importlib.util.module_from_spec(spec)
spec.loader.exec_module(script)

LINE = {"do": "expect", "text": "T={} V={}", "within_seconds": 0.3, "never": ["ERR"]}
LINE["numbers"] = [{"min": 10.0, "max": 40.0}, {"min": 3.2, "max": 3.4}]


class Line:
    """The serial line of a board that says each piece at its time, in seconds."""

    practice = False
    around = []

    def __init__(self, *pieces):
        self.start = time.monotonic()
        self.pieces = pieces

    def listens(self):
        return True

    def heard(self):
        return "".join(text for at, text in self.pieces if time.monotonic() - self.start >= at)


class Port:
    def __init__(self, name, baud):
        self.name = name

    def read(self):
        time.sleep(0.01)
        return b""

    def hold_low(self, low):
        pass

    def close(self):
        pass


class Parts(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        with open(os.path.join(self.folder.name, "plan.json"), "w") as f:
            step = {"name": "says `T={} V={}`", "action": LINE}
            json.dump({"format": 1, "device": "d", "version": "1", "steps": [step], "nets": ["GND"], "probes": [], "ground": 0,
                       "serial": {"tx": 0, "rx": None, "baud": 115200}}, f)
        self.plan = script.Plan(self.folder.name)
        self.screen = io.StringIO()

    def station(self):
        return script.Station(self.plan, self.folder.name, False)

    @contextlib.contextmanager
    def typing(self, *answers):
        """Answers these questions and no more."""
        too_many = AssertionError("one more question")
        with contextlib.redirect_stdout(self.screen), mock.patch("builtins.input", side_effect=[*answers, too_many]):
            yield

    def listen(self, *pieces):
        """None if the board is good, else why not; and what the list says about it."""
        test = script.Test(self.plan, Line(*pieces), "1")
        with self.typing():
            failed = test.run()
        return failed and failed[1], test.readings[0]

    # ------------------------------------------------------------ the serial line

    def test_bytes_on_a_bus(self):
        """What is no text goes out and comes in as numbers, and nobody but who talks drives the bus."""
        port = mock.Mock()
        port.read.side_effect = [b"\x01\xff", b"\n\x00", OSError("gone")]
        line = script.Listener(port, {"baud": 9600, "pair": True, "hex": True})
        line.thread.join()
        self.assertEqual(line.text, "01 FF 0A 00 ")
        line.write("01 03 fF\n")
        port.write.assert_called_once_with(b"\x01\x03\xff")
        line.hold_low(True)
        port.hold_low.assert_not_called()
        text = script.Listener(mock.Mock(read=mock.Mock(side_effect=OSError("gone"))), {"baud": 9600})
        text.hold_low(True)
        text.port.hold_low.assert_called_once_with(True)

    # ------------------------------------------------------------ the CAN adapter

    # As candump writes them and as the README of the CANable 2.0 describes them.
    FRAMES = [
        ("123#DEADBEEF", "t1234DEADBEEF"),
        ("12345678#", "T123456780"),
        ("123#R2", "r1232"),
        ("1ABCDEF0#R0", "R1ABCDEF00"),
        ("181##10301", "b18120301"),
        ("181##0" + "5A" * 12, "d1819" + "5A" * 12),
        ("00000101##1" + "00" * 64, "B00000101F" + "00" * 64),
    ]

    class Adapter:
        """One with the commands of slcan. It says `said` once it is open, in pieces of `size` bytes."""

        def __init__(self, said=b"", size=5, version=b"b158aa7 github.com\r"):
            self.told, self.said, self.size, self.version = b"", said, size, version
            self.coming, self.closed = b"", False

        def write(self, data):
            self.told += data
            if b"V\r" in data:
                self.coming += self.version
            if data.endswith(b"O\r"):
                self.coming += self.said

        def read(self):
            piece, self.coming = self.coming[: self.size], self.coming[self.size :]
            return piece

        def close(self):
            self.closed = True

    CAN = {"tx": 0, "rx": 1, "baud": 1000000, "pair": True, "can": {"fast": 5000000, "resistor": False}}

    def test_frames_through_an_adapter(self):
        # A bell, a frame that is cut short, a frame with the time behind it.
        noise = b"\x07z\rt1238DEAD\rt1111FFABCD\r"
        port = self.Adapter(noise + "".join(c + "\r" for _, c in self.FRAMES).encode())
        line = script.SerialCan(port, self.CAN)
        self.assertEqual(port.told, b"C\rV\rS8\rY5\rA0\rO\r")
        heard = b"".join(line.read() for _ in range(200)).decode().split()
        self.assertEqual(heard, ["111#FF"] + [text for text, _ in self.FRAMES])
        for text, command in self.FRAMES:
            port.told = b""
            line.write((text.lower() + "\n").encode())
            self.assertEqual(port.told.decode(), command + "\r")
        line.close()
        self.assertTrue(port.closed)

    def test_no_adapter(self):
        """Whatever else lies behind a port must not look like a board that says nothing."""
        with mock.patch.object(script.time, "monotonic", side_effect=[0.0, 0.5, 1.1]):
            port = self.Adapter(version=b"\r\x07\r")
            self.assertRaisesRegex(OSError, "no CAN adapter", script.SerialCan, port, self.CAN)
        self.assertTrue(port.closed)
        port = self.Adapter()
        self.assertRaisesRegex(OSError, "750000", script.SerialCan, port, dict(self.CAN, baud=750000))
        self.assertTrue(port.closed)
        for text in ("12#00", "123#0", "123", "123##2", "123#R9", "hello"):
            self.assertRaises(ValueError, script.Frame.of, text)

    @unittest.skipUnless(sys.platform.startswith("linux"), "only Linux shows adapters as networks")
    def test_frames_through_a_network(self):
        import socket

        ours, theirs = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.addCleanup(theirs.close)
        line = script.NetworkCan.__new__(script.NetworkCan)
        line.socket = ours
        ours.settimeout(0.05)
        # By hand after linux/can.h.
        known = {
            "123#DEADBEEF": struct.pack("=IB3x8s", 0x123, 4, b"\xde\xad\xbe\xef"),
            "12345678#R2": struct.pack("=IB3x8s", 0x12345678 | 0xC0000000, 2, b""),
            "181##10301": struct.pack("=IBB2x64s", 0x181, 2, 1, b"\x03\x01"),
            "181##0FF": struct.pack("=IBB2x64s", 0x181, 1, 0, b"\xff"),
        }
        for text, raw in known.items():
            line.write((text + "\n").encode())
            self.assertEqual(theirs.recv(100), raw, text)
            theirs.send(raw)
            self.assertEqual(line.read().decode(), text + "\n")
        theirs.send(struct.pack("=IB3x8s", 0x20000004, 8, b""))
        self.assertEqual((line.read(), line.read()), (b"", b""))
        line.close()

    def test_commands_keep_their_beat(self):
        bench = script.Bench.__new__(script.Bench)
        times = []
        bench.line = mock.Mock(write=lambda text: times.append((time.monotonic(), text)))
        bench.send("101##101", [[0.05, "101##102"], [0.1, "101##103"]])
        self.assertEqual([t for _, t in times], ["101##101\n", "101##102\n", "101##103\n"])
        for (at, _), wanted in zip(times, (0.0, 0.05, 0.1)):
            self.assertGreaterEqual(at - times[0][0], wanted - 0.001)
            self.assertLess(at - times[0][0], wanted + 0.04)

    def test_a_line_comes_in_pieces(self):
        whole = "T=22.5 V=3.30\r\n"
        for cut in range(1, len(whole)):
            why, line = self.listen((0, whole[:cut]), (0.06, whole[cut:]))
            self.assertEqual((why, line), (None, whole.strip()), whole[:cut])

    def test_a_problem_at_the_end_of_the_line(self):
        for pieces in ([(0, "T=22.5 V=3.30 ERR"), (0.06, " 7\r\n")], [(0, "T=22.5 V=3.30 "), (0.06, "ERR 7\r\n")]):
            why, line = self.listen(*pieces)
            self.assertIn("reports a problem", why or "it is good", pieces)
            self.assertEqual(line, "T=22.5 V=3.30 ERR 7")

    def test_a_board_that_ends_no_line(self):
        self.assertEqual(self.listen((0, "T=22.5 V=3.30 ")), (None, "T=22.5 V=3.30"))

    def test_noise_does_not_get_into_the_list(self):
        why, line = self.listen((0, "\x00\xff\x1b[2JT=22.5 V=3.30\x00\r\n"))
        self.assertIsNone(why)
        self.assertTrue(line.isprintable(), repr(line))

    # ------------------------------------------------------------ the port a board has over USB

    @contextlib.contextmanager
    def usb(self, *visits):
        """A computer that shows port `new` during each of these times, and what the board says then."""
        start = time.monotonic()
        opened = []

        def now():
            return next((v for v in visits if v[0] <= time.monotonic() - start < v[1]), None)

        class Own(Port):
            def __init__(self, name, baud):
                self.visit = now()
                if name != "new" or self.visit is None:
                    raise OSError("no such port")
                opened.append(name)
                self.unsaid = self.visit[2].encode()

            def read(self):
                time.sleep(0.01)
                if now() is not self.visit:
                    raise OSError("device disconnected")
                said, self.unsaid = self.unsaid, b""
                return said

        ports = lambda: ["other"] + (["new"] if now() else [])
        with mock.patch.object(script, "list_ports", ports), mock.patch.object(script, "open_port", Own):
            yield opened

    def test_the_port_that_was_not_there_before(self):
        with self.usb((0.2, 9, "T=22.5 V=3.30\r\n")) as opened:
            line = script.OwnPort()
            self.assertEqual(line.heard(), "")
            self.assertTrue(line.appears())
            time.sleep(0.1)
            self.assertEqual((line.heard(), opened), ("T=22.5 V=3.30\r\n", ["new"]))
            line.close()

    def test_a_board_that_begins_anew_comes_back(self):
        with self.usb((0, 0.2, "one\r\n"), (0.4, 9, "two\r\n")) as opened:
            line = script.OwnPort("new")
            self.assertTrue(line.appears())
            time.sleep(0.3)
            self.assertEqual(line.heard(), "one\r\n")
            self.assertTrue(line.appears())
            time.sleep(0.1)
            self.assertEqual((line.heard(), len(opened)), ("one\r\ntwo\r\n", 2))
            line.close()

    def test_a_mistake_of_the_program_is_no_missing_cable(self):
        wrong = mock.Mock(side_effect=TypeError("a mistake"))
        with mock.patch.object(script, "list_ports", lambda: ["new"]), mock.patch.object(script, "open_port", wrong):
            self.assertRaises(TypeError, script.OwnPort("new").appears)
        port = mock.Mock(read=mock.Mock(side_effect=TypeError("a mistake")))
        line = script.Listener(port, {"baud": 9600})
        line.thread.join()
        self.assertRaises(TypeError, line.heard)
        with mock.patch.object(script, "open_port", lambda *_: port):
            own = script.OwnPort("new")
            own.look()
            own.line.thread.join()
            self.assertRaises(TypeError, own.heard)
        port.write.side_effect = TypeError("a mistake")
        self.assertRaises(TypeError, line.write, "x")
        port.write.side_effect = OSError("gone")
        self.assertRaises(script.CableGone, line.write, "x")

    def through_usb(self, *visits):
        self.plan.data.update(serial=None, usb={"computer": 0, "plug": "J7"})
        with self.usb(*visits), self.typing(), mock.patch.object(script, "PORT_SECONDS", 0.6):
            test = script.Test(self.plan, script.Bench(self.plan, self.station()), "1")
            test.bench.line = script.OwnPort()
            failed = test.run()
            test.bench.line.close()
        return failed and failed[1]

    def test_the_clock_starts_when_the_port_is_there(self):
        # The step waits 0.3 s for the text, and the port needs 0.4 s.
        self.assertIsNone(self.through_usb((0.4, 9, "T=22.5 V=3.30\r\n")))

    def test_a_board_without_its_port_is_bad(self):
        self.assertIn("J7", self.through_usb() or "it is good")

    # ------------------------------------------------------------ beside the jig

    def test_what_people_type_for_the_air(self):
        def one(unit, symbol, scale, low, high, usual):
            ask = {"what": "warmth", "what_zh": "气温", "within": 0.02 * high}
            return {"name": symbol, "unit": unit, "usual": usual, "range": {"min": low, "max": high}, "ask": ask, "symbol": symbol, "scale": scale}

        warmth, damp = one("celsius", "°C", 1.0, 15.0, 35.0, 25.0), one("percent", "%", 100.0, 0.1, 0.95, 0.45)
        bench = script.Bench(self.plan, self.station())
        for a, answers, wanted in (
            (warmth, ["23.5"], 23.5), (warmth, ["23,5 °C"], 23.5), (warmth, ["23.5C"], 23.5), (warmth, ["２３．５℃"], 23.5),
            (damp, ["45"], 0.45), (damp, ["45 %"], 0.45), (damp, ["45％"], 0.45),
            # Outside of what the test holds for, among them degrees of Fahrenheit and a share.
            (warmth, ["75", "OL", "-5", "24"], 24.0), (damp, ["0.45", "?", "wet", "45"], 0.45),
            (warmth, [""], None),
        ):
            with self.typing(*answers):
                self.assertEqual(bench.measure_around(a, None), wanted, answers)
        with self.typing(""):
            self.assertEqual(bench.measure_around(warmth, 22.0), 22.0)

    def test_a_number_that_depends_on_two_things(self):
        self.plan.around = [{"usual": 25.0}, {"usual": 0.5}]
        self.plan.compared = {(0, 0): {"range": {"min": 1.0, "max": 2.0}, "slopes": [0.1, 10.0]}, (0, 1): {"range": {"min": 1.0, "max": 2.0}, "slopes": [0.0, 1.0]}}
        near, on = self.plan.near(0, 0, [35.0, 0.6])
        self.assertAlmostEqual(near["min"], 3.0)
        self.assertAlmostEqual(near["max"], 4.0)
        self.assertEqual(on, [0, 1])
        # Without one of the two nobody can tell; the other number does not need it.
        self.assertIsNone(self.plan.near(0, 0, [None, 0.6]))
        self.assertEqual(self.plan.near(0, 1, [None, 0.5]), ({"min": 1.0, "max": 2.0}, [1]))

    # ------------------------------------------------------------ once more

    def retest(self, serials, gone=0):
        """Tests these boards with a plan that measures an empty chip. The cable comes off
        so many times once the firmware is there."""
        amps = {"do": "measure_supply_amps", "min": 0.0002, "max": 0.0012}
        self.plan.actions = [{"do": "power", "net": 0, "volts": 5.0, "limit_amps": 0.05}, amps, {"do": "flash"}, {"do": "send", "text": "up"}]
        self.plan.steps = [{"name": a["do"], "action": a} for a in self.plan.actions]
        self.plan.flash_step = 2

        class Jig(script.Bench):
            has_firmware = set()
            gone = 0

            def new_board(self, serial):
                self.board = serial

            def power(self, a, step):
                return True

            def power_off(self):
                return True

            def read(self, a, step):
                return (0.0026 if self.board in self.has_firmware else 0.0008), True

            def flash(self, a, step):
                self.has_firmware.add(self.board)
                return True, ""

            def heard(self):
                return ""

            def send(self, text, then=()):
                if self.gone:
                    self.gone -= 1
                    raise script.CableGone("gone")

        station = self.station()
        jig = Jig(self.plan, station)
        jig.gone = gone
        with mock.patch.object(script.time, "sleep"):
            return [script.test_board(self.plan, jig, station, serial) for serial in serials]

    def test_a_good_board_once_more(self):
        """A chip that works takes more than an empty one."""
        with self.typing():
            self.assertEqual(self.retest(["1", "2", "1", "1"]), [True] * 4)
        self.assertEqual(self.screen.getvalue().count("Left out"), 2)

    def test_the_cable_comes_off_after_the_firmware(self):
        with self.typing("", ""):
            self.assertEqual(self.retest(["1"], gone=2), [True])

    # ------------------------------------------------------------ ports

    def test_the_only_port_does_not_open(self):
        """Somebody else has it open. The operator closes that, and says so."""
        tries = []

        def open_port(name, baud):
            tries.append(name)
            if len(tries) == 1:
                raise OSError("busy")
            return Port(name, baud)

        bench = script.Bench(self.plan, self.station())
        with mock.patch.object(script, "open_port", open_port), mock.patch.object(script, "list_ports", lambda: ["COM5"]):
            with self.typing("1"):
                bench.connect()
        bench.close()
        self.assertEqual(tries, ["COM5", "COM5"])
        self.assertEqual(self.screen.getvalue().count("I cannot open COM5: busy"), 1)
        self.assertIn("Which serial port", self.screen.getvalue(), "it tries again and asks nobody")

    def test_ports_in_the_order_of_their_numbers(self):
        names = ["COM10", "COM3", "COM21"]
        self.assertEqual(sorted(names, key=script.by_number), ["COM3", "COM10", "COM21"])

    # ------------------------------------------------------------ what people type

    def test_numbers_from_an_input_method(self):
        for typed, value in (("３．３", 3.3), ("3。3", 3.3), ("４７ｋ", 47e3), ("4.7ｋ", 4700.0), ("ＯＬ", float("inf")), ("4.7 kΩ", 4700.0)):
            self.assertAlmostEqual(script.number(typed, 1.0), value, msg=typed)

    def test_a_comma_that_may_mean_two_things(self):
        for typed in ("1,200", "12,500 V", "１，２００"):
            self.assertRaises(ValueError, script.number, typed, 1.0)
        for typed, value in (("3,3", 3.3), ("0,125", 0.125), ("4,70k", 4700.0), ("1.200", 1.2)):
            self.assertAlmostEqual(script.number(typed, 1.0), value, msg=typed)
        with self.typing("1,200", "1200"):
            self.assertEqual(script.Bench(self.plan, self.station()).type_number("?", 1.0), 1200.0)
        self.assertIn("may mean two numbers", self.screen.getvalue())

    def test_answers_from_an_input_method(self):
        with self.typing("ｙ", "Ｎ", "ｓｔｏｐ"):
            self.assertEqual((script.yes("?"), script.yes("?")), (True, False))
            self.assertRaises(script.Stop, script.yes, "?")

    def test_a_number_of_a_board_from_an_input_method(self):
        with self.typing("Ａ－１２"):
            self.assertEqual(script.ask_serial(self.station()), "A-12")

    def test_a_meter_that_is_a_little_off(self):
        a = {"do": "measure_volts", "net": 0, "min": -0.1, "max": 0.1}
        bench = script.Bench(self.plan, self.station())
        with self.typing("-0.01"):
            self.assertEqual(bench.read(a, 0), (-0.01, False))

    # ------------------------------------------------------------ the list

    def done(self):
        test = script.Test(self.plan, Line(), "1")
        test.readings = {0: "T=22.5 V=3.30"}
        return test

    def test_stop_at_a_question_between_two_boards(self):
        station = self.station()
        station.write(self.done(), "PASS", None, 1.0)
        with self.typing("1", "stop", "2"):
            self.assertEqual(script.ask_serial(station), "2")

    def test_no_answer_loses_a_result(self):
        """A spreadsheet has the list open."""
        station, tries, plain = self.station(), [], open

        def busy(path, *how, **more):
            if path == station.results and how[:1] == ("a",):
                tries.append(path)
                if len(tries) == 1:
                    raise PermissionError("in use")
            return plain(path, *how, **more)

        with self.typing("stop"), mock.patch("builtins.open", busy):
            station.write(self.done(), "FAIL", (0, "it is bad"), 1.0)
        self.assertEqual(station.before("1")[2], "FAIL")

    def test_a_list_that_a_spreadsheet_has_saved(self):
        """In the encoding of a Chinese Windows, and with what noise left in it."""
        station = self.station()
        station.write(self.done(), "FAIL", (0, "电压不对"), 1.0)
        with open(station.results, encoding="utf-8-sig", newline="") as f:
            text = f.read()
        for data in (text.encode("gbk"), text.replace("22.5", "\x0022.5").encode("utf-8-sig")):
            with open(station.results, "wb") as f:
                f.write(data)
            again = self.station()
            self.assertEqual((again.results, again.before("1")[2], again.next_serial()), (station.results, "FAIL", "2"))

    def test_a_folder_that_cannot_be_written(self):
        """Another program holds the file for a moment, or nobody may write there."""
        station, plain, tries = self.station(), os.replace, []

        def held(*paths):
            tries.append(paths)
            if len(tries) < 3:
                raise PermissionError("in use")
            plain(*paths)

        with mock.patch("os.replace", held):
            station.begin("1")
        self.assertEqual(script.Station.load(station.unfinished_path)["serial"], "1")
        with mock.patch("os.replace", mock.Mock(side_effect=PermissionError("not allowed"))):
            self.assertRaises(script.Problem, station.begin, "2")

    # ------------------------------------------------------------ practice

    def test_a_good_board_of_the_practice_is_good(self):
        """However narrow the limits are."""
        for low, high in ((3.26, 3.29), (0.041, 0.049), (-0.52, -0.51), (1200, 1300)):
            action = dict(LINE, text="V={}", numbers=[{"min": low, "max": high}])
            bench = script.PracticeBench(self.plan, self.station(), "1")
            bench.expecting(action, 0)
            (value,), _, _ = script.search("V={}", 1, bench.heard())
            self.assertTrue(low <= value <= high, "%s in %s..%s" % (value, low, high))

    def test_what_the_jig_cannot_feel(self):
        def reminded(unfelt):
            said = io.StringIO()
            with contextlib.redirect_stdout(said):
                script.remind(mock.Mock(data={"unfelt": unfelt}))
            return said.getvalue()

        link = {"plug": "J2 (link)", "contacts": ["P1", "P4"], "turns": False}
        usb = {"plug": "J1 (usb.j)", "contacts": ["VBUS", "CC1"], "turns": True}
        self.assertEqual(reminded([]), "")
        self.assertIn("  - J2 (link): P1, P4\n", reminded([link]))
        self.assertNotIn("both ways", reminded([link]))
        self.assertIn("Into J1 (usb.j) both ways round", reminded([link, usb]))

    def test_one_firmware_for_each_controller(self):
        os.makedirs(os.path.join(self.folder.name, "firmware"))
        test = os.path.join(self.folder.name, "test")
        os.makedirs(test)
        steps = []
        for chip, tool in (("hub", None), ("radio", "other --chip radio {image}")):
            image = "firmware/%s.bin" % chip
            with open(os.path.join(self.folder.name, image), "wb") as f:
                f.write(chip.encode())
            steps.append({"action": {"do": "flash", "net": 0, "image": image, "sha256": hashlib.sha256(chip.encode()).hexdigest()}})
            if tool:
                steps[-1]["action"]["tool"] = tool
        text = {"format": script.FORMAT, "steps": steps, "nets": ["SWIO"], "probes": [], "ground": 0, "tool": "wlink flash {image}"}
        with open(os.path.join(test, "plan.json"), "w") as f:
            json.dump(text, f)
        plan = script.Plan(test)
        self.assertEqual([os.path.basename(plan.images[a["image"]]) for a in plan.actions], ["hub.bin", "radio.bin"])
        # A station remembers a tool of its own for the chip that needs another.
        self.assertEqual(plan.command(plan.actions[0]), ("wlink flash {image}", "flash"))
        self.assertEqual(plan.command(plan.actions[1]), ("other --chip radio {image}", "flash other"))
        # Swapped files are noticed.
        with open(plan.images["firmware/radio.bin"], "wb") as f:
            f.write(b"hub")
        with self.assertRaises(script.Problem):
            script.Plan(test)


if __name__ == "__main__":
    unittest.main()
