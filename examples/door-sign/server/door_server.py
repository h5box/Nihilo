#!/usr/bin/env python3
"""The program that the signs ask for their pages. It needs nothing but Python 3.9 and reads one calendar file per room.

    door_server.py rooms.ini [--port 8023] [--list]

rooms.ini:

    [7]                     ; the number that the sign was given with `sign 7`
    room = Aurora
    calendar = aurora.ics   ; an iCalendar file, beside rooms.ini, that another program keeps up to date
    bookings = aurora.csv   ; what people book at the sign itself: start,end,title in local time; made when needed

Times of a calendar that name a zone are taken for those of this computer.

A sign connects, says `sign NUMBER MILLIVOLTSmV [left|right]` and gets lines: room, busy, title, below, next, left, right, wait, end.
Whoever is in the network can ask and press. Meetings that repeat are not worked out: let the calendar export them one by one.
"""
import argparse
import configparser
import csv
import datetime as dt
import pathlib
import socketserver
import sys
import threading

NIGHT = 6 * 3600  # seconds after which a sign asks at the latest
BOOKED = dt.timedelta(minutes=30)


def moment(value, parameters):
    """A DTSTART or DTEND as local time without a zone, or None for a whole day."""
    if "VALUE=DATE" in parameters or "T" not in value:
        return None
    when = dt.datetime.strptime(value.rstrip("Z"), "%Y%m%dT%H%M%S")
    if value.endswith("Z"):
        return when.replace(tzinfo=dt.timezone.utc).astimezone().replace(tzinfo=None)
    return when


def calendar(text):
    """(start, end, title) of each event of an iCalendar file that has a time of day."""
    lines = []
    for line in text.replace("\r\n", "\n").split("\n"):
        if line[:1] in (" ", "\t") and lines:
            lines[-1] += line[1:]
        else:
            lines.append(line)
    events, event = [], None
    for line in lines:
        name, _, value = line.partition(":")
        name, _, parameters = name.partition(";")
        if line == "BEGIN:VEVENT":
            event = {}
        elif line == "END:VEVENT" and event is not None:
            if event.get("DTSTART") and event.get("DTEND") and event.get("STATUS") != "CANCELLED":
                events.append((event["DTSTART"], event["DTEND"], event.get("SUMMARY", "Meeting")))
            event = None
        elif event is not None and name in ("DTSTART", "DTEND"):
            event[name] = moment(value, parameters)
        elif event is not None and name in ("SUMMARY", "STATUS"):
            event[name] = value.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\\\", "\\")
    return events


class Room:
    def __init__(self, number, section, directory):
        self.number = number
        self.name = section["room"]
        self.calendar = directory / section["calendar"] if "calendar" in section else None
        self.bookings = directory / section["bookings"] if "bookings" in section else None
        self.lock = threading.Lock()

    def meetings(self):
        found = []
        if self.calendar and self.calendar.exists():
            found += calendar(self.calendar.read_text(encoding="utf-8"))
        return sorted(found + self.booked())

    def booked(self):
        if not self.bookings or not self.bookings.exists():
            return []
        with self.bookings.open(newline="", encoding="utf-8") as file:
            rows = [row for row in csv.reader(file) if len(row) == 3]
        return [(dt.datetime.fromisoformat(a), dt.datetime.fromisoformat(b), title) for a, b, title in rows]

    def keep(self, rows):
        draft = self.bookings.with_suffix(".new")
        with draft.open("w", newline="", encoding="utf-8") as file:
            csv.writer(file).writerows([a.isoformat(), b.isoformat(), title] for a, b, title in rows)
        draft.replace(self.bookings)

    def press(self, button, now):
        """left: half an hour for whoever stands there, or half an hour more; right: the end of what was booked here."""
        if not self.bookings:
            return
        rows, all_of_them = self.booked(), self.meetings()
        current = [m for m in rows if m[0] <= now < m[1]]
        if button == "right" and current:
            rows = [(a, now if (a, b, t) in current else b, t) for a, b, t in rows]
        elif button == "left":
            running = [m[1] for m in all_of_them if m[0] <= now < m[1]]
            if running and not current:
                return
            begin = max(running) if running else now
            following = [m[0] for m in all_of_them if m[0] >= begin]
            end = min([begin + BOOKED] + following)
            if end <= begin:
                return
            if current:
                rows = [(a, end if (a, b, t) in current else b, t) for a, b, t in rows]
            else:
                rows.append((now, end, "Booked at the door"))
        self.keep(rows)

    def page(self, now):
        meetings = self.meetings()
        running = [m for m in meetings if m[0] <= now < m[1]]
        later = [m for m in meetings if m[0] > now and m[0].date() == now.date()]
        here = [m for m in self.booked() if m[0] <= now < m[1]]
        lines = ["room " + self.name]
        if running:
            until = max(m[1] for m in running)
            lines += ["busy", "title " + running[0][2], "below until " + until.strftime("%H:%M")]
            if here:
                lines += ["left 30 min more", "right End now"]
        else:
            lines += ["title Free", "below " + ("until " + later[0][0].strftime("%H:%M") if later else "for the rest of the day")]
            if self.bookings:
                lines.append("left Book 30 min")
        if later:
            lines.append("next " + later[0][0].strftime("%H:%M") + "  " + later[0][2])
        changes = [t for m in meetings for t in m[:2] if t > now]
        midnight = dt.datetime.combine(now.date() + dt.timedelta(days=1), dt.time())
        seconds = (min(changes + [midnight]) - now).total_seconds()
        # Two seconds behind the change. The clock of a sign is some 1 % off: it asks early and then once more.
        wait = seconds + 2 if seconds < 900 else min(seconds * 0.98, NIGHT)
        # An ordinary letter for what would end a line
        lines = [" ".join(line.split("\n")) for line in lines]
        return "\n".join(lines + [f"wait {max(60, round(wait))}", "end", ""]).encode()


class Visit(socketserver.StreamRequestHandler):
    timeout = 10

    def handle(self):
        try:
            words = self.rfile.readline(100).decode("ascii", "replace").split()
        except OSError:
            return
        if len(words) < 2 or words[0] != "sign" or words[1] not in self.server.rooms:
            print("not a sign that rooms.ini knows:", self.client_address[0], file=sys.stderr)
            return
        room = self.server.rooms[words[1]]
        now = dt.datetime.now().replace(microsecond=0)
        with room.lock:
            if words[-1] in ("left", "right"):
                room.press(words[-1], now)
            page = room.page(now)
        self.wfile.write(page)
        print(now, "sign", *words[1:], flush=True)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def rooms(path):
    settings = configparser.ConfigParser(inline_comment_prefixes=(";",))
    settings.read_string(path.read_text(encoding="utf-8"))
    return {number: Room(number, settings[number], path.parent) for number in settings.sections()}


def main():
    options = argparse.ArgumentParser(description="Gives the signs at the doors their pages.")
    options.add_argument("rooms", type=pathlib.Path)
    options.add_argument("--port", type=int, default=8023)
    options.add_argument("--list", action="store_true", help="print the page of each room and end")
    given = options.parse_args()
    known = rooms(given.rooms)
    if given.list:
        for room in known.values():
            sys.stdout.write(room.page(dt.datetime.now()).decode())
        return
    with Server(("", given.port), Visit) as server:
        server.rooms = known
        server.serve_forever()


if __name__ == "__main__":
    main()
