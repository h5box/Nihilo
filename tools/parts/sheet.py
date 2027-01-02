"""What a datasheet says, read from the tables of one part: `source pins limits values case lands .csv`.

Two spellings are taken: a form as somebody filled it in (a column `unit`, a column `case`) and what a comparison of two
forms leaves (the unit behind the number, `?` where the two did not agree). A number that is asked for and stands there as `?`
is `Open`, one that is not there `Missing`: neither is ever guessed."""

import csv
import os
import re

PREFIX = {"": 1.0, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3, "k": 1e3, "M": 1e6, "G": 1e9}
BASE = {"Ah": 1.0, "g": 1.0, "N": 1.0, "gf": 9.80665e-3, "kgf": 9.80665, "V": 1.0, "A": 1.0, "W": 1.0, "ohm": 1.0, "F": 1.0, "H": 1.0, "Hz": 1.0, "s": 1.0, "S": 1.0, "C": 1.0, "K": 1.0, "x": 1.0, "%": 0.01,
        "Nm": 1.0, "AWG": 1.0, "A2s": 1.0, "mm2": 1.0, "xVCC": 1.0, "ppm": 1.0, "deg": 1.0, "bit": 1.0, "T": 1.0, "G": 1e-4, "bps": 1.0, "rpm": 1.0, "kgm2": 1.0, "gcm2": 1e-7}
NUMBER = re.compile(r"([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)\s*(.*)")


class Trouble(Exception):
    """Why no package is written. All of them are collected before anybody is told."""


class Open(Trouble):
    pass


class Missing(Trouble):
    pass


class Told(dict):
    """The conditions of a line. One that nobody has agreed on is only in the way of whoever asks for it."""

    def __init__(self, item, pairs):
        super().__init__(pairs)
        self.item = item

    def __getitem__(self, key):
        return self.get(key)

    def get(self, key, default=None):
        text = super().get(key, default)
        if text == "?":
            raise Open("%s, at which %s it holds" % (self.item, key))
        return text


class Line:
    """The numbers of an item, None for an end that is not there; one that is open is so for whoever asks for it."""

    def __init__(self, item, cells, condition, page):
        self.item, self.cells, self.condition, self.page = item, cells, condition, page

    def end(self, i):
        if self.cells[i] == "?":
            raise Open("%s, its %s number" % (self.item, ("least", "typical", "most")[i]))
        return self.cells[i]

    least = property(lambda self: self.end(0))
    typical = property(lambda self: self.end(1))
    most = property(lambda self: self.end(2))


def scale(unit):
    """To the unit without prefix; millimetres stay millimetres, inches become some, and nC is a charge, not a temperature."""
    if unit in ("mm", ""):
        return 1.0
    if unit == "in":
        return 25.4
    if unit in ("pC", "nC", "uC"):
        return PREFIX[unit[0]]
    size = 1.0
    for place, word in enumerate(unit.split("/")):
        one = BASE.get(word)
        if one is None and word[:1] in PREFIX and word[1:] in BASE:
            one = PREFIX[word[:1]] * BASE[word[1:]]
        if one is None:
            raise Trouble("nobody knows the unit `%s`" % unit)
        size *= one if place == 0 else 1.0 / one
    return size


def split(text):
    """`17mohm` as ("17", "mohm"); None for a word."""
    found = NUMBER.fullmatch(text.strip())
    return (found.group(1), found.group(2)) if found else None


def number(text):
    found = split(text)
    if found is None:
        raise Trouble("`%s` is no number" % text)
    # Nine digits hide the rounding of the conversion.
    return float("%.9g" % (float(found[0]) * scale(found[1])))


def ends(text):
    """Both ends of `1mA..250mA`, or the same twice; the unit may stand at the second alone. None for an end that is open."""
    if ".." not in text:
        return number(text), number(text)
    low, high = text.split("..", 1)
    if split(low) and not split(low)[1] and split(high):
        low += split(high)[1]
    return tuple(number(end) if split(end) else None for end in (low, high))


