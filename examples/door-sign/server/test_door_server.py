"""python3 -m unittest, in this directory."""
import datetime as dt
import pathlib
import socket
import tempfile
import threading
import unittest

import door_server as d

ICS = """BEGIN:VCALENDAR\r
BEGIN:VEVENT\r
DTSTART;TZID=Europe/Berlin:20270104T130000\r
DTEND;TZID=Europe/Berlin:20270104T143000\r
SUMMARY:Design review\\, part\r
  two\r
END:VEVENT\r
BEGIN:VEVENT\r
DTSTART;VALUE=DATE:20270104\r
DTEND;VALUE=DATE:20270105\r
SUMMARY:Holiday\r
END:VEVENT\r
BEGIN:VEVENT\r
DTSTART:20270104T150000\r
DTEND:20270104T160000\r
SUMMARY:Budget\r
END:VEVENT\r
END:VCALENDAR\r
"""


def at(hour, minute=0):
    return dt.datetime(2027, 1, 4, hour, minute)


class Pages(unittest.TestCase):
    def setUp(self):
        self.place = tempfile.TemporaryDirectory()
        self.addCleanup(self.place.cleanup)
        path = pathlib.Path(self.place.name)
        (path / "a.ics").write_text(ICS, encoding="utf-8", newline="")
        (path / "rooms.ini").write_text("[7]\nroom = Aurora ; one\ncalendar = a.ics\nbookings = a.csv\n")
        self.rooms = d.rooms(path / "rooms.ini")
        self.room = self.rooms["7"]

    def lines(self, now):
        return self.room.page(now).decode().split("\n")

    def test_free_until_the_first_meeting(self):
        self.assertEqual(self.lines(at(12)), ["room Aurora", "title Free", "below until 13:00", "left Book 30 min",
                                              "next 13:00  Design review, part two", "wait 3528", "end", ""])

    def test_busy_and_nothing_to_press(self):
        self.assertEqual(self.lines(at(14, 20)), ["room Aurora", "busy", "title Design review, part two",
                                                  "below until 14:30", "next 15:00  Budget", "wait 602", "end", ""])

    def test_a_booking_ends_where_the_next_meeting_begins(self):
        self.room.press("left", at(14, 45))
        self.assertIn("below until 15:00", self.lines(at(14, 46)))
        self.assertIn("right End now", self.lines(at(14, 46)))

    def test_longer_and_then_over(self):
        self.room.press("left", at(10))
        self.room.press("left", at(10, 5))
        self.assertIn("below until 11:00", self.lines(at(10, 6)))
        self.room.press("right", at(10, 7))
        self.assertIn("title Free", self.lines(at(10, 7)))

    def test_nobody_at_the_door_ends_a_meeting_of_the_calendar(self):
        self.room.press("right", at(13, 30))
        self.room.press("left", at(13, 30))
        self.assertIn("below until 14:30", self.lines(at(13, 31)))
        self.assertEqual(self.room.booked(), [])

    def test_over_the_network(self):
        with d.Server(("127.0.0.1", 0), d.Visit) as server:
            server.rooms = self.rooms
            threading.Thread(target=server.serve_forever, daemon=True).start()
            with socket.create_connection(server.server_address, 5) as sign:
                sign.sendall(b"sign 7 3920mV left\n")
                page = sign.makefile("rb").read()
            server.shutdown()
        self.assertTrue(page.startswith(b"room Aurora\nbusy\ntitle Booked at the door\n"), page)
        self.assertTrue(page.endswith(b"end\n"))


if __name__ == "__main__":
    unittest.main()