def table(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8", newline="") as file:
        rows = [[cell.strip() for cell in row] for row in csv.reader(file) if row and not row[0].startswith("#")]
    return [dict(zip(rows[0], row)) for row in rows[1:]]


def conditions(text):
    return dict(word.split("=", 1) for word in text.split(";")[0].split() if "=" in word)


def spelled(name):
    """A name of a pin as the language takes it: `IN+` is `INP`, `EN/UVLO` is `EN_UVLO`, and `IN-2` is `IN2N`."""
    # A sign in the middle would be a mere stroke, and both inputs had one name.
    name = re.sub(r"^(\w*IN)([-+])_?([A-D1-4])$", r"\1\3\2", name)
    name = re.sub(r"\+$|\+(?= )", "P", re.sub(r"-$|-(?= )", "N", name))
    name = re.sub(r"[^A-Za-z0-9]+", "_", re.sub(r"^\+", "P", re.sub(r"^-", "N", name))).strip("_")
    return name or "NC"


# What a line of lands.csv has, for a part whose readers had none.
LANDS = ("part", "pad", "x", "y", "width", "height", "drill", "page")


def fill(rows, entry):
    """Puts what was looked up into the one row that it is about."""
    # A `|` is a blank inside a cell: `condition=vcc=5V|isink=-`.
    asked = [pair.replace("|", " ").split("=", 1) for pair in entry["at"].split() if pair != "+"]
    if entry["at"].startswith("+ ") and not any(all(row.get(column) == value for column, value in asked) for row in rows):
        # A line that the form did not ask for when the readers read.
        rows.append({**dict.fromkeys(rows[0] if rows else LANDS, "-"), "part": "all", **dict(asked)})
    found = [row for row in rows if all(row.get(column) == value for column, value in asked)]
    if len(found) != 1:
        raise Trouble("looked-up.csv: %d rows are `%s`" % (len(found), entry["at"]))
    for column, value in (pair.replace("|", " ").split("=", 1) for pair in entry["is"].split()):
        wrong, arrow, right = value.partition("->")
        if arrow:
            # Two readers agree, and the document has it otherwise for some of the pieces.
            if found[0].get(column) not in (wrong, right):
                raise Trouble("looked-up.csv: `%s` has %s, not %s" % (entry["at"], found[0].get(column, "no column " + column), wrong))
            value = right
        elif found[0].get(column) not in ("?", "-", "", value):
            raise Trouble("looked-up.csv: `%s` has %s already, not %s" % (entry["at"], found[0].get(column, "no column " + column), value))
        if found[0][column] != value:
            found[0].update({column: value, "page": entry["page"]})


LOOKED_UP = table(os.path.join(os.path.dirname(os.path.abspath(__file__)), "looked-up.csv"))


class Sheet:
    """The tables of one directory."""

    def __init__(self, home):
        self.home, self.name = home, os.path.basename(os.path.normpath(home))
        self.family = os.path.basename(os.path.dirname(os.path.normpath(home)))
        self.tables = {name: table(os.path.join(home, name + ".csv")) for name in "source pins limits values case lands".split()}
        # What only one person has read so far: (item, page).
        self.once = {}
        if self.family == "relay":
            # Omron parts the voltage of the coil by a blank, for which the tables have a stroke: `G5Q-1A DC5` is what one orders.
            for rows in self.tables.values():
                for row in rows:
                    for column in ("part", "value"):
                        if column in row:
                            row[column] = re.sub(r"_(?=DC\d)", " ", row[column])
        for entry in LOOKED_UP:
            if entry["sheet"] == self.family + "/" + self.name:
                fill(self.tables[entry["table"]], entry)
                if entry.get("read") == "once":
                    item = {"lands": "the pads on the board", "pins": "a pin"}.get(entry["table"]) or re.search(r"(?:item|what)=(\S+)", entry["at"]).group(1)
                    self.once.setdefault((item, entry["page"]))
        # A line that is no pad of its own: a lead cut short in front of a tab, or the tab once more under another name.
        self.tables["pins"] = [row for row in self.tables["pins"] if row["kind"] != "cut"]
        for row in self.tables["values"] + self.tables["case"]:
            for end in ("least", "typical", "most"):
                if row.get("unit", "-") not in ("-", "") and split(row[end]) and not split(row[end])[1]:
                    row[end] += row["unit"]
        self.about = {row["item"]: row["value"] for row in self.tables["source"] if row["item"] != "number"}
        self.numbers = [row for row in self.tables["source"] if row["item"] == "number"]
        if not self.numbers:
            raise Missing("source.csv names no order number")
        self.numbers = [row for row in self.numbers if row["value"] != "?"]
        if not self.numbers:
            raise Open("the order number")

    def open_cells(self):
        """What nobody has agreed on, whether it is needed or not."""
        return ["%s.csv: %s" % (name, row.get("item") or row.get("what") or row.get("pad"))
                for name, rows in sorted(self.tables.items()) for row in rows
                if any(isinstance(cell, str) and re.search(r"(^|=)\?", cell) for cell in row.values())]


def standing(product):
    """Whether it stands on three leads in a row along x, as a TO-220 does, for which the document draws no lands. Its tab is in the air."""
    if not (product.size("leads_down") and product.size("pitch") and product.size("pads") in (3, 4) and not product.of("lands") and not product.size("land_length") and not product.size("span")):
        return False
    named = {row["pad"]: row["name"] for row in product.of("pins")}
    return "EP" in named or named.get("4", named.get("2")) == named.get("2")


def soldered(product, pads):
    """The pads that are at the board."""
    return [pad for pad in pads if pad in ("1", "2", "3")] if standing(product) else pads


def beside_tab(product):
    """The lands of a case whose tab has a land of its own, larger than the metal below it, from the sizes that the drawing has: two
    leads on the left and the tab on the right. The lead between them is cut off."""
    pads = {row["pad"]: row["page"] if "page" in row else "-" for row in product.of("pins")}
    sizes = [product.size(item) for item in ("pitch", "land_inner", "land_length", "land_width", "land_tab_length", "land_tab_width")]
    if set(pads) != {"1", "3", "EP"} or None in sizes:
        return []
    pitch, inner, length, width, deep, wide = sizes
    out, tab = -(inner + length) / 2, (inner + deep) / 2
    return [dict(part="all", pad=pad, x=plain(x), y=plain(y), width=plain(w), height=plain(h), drill="-", page="-") for pad, x, y, w, h in (
        ("1", out, pitch, length, width), ("3", out, -pitch, length, width), ("EP", tab, 0.0, deep, wide))]


class Product:
    """What the tables say of one order number; `kind` is `n` or `p` in a case with two different transistors."""

    def __init__(self, sheet, row, kind=""):
        self.sheet, self.row, self.number, self.case_name = sheet, row, row["value"], row.get("case", "-")
        self.who = {"all", "", self.number} | ({self.number + ":" + kind, "all:" + kind} if kind else set())
        # The names of the pins as the document has them.
        self.raw = {}
        # Names that the C of a model wants for pins which the document spells another way.
        self.known = ()
        # What one chooses with this order number; whoever asks for it takes it out of `unused`.
        self.differs = dict(pair.split("=", 1) for pair in row.get("differs", "-").split() if "=" in pair)
        if "?" in row.get("differs", "-") or self.case_name == "?":
            raise Open("what %s differs in" % self.number if self.case_name != "?" else "the case of " + self.number)
        self.unused = row.setdefault("unused", set(self.differs))

    def of(self, name):
        rows = self.sheet.tables[name]
        if name in ("case", "lands") and rows and "case" in rows[0]:
            return [row for row in rows if row["case"] == self.case_name]
        rows = [row for row in rows if row.get("part", "all") in self.who]
        return rows if rows or name != "lands" else beside_tab(self)

    @staticmethod
    def told(text, what):
        if text == "?":
            raise Open(what)
        return None if text in ("-", "") else text

    def lines(self, item):
        """All lines of an item that say something."""
        out, own = [], False
        for row in self.of("values"):
            if row["item"] != item:
                continue
            own = own or row.get("part") == self.number
            cells = [None if row[end] in ("-", "") else row[end] for end in ("least", "typical", "most")]
            if any(cells):
                if row["condition"].strip() == "?":
                    raise Open(item + ", at what it holds")
                out.append(Line(item, cells, Told(item, conditions(row["condition"])), row["page"]))
        if item in self.differs:
            self.unused.discard(item)
            if own and out:
                # The table has lines for this very number, which say the same and more.
                return out
            line = out[0] if out else Line(item, [None, None, None], Told(item, {}), "-")
            low, dots, high = self.differs[item].partition("..")
            return [Line(item, [low, None, high] if dots else [line.cells[0], low, line.cells[2]], line.condition, line.page)]
        return out

    def text(self, item, end="typical", default=None):
        lines = self.lines(item)
        return (getattr(lines[0], end) if lines else None) or default

    def value(self, item, order=("typical", "most", "least"), default=None):
        """The first of these ends that the document has, as a number."""
        for line in self.lines(item)[:1]:
            for end in order:
                if getattr(line, end) and split(getattr(line, end)):
                    return number(getattr(line, end))
        return default

    def need(self, item, order=("typical", "most", "least")):
        found = self.value(item, order)
        if found is None:
            raise Missing(item)
        return found

    def limit(self, what, pin="", top=False):
        """(low, high, page) as they are written, None for an end that is not there. `top`: nobody asks for the low one."""
        if not pin and what in self.differs:
            self.unused.discard(what)
            return None, self.differs[what], self.row.get("page", "-")
        for row in self.of("limits"):
            names, raw = row["pin"].split(), self.raw.get(pin, pin)
            if row["what"] == what and (" %s " % raw in " %s " % row["pin"] if pin else not names or names == ["*"]) or (
                    row["what"] == what and pin and any(n[-1] == "*" and raw.startswith(n[:-1]) for n in names)):
                where = (what + " " + pin).strip()
                return None if top else self.told(row["low"], where), self.told(row["high"], where), row["page"]
        return None, None, "-"

    def high(self, what):
        text = self.limit(what)[1]
        return None if text is None else number(text)

    def named(self, name):
        """The name of a pin as the language takes it, and as the model has it: `nOE` is its OE, `TxD` its TXD, `VOUT` its OUT."""
        name = spelled(name)
        tries = [name, name.upper(), re.sub("^([0-9]*)n(?=[A-Z])", r"\1", name), "OUT" if name == "VOUT" else name]
        return next((one for one in tries if one in self.known), name)

    def pins(self, known=()):
        """(name, kind, pads) in the order of the pads; one line for all pads of a name. `known`: names that the model wants."""
        self.known = known
        out = {}
        for row in self.of("pins"):
            name, kind, pad = (self.told(row[c], "pins") or "NC" for c in ("name", "kind", "pad"))
            self.raw[self.named(name)], name = name, self.named(name)
            key = name if kind != "no-connect" else name + "@" + pad
            if pad not in soldered(self, [pad]):
                # The tab of a case that stands on its leads.
                continue
            out.setdefault(key, (name, kind, []))[2].append(pad)
        if not out:
            raise Missing("pins.csv")
        # Several pads without a function are pins of their own, and no two pins have one name.
        idle = [key for key in out if out[key][1] == "no-connect" and out[key][0] == "NC"]
        numbered = {key: "NC%d" % (i + 1) for i, key in enumerate(idle)} if len(idle) > 1 else {}
        self.raw.update((name, "NC") for name in numbered.values())
        return [(numbered.get(key, name), kind, pads) for key, (name, kind, pads) in out.items()]

    def called(self, pins, **names):
        """The pins with the names that a model knows, where the document has another one for the same: `EN=("ON_OFF",)`. (pins, notes)"""
        has, change = {name for name, _, _ in pins}, {}
        for wanted, others in names.items():
            other = next((one for one in others if one in has), None)
            if other and wanted not in has:
                change[other] = wanted
                self.raw[wanted] = self.raw[other]
        return ([(change.get(name, name), kind, pads) for name, kind, pads in pins],
                ["%s is what the document calls %s." % (new, self.raw[old]) for old, new in change.items()])

    def size(self, item, order=("typical", "middle")):
        """A dimension of the case in millimetres."""
        for row in self.of("case"):
            if row["item"] == item:
                least, typical, most = (self.told(row[end], "case " + item) for end in ("least", "typical", "most"))
                for what in order:
                    if what == "typical" and typical:
                        return number(typical)
                    if what == "middle" and least and most:
                        return round((number(least) + number(most)) / 2, 4)
                    if what == "most" and (most or typical or least):
                        return number(most or typical or least)
                return number(typical or most or least) if typical or most or least else None
        return None

    def reach(self, item):
        """A dimension with its tolerance, `2.6mm..3mm`; None if it is not drawn."""
        for row in self.of("case"):
            if row["item"] == item:
                least, typical, most = (self.told(row[end], "case " + item) for end in ("least", "typical", "most"))
                if not (least or typical or most):
                    return None
                low, high = number(least or typical or most), number(most or typical or least)
                return "%smm..%smm" % (plain(low), plain(high)) if low != high else "%smm" % plain(low)
        return None


def plain(value, digits=6):
    """The shortest way to write a number."""
    text = "%.*g" % (digits, value + 0.0)
    if "e" in text and 1e-4 <= abs(value) < 1e7:
        text = ("%f" % value).rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def si(value, unit, digits=3):
    """`0.0173, "ohm"` as `17.3mohm`."""
    value = float("%.*g" % (digits, value))
    if value == 0:
        return "0" + unit
    for prefix in ("G", "M", "k", "", "m", "u", "n", "p"):
        if abs(value) >= PREFIX[prefix] * 0.9999999 and not (unit in ("V", "A", "W", "F", "s") and PREFIX[prefix] > 1):
            return plain(value / PREFIX[prefix], digits) + prefix + unit
    return plain(value * 1e12, digits) + "p" + unit
