#!/usr/bin/env python3
"""Checks, compares and scores the forms that forms.md describes and README.md hands out.

    facts.py next READER facts/ [HOW_MANY] what this reader does next, or the next parts for him and his helpers; lays the empty forms there
    facts.py check DIR..                   one line for each fault; exit 1 if there is any
    facts.py compare A B.. [--to DIR]      readers' directories or git refs; writes agreed/, differ.csv, again/NN.csv
    facts.py score READER REGISTRY KNOWN   pins and limits against packages of the registry that were read before

Python 3.8 and nothing but its standard library. The same input gives the same bytes."""

import csv
import io
import os
import re
import subprocess
import sys
import tarfile
from collections import namedtuple
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
# Who reads a block; 11 has the first pair again. Five blocks in a row give all the same load, ten bring everybody together.
PAIRS = ((1, 2), (3, 4), (5, 1), (2, 3), (4, 5), (1, 3), (2, 4), (3, 5), (4, 1), (5, 2))
# The first list ends with block 25. The second one is read by two others, who have it to themselves, and what comes after it by two more.
FIRST_LIST, SECOND_LIST, THIRD_LIST, SECOND_PAIR, THIRD_PAIR = 25, 45, 61, (6, 7), (8, 9)
READERS = tuple(range(1, 10))
HEADS = {
    "source.csv": "item value case ambient packing differs page".split(),
    "pins.csv": "pad name kind".split(),
    "limits.csv": "part what pin low high page".split(),
    "values.csv": "item least typical most unit condition page".split(),
    "case.csv": "case item least typical most unit page".split(),
    "lands.csv": "case pad x y width height drill page".split(),
}
ENDS = ("least", "typical", "most")
SOURCE = "maker title document revision date address sha256 pages".split()
KINDS = "no-connect ground power-in power-out passive open-drain bidir output input analog".split()
# The limits of a pin with the kinds of pins that have to have one. All other limits are those of the part.
PIN_LIMITS = {"absolute": KINDS[2:], "operating": ["power-in"], "max": ["output", "open-drain", "bidir"], "over-supply": []}
LIMIT_UNITS = {"amps": "A", "peak-amps": "A", "max": "A", "watts": "W", "theta-ja": "C/W", "junction": "C", "ambient": "C"}
DRAWN = ("connector", "switch", "relay")  # families whose pads do not stand in equal rows
WORDS = {"missing.csv": ("no-document", "refused", "marked", "other-part", "no-number"), "again.csv": ("corrected", "confirmed", "")}
DIFFER = "part file item A B page_A page_B readers said_A said_B C third decided".split()  # C: the third reading; third: whom it bears out
AGAIN = "part file item said".split()
# Millimetres: two who add up other dimensions of the same drawing are a rounding apart, which no pad notices.
ROOM = 0.0101
# How a cell is written if it is not `-`: by its column, in source.csv by its item.
RULES = dict.fromkeys(("x", "y", "width", "height"), r"-?\d+(\.\d+)?")
RULES.update(kind="|".join(KINDS), page=r"B?[1-9]\d*", drill=r"[\d.]+(x[\d.]+)?", packing=r"(reel|tube|tray|bag|cut|box) \d+")
RULES.update(ambient=r"(-?\d+C)?\.\.(-?\d+C)?", address=r"https://\S+", sha256="[0-9a-f]{64}", pages=r"[1-9]\d*")
PREFIX = {"p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3, "k": 1e3, "M": 1e6, "G": 1e9}
PLAIN = "V A W ohm F H Hz s m g C N Nm Pa J T lm lx cd sr deg bit Ah Wh A2s rpm AWG m2 m3 gm2 dB xVCC Vac Vdc".split()
OTHERS = """x 1 |% 1e-2 |ppm 1e-6 |K 1 C|G 1e-4 T|S 1 A/V|mho 1 A/V|min 60 s|h 3600 s|cm 1e-2 m|in 0.0254 m|mil 2.54e-5 m
mm2 1e-6 m2|cm2 1e-4 m2|l 1e-3 m3|CFM 4.719474432e-4 m3/s|bps 1 bit/s|bar 1e5 Pa|psi 6894.757293 Pa|mmH2O 9.80665 Pa
inH2O 249.08891 Pa|mmHg 133.322387 Pa|gf 9.80665e-3 N|kgf 9.80665 N|Ncm 1e-2 Nm|kgcm 9.80665e-2 Nm|gcm 9.80665e-5 Nm
gcm2 1e-4 gm2|gmm2 1e-6 gm2|pC 1e-12 As|nC 1e-9 As|uC 1e-6 As|dBA 1 dB""".replace("\n", "|").split("|")
# Unit -> the one in which it is compared and the factor that leads there. What a prefix makes is not listed.
UNITS = {name: (name, 1.0) for name in PLAIN}
UNITS.update((name, (base, float(factor))) for name, factor, base in (line.split(" ") for line in OTHERS))
NUMBER = re.compile(r"([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)(.*)")
# Signs that look alike in documents: minus and dash, micro and my, ohm and omega.
ALIKE = {0x2212: "-", 0x2013: "-", 0xB5: "u", 0x3BC: "u", 0x3A9: "ohm", 0x2126: "ohm", 0xB0: "", 0x2103: "C"}


def clean(text):
    return text.translate(ALIKE).strip()


def unit(text):
    """What is measured and the factor to it: `mV/A` is ("V/A", 0.001); None for a unit that nobody knows."""
    kinds, size = [], 1.0
    for place, word in enumerate(clean(text).split("/")):
        base, prefix = (word, 1.0) if word in UNITS else (word[1:], PREFIX.get(word[:1]))
        if prefix is None or base not in UNITS:
            return None
        size *= (prefix * UNITS[base][1]) ** (-1 if place else 1)
        kinds.append(UNITS[base][0])
    # A quotient of two equal units is a plain number: 3 mV/V is 0.3 %.
    return ("" if len(kinds) == 2 and kinds[0] == kinds[1] else "/".join(kinds)), size


def quantity(text):
    """`5500mV` as it is compared, ("V", 5.5); None if this is no number with a known unit."""
    found = NUMBER.fullmatch(clean(text).replace(" ", ""))
    known = unit(found.group(2) or "x") if found else None
    # Nine digits are more than any document has, and fewer than the rounding of the conversion touches.
    return (known[0], float("%.9g" % (float(found.group(1)) * known[1]))) if known else None


def meaning(text):
    """What a cell says, so that two spellings of it are equal: a number, a range or a word; None for nothing."""
    text = clean(text)
    if ".." not in text:
        return None if text in ("-", "") else quantity(text) or text.lower()
    low, high = (end.strip().lower() if quantity(end) is None else quantity(end) for end in text.split("..", 1))
    if low and high and low[0] == "" and high[0] != "":  # `3..5.5V`
        low = quantity(text.split("..", 1)[0] + NUMBER.fullmatch(text.split("..", 1)[1].strip()).group(2)) or low
    return low or None, high or None


def conditions(text):
    """`vin=5V iout=1mA; words` as names with their texts; None if a word before the `;` has no name."""
    words = [word.partition("=") for word in text.split(";")[0].split() if word != "-"]
    return {name.lower(): value for name, _, value in words} if all(name and mark for name, mark, _ in words) else None


def choices(text):
    """The same for `differs`, where a `;` before another `name=` only parts the two."""
    return conditions(re.sub(r";\s*(?=\w+=)", " ", text))


def plain(name):
    """How names of pins are compared: blanks, bars and underlines are nobody's fault, plus and minus are."""
    return re.sub(r"[^A-Z0-9+-]", "", clean(name).upper())


Item = namedtuple("Item", "name units words keys at curve")  # `keys` tell its lines apart, `at` has to be named besides
Form = namedtuple("Form", "takes limits items")
Row = namedtuple("Row", "line cells odd")
# One line as it is compared. `key` begins with what it speaks of; fields: name -> (text, meaning). A name that ends in `=`
# is no number of its own but what one hangs on: it is told only where the two differ.
Line = namedtuple("Line", "key names label coarse fields page")


def read_forms(path=os.path.join(HERE, "forms.md")):
    """The tables of forms.md, the only place where the items stand: the forms by family, and the items of a case."""
    forms, form, kind, case = {}, None, "", {}
    for line in Path(path).read_text("utf-8").splitlines():
        head = re.fullmatch(r"### ([a-z0-9-]+)(?:: ([a-z, -]+))?", line)
        if head:
            form = forms[head.group(1)] = Form((head.group(2) or "").replace(",", " ").split(), [], {})
        elif line.startswith("## "):
            form = Form([], [], case) if "`case.csv`" in line else None
        if form is None or not line.startswith("| "):
            continue
        cells = [cell.strip().strip("`") for cell in line.strip("|").split("|")]
        if cells[0] in ("limit", "item"):
            kind = cells[0]
        elif kind == "limit":
            form.limits.append(cells[0])
        else:
            # `each vgs; id curve 5%`: a line for each vgs, the id has to be named, it is read off a curve.
            at, _, curve = (cells[2] if len(cells) > 3 else "").partition("curve ")
            keys, _, names = at.partition("each ")[2].partition(";") if at[:5] == "each " else ("", "", at)
            words = cells[1].partition("word: ")[2].split()
            units = [] if words or cells[1] == "text" else cells[1].split(", ")
            form.items[cells[0]] = Item(cells[0], units, words, keys.split(), names.split(), float(curve.strip("%") or 0) / 100)
    for form, block in [(form, forms[name]) for form in forms.values() for name in form.takes]:
        form.limits.extend(word for word in block.limits if word not in form.limits)
        form.items.update({name: item for name, item in block.items.items() if name not in form.items})
    return forms, case


FORMS, CASE = read_forms()
# `family/NAME` -> its line of list.csv. Block 0 are the examples, which nobody has to read.
LIST = {row["family"] + "/" + row["name"]: row for row in csv.DictReader(Path(HERE, "list.csv").read_text("utf-8").splitlines())}
# What the owner of the packages reads with somebody of their own. A third reading would find little.
ELSEWHERE = {row["family"] + "/" + row["name"] for row in csv.DictReader(Path(HERE, "elsewhere.csv").read_text("utf-8").splitlines())}
# What two have read, looked at twice and still differ in: `family/NAME` -> who reads it as the third, and which edition.
THIRD = {row["part"]: row for row in csv.DictReader(Path(HERE, "third.csv").read_text("utf-8").splitlines())}
# Where the document of a part has been seen, so that its two readers have one edition.
DOCUMENTS = {row["part"]: row for row in csv.DictReader(Path(HERE, "documents.csv").read_text("utf-8").splitlines())}


def load(where):
    """The forms below a directory, or below `facts/` of a git ref: `family/NAME` -> {file: text}, and what lies beside."""
    texts, parts, beside = {}, {}, {}
    if os.path.isdir(where):
        for path in [os.path.join(folder, name) for folder, _, files in os.walk(where) for name in files]:
            with open(path, "rb") as file:
                texts[os.path.relpath(path, where).replace(os.sep, "/")] = file.read()
    else:
        # From the root of the repository: elsewhere git would look for the same directory inside of facts/.
        words = ["git", "-C", os.path.join(HERE, "..", ".."), "archive", where + ":facts"]
        made = subprocess.run(words, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if made.returncode:
            sys.exit("%s is neither a directory nor a git ref that has facts/: %s" % (where, made.stderr.decode().strip()))
        with tarfile.open(fileobj=io.BytesIO(made.stdout)) as archive:
            texts = {member.name: archive.extractfile(member).read() for member in archive if member.isfile()}
    for path, text in sorted(texts.items()):
        family, _, rest = path.partition("/")
        home = parts.setdefault(family + "/" + rest.split("/")[0], {}) if "/" in rest else beside
        home[rest.partition("/")[2] or path] = text.decode("utf-8", "replace")
    return parts, beside


def table(text):
    """The head and the lines of a CSV. Comments and empty lines are left out; a line of another length is `odd`."""
    rows, head = [], []
    for number, line in enumerate(text.splitlines(), 1):
        if line.strip() and not line.startswith("#"):
            cells = [cell.strip() for cell in next(csv.reader([line]))]
            if head:
                rows.append(Row(number, dict(zip(head, cells + [""] * len(head))), len(cells) != len(head)))
            head = head or cells
    return head, rows


def write(path, rows):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="") as file:
        csv.writer(file, lineterminator="\n").writerows(rows)


class Part:
    """What one reader wrote about one part, and what is wrong with it."""

    def __init__(self, name, files, root=""):
        self.name, self.files, self.root, self.faults, self.rows = name, files, root, [], {}
        self.family = name.split("/")[0]
        self.form = FORMS.get(self.family, Form([], [], {}))
        for file, columns in HEADS.items():
            head, self.rows[file] = table(files.get(file, ""))
            if file in files and head != columns and not (head == ["part"] + columns and file in ("pins.csv", "values.csv")):
                self.fault(file, 1, "stays open: the first line has to be " + ",".join(columns))
                self.rows[file] = []
        source = [row.cells for row in self.rows["source.csv"]]
        self.document = {cells["item"]: cells["value"] for cells in source if cells["item"] != "number"}
        self.numbers = {cells["value"]: cells for cells in source if cells["item"] == "number"}
        self.listed = LIST[name]["numbers"].split() if name in LIST else list(self.numbers)
        self.cases = [self.numbers[number]["case"] for number in self.listed if number in self.numbers]
        self.pins = {plain(row.cells["name"]): row.cells["name"] for row in self.rows["pins.csv"]}
        self.check()

    def fault(self, file, line, text):
        """`stays open` marks what the reader has not come to yet: such a form is not compared."""
        self.faults.append("%s%s/%s:%d: %s" % (self.root, self.name, file, line, text))

    def subjects(self, *others):
        """The numbers of the list. One with two different transistors stands there once for each, `NUMBER:n`, `NUMBER:p`."""
        rows = [row for part in (self,) + others for file in ("limits.csv", "values.csv") for row in part.rows[file]]
        named = sorted({row.cells.get("part", "") for row in rows})
        return [name for number in self.listed for name in [n for n in named if n.startswith(number + ":")] or [number]]

    def told(self, file, subject):
        """The lines that hold for one number: its own, and those for `all` where it has none of its own."""
        found, seen, number = [], set(), subject.split(":")[0]
        for part in (subject, number, "all"):
            rows = [row for row in self.rows[file] if (row.cells.get("part") or "all") == part]
            rows = [((row.cells.get("item"), row.cells.get("what"), row.cells.get("pin")), row) for row in rows]
            found += [row for topic, row in rows if topic not in seen]
            seen.update(topic for topic, _ in rows)
        case = self.numbers.get(number, {}).get("case")
        return sorted(row for row in found if file not in ("case.csv", "lands.csv") or row.cells["case"] == case)

    def named(self, text):
        """The pins that a cell means, `IN1 IN2`, `IN1/IN2` or `PA*`; a name that no pin has comes back as it is."""
        words = [text] if plain(text) in self.pins else text.split()
        words = [word for blank in words for word in ([blank] if plain(blank) in self.pins else blank.split("/"))]
        return sum([[pin for pin in self.pins if "*" in word and pin.startswith(plain(word[:-1]))] or [plain(word)] for word in words], [])

    def check(self):
        if self.family not in FORMS:
            return self.fault("", 0, "forms.md has no such family")
        notes = self.files.get("notes.md", "")
        for file in [file for file in list(HEADS) + ["notes.md"] if file not in self.files]:
            if file != "lands.csv" or self.family in DRAWN and file not in notes:
                self.fault(file, 0, "stays open: no such file" + (", and notes.md does not say why" if file == "lands.csv" else ""))
        for file in sorted(set(self.files) - set(HEADS) - {"notes.md"}):
            self.fault(file, 0, "does not belong here: documents and drawings stay out of the repository")
        if len([line for line in notes.splitlines() if line.strip()]) > 10:
            self.fault("notes.md", 11, "more than ten lines")
        second = [name + "_b" for name in SOURCE[1:] if any(item[-2:] == "_b" for item in self.document)]
        for name in [name for name in SOURCE + second if name not in self.document]:
            self.fault("source.csv", 0, "stays open: no line `%s`" % name)
        if list(self.numbers)[: len(self.listed)] != self.listed:
            self.fault("source.csv", 0, "stays open: the first lines `number` have to be " + " ".join(self.listed))
        for file, row in [(file, row) for file, rows in self.rows.items() for row in rows]:
            for wrong in self.check_row(file, row.cells) + ["not as many cells as the first line has"] * row.odd:
                self.fault(file, row.line, wrong)
        for subject in self.subjects() if self.rows["pins.csv"] else []:
            self.check_subject(subject)

    def check_row(self, file, cells):
        """What is wrong with one line by itself."""
        document, name = file == "source.csv" and cells["item"] != "number", cells.get("item", "")
        name = re.sub("_b$", "", name) if document else name
        may = ["case", "ambient", "packing", "differs"] if document else ["pin"] if cells.get("what") not in PIN_LIMITS else []
        empty = [column for column, cell in cells.items() if not cell and column not in may]
        if empty:
            return ["stays open: `%s` empty; what is not given is `-`" % "`, `".join(empty)]
        rules = [(cell, RULES.get(name if document and column == "value" else column, ".*")) for column, cell in cells.items()]
        wrong = ["`%s` is not how forms.md writes it" % cell for cell, rule in rules if cell not in ("-", "") and not re.fullmatch(rule, cell)]
        # Names that have to be known, and the numbers of the line with the units that fit.
        items = {"source.csv": SOURCE + ["number"], "values.csv": self.form.items, "case.csv": CASE}.get(file, [""])
        known = [("part", (cells.get("part") or "all").split(":")[0], ["all"] + self.listed), ("item", name, items)]
        item, told = items.get(name) if isinstance(items, dict) else None, conditions(cells.get("condition", ""))
        told = choices(cells["differs"]) if file == "source.csv" else told
        ends = [cells[end] for end in ENDS + ("low", "high") if cells.get(end, "-") != "-"]
        texts, units, pins = [], ["V"], ""
        if told is None:
            wrong.append("`condition` and `differs` are made of `name=value`; words of your own stand behind `;`")
        elif file == "source.csv":
            known += [("item", name, list(self.form.items) + self.form.limits) for name in told]
        elif item:
            texts, units = [end + cells["unit"] for end in ends if item.units], item.units
            pins = told.get("pin", "") if "pin" in item.keys and told.get("pin") != "-" else ""
            if ends and not item.units and (ends != [cells["typical"]] or item.words and ends[0] not in item.words):
                wrong.append("`typical` holds " + ("one of: " + " ".join(item.words) if item.words else "a name"))
            if name in ("enable_fall", "input_fall") and (quantity(cells["least"]) or (0, 1))[1] == 0:
                low, high = [name.replace("fall", word) for word in ("low", "high")]
                wrong.append("nothing switches at 0 V: with 0 under MIN these are input levels, `%s` and `%s`" % (low, high))
            for name in [name for name in item.keys + item.at if ends and not told.get(name)]:
                wrong.append("`condition` has to name `%s`; `%s=-` if the document does not" % (name, name))
        elif file == "limits.csv":
            texts, units, pins = ends, [LIMIT_UNITS.get(cells["what"], "V")], cells["pin"]
            known.append(("limit", cells["what"], [what for what in self.form.limits + ["over-supply"] if (what in PIN_LIMITS) == bool(pins)]))
        elif file == "lands.csv":
            known.append(("pad", cells["pad"].upper(), ["HOLE"] + [pin.cells["pad"].upper() for pin in self.rows["pins.csv"]]))
        known += [("case", cells["case"], self.cases)] if file in ("case.csv", "lands.csv") else []
        known += [("pin", pin, self.pins) for pin in self.named(pins)]
        wrong += ["there is no %s `%s`" % (kind, word) for kind, word, words in known if word not in words]
        numbers, kinds = [quantity(text) for text in texts], [unit(name)[0] for name in units]
        wrong += ["`%s` is no number in %s" % (text, " or ".join(units)) for text, n in zip(texts, numbers) if not n or n[0] not in kinds]
        if None not in numbers and numbers != sorted(numbers):
            wrong.append("the numbers do not rise from least to most")
        page, says = cells.get("page", "-"), bool(ends) or file == "lands.csv"
        pages = self.document.get("pages_b" if page[0] == "B" else "pages", "")
        if page.strip("B").isdigit() and pages.isdigit() and int(page.strip("B")) > int(pages):
            wrong.append("the document has %s pages, not %s" % (pages, page.strip("B")))
        absent = page == "-" and ends == ["no"]  # rule 5: the document shows nothing of the thing, on no page
        if says == (page == "-") and not absent and file not in ("source.csv", "pins.csv"):
            wrong.append("a number without a page" if says else "a page without a number")
        return wrong

    def check_subject(self, subject):
        """What the lines for one number say together: each thing that the form asks for, and none of them twice."""
        kinds = [(plain(row.cells["name"]), row.cells["kind"]) for row in self.told("pins.csv", subject)]
        needed = {"values.csv": list(self.form.items), "case.csv": list(CASE), "limits.csv": []}
        for what in self.form.limits:
            pins = [what + " " + pin for pin, kind in kinds if kind in PIN_LIMITS.get(what, []) and "chip" in self.form.takes]
            needed["limits.csv"] += pins if what in PIN_LIMITS else [what]
        for file in [file for file in HEADS if self.rows[file]]:
            keys = [line.key for line in self.lines(file, subject)]
            for topic in [topic for topic in dict.fromkeys(needed.get(file, [])) if topic not in [key[0] for key in keys]]:
                self.fault(file, 0, "stays open: no line `%s` for %s" % (topic, subject))
            for key in [key for key in dict.fromkeys(keys) if keys.count(key) > 1]:
                self.fault(file, 0, "two lines `%s` for %s that say the same thing" % (key[0], subject))
        counted = [line.label.lower() for line in self.lines("values.csv", subject)]
        for pin in [line.names["pin"] for line in self.lines("limits.csv", subject) if line.coarse == "over-supply"]:
            if "counts_from" in self.form.items and counted and "counts_from pin=" + pin.lower() not in counted:
                self.fault("values.csv", 0, "stays open: no `counts_from` of %s for its line `over-supply`" % pin)
        count = [quantity(row.cells[end]) for row in self.told("case.csv", subject) if row.cells["item"] == "pads" for end in ENDS]
        if [number for number in count if number and number[1] != len(kinds)]:
            self.fault("pins.csv", 0, "%d pads, but case.csv has another number for %s" % (len(kinds), subject))

    def lines(self, file, subject):
        """All lines of a table that hold for one number: one for each pin that a line speaks of."""
        out = []
        for row in self.told(file, subject) if file != "lands.csv" else self.lands(subject):
            cells, page = row.cells, row.cells.get("page", "-")
            names = [name for name in cells if name not in ("item", "part", "case", "pad", "page", "name")]
            fields = {name: (cells[name], meaning(cells[name])) for name in names}
            if file == "source.csv" and cells["item"] == "number":
                differs = sorted((name, str(meaning(text))) for name, text in (choices(cells["differs"]) or {}).items())
                fields.update({"differs": (cells["differs"], differs or None), "case=": (cells["case"], None)})
                out.append(Line(("number", cells["value"]), {"item": "number"}, cells["value"], "numbers", fields, page))
            elif file == "source.csv":
                # The two may have the file from two places and two days: only what makes it another document counts.
                counts = cells["item"] in ("document", "revision")
                fields = {"value": fields["value"]} if counts else {"value=": (cells["value"], None)}
                out.append(Line((cells["item"],), {"item": cells["item"]}, cells["item"], cells["item"], fields, page))
            elif file in ("pins.csv", "lands.csv"):
                pad, name = cells["pad"].upper(), cells.get("name")
                # Every maker has another word for the pad below the case: what counts there is the kind.
                fields.update({"name=": (name, None)} if name and pad == "EP" else {"name": (name, plain(name))} if name else {})
                key = (pad,) if file == "pins.csv" else (pad, [line.key[0] for line in out].count(pad))
                out.append(Line(key, {"pad": pad}, "pad " + pad, "pads", fields, page))
            elif file == "limits.csv":
                for pin in self.named(cells["pin"]) or [""]:
                    names, ends = {"what": cells["what"], "pin": self.pins.get(pin, pin)}, {end: fields[end] for end in ("low", "high")}
                    label = " ".join(names.values()).strip()
                    out.append(Line((" ".join((cells["what"], pin)).strip(),), names, label, cells["what"], ends, page))
            else:
                item = (CASE if file == "case.csv" else self.form.items).get(cells["item"])
                out += self.values(item, cells) if item else []
        return out

    def values(self, item, cells):
        """A line of values.csv or case.csv: the numbers with their unit, and the conditions that the form asks for."""
        texts = [cells[end] + (cells["unit"] if item.units and cells[end] not in ("-", "") else "") for end in ENDS]
        fields, out = {end: (clean(text), meaning(text)) for end, text in zip(ENDS, texts)}, []
        given, says = conditions(cells.get("condition", "")) or {}, any(field[1] is not None for field in fields.values())
        for pin in self.named(given["pin"]) if says and "pin" in item.keys and given.get("pin", "-") != "-" else [None]:
            words = {name: given.get(name) or "-" for name in item.keys + item.at if says}
            words.update({"pin": self.pins.get(pin, pin)} if pin else {})
            told = {name + "=": (text, meaning(text) or "-") for name, text in words.items()}
            key = (item.name,) + tuple(told[name + "="][1] for name in item.keys if says)
            label = " ".join([item.name] + ["%s=%s" % (name, words[name]) for name in item.keys if says])
            out.append(Line(key, {"item": item.name}, label, item.name, dict(fields, **told), cells["page"]))
        return out

    def lands(self, subject):
        """The pads as if the first lay in the zero and the last to the right of it, level or above. Where a reader puts the
        zero and how the drawing is turned makes no difference then; that it was seen from the wrong side does."""
        rows = [row for row in self.told("lands.csv", subject) if all(re.fullmatch(RULES["x"], row.cells[axis]) for axis in "xy")]
        at = {row.cells["pad"]: complex(float(row.cells["x"]), float(row.cells["y"])) for row in reversed(rows)}
        names = sorted((name for name in at if name.isdigit()), key=int)
        names, out = names if len(names) > 1 else sorted(at), []
        ways = [at[name] - at[names[0]] for name in reversed(names)]
        way = next((way for way in ways if abs(way) > ROOM), 1)
        turn = next((t for t in (1, -1j, -1, 1j) if round((way * t).real, 2) > 0 and round((way * t).imag, 2) >= 0), 1)
        for row in rows:
            cells, step = dict(row.cells), -1 if complex(turn).imag else 1
            place = (complex(float(cells["x"]), float(cells["y"])) - at[names[0]]) * turn
            cells["x"], cells["y"] = ("%g" % (round(number, 3) + 0.0) for number in (place.real, place.imag))
            cells["width"], cells["height"] = (cells["width"], cells["height"])[::step]
            if re.fullmatch(RULES["drill"], cells["drill"]):
                cells["drill"] = "x".join("%g" % float(side) for side in cells["drill"].split("x")[::step])
            first = [other.cells["pad"] for other in rows].index(cells["pad"])
            out.append((first, round(place.real, 1), round(place.imag, 1), Row(row.line, cells, row.odd)))
        return [found[3] for found in sorted(out, key=lambda found: found[:3])]


def cells_of(x, y, slack, room):
    """A line that one or both wrote, cell by cell: (name, text of A, text of B, state). State: 0 equal, 1 different, 2 only
    one of them has it, None if there is nothing to count. What was read off a curve or added up may be a little apart."""
    out, first, second = [], x.fields if x else {}, y.fields if y else {}
    for name in dict.fromkeys(list(first) + list(second)):
        (a, one), (b, other) = first.get(name, ("-", None)), second.get(name, ("-", None))
        state = 2 if (one is None) != (other is None) else None if one is None else int(one != other)
        if state == 1 and isinstance(one, tuple) and isinstance(one[1], float) and isinstance(other, tuple) and one[0] == other[0]:
            state = int(abs(one[1] - other[1]) > slack * max(abs(one[1]), abs(other[1])) + room)
        out.append((name, a, b, state if name[-1] != "=" or state == 1 else None))
    return out


def topic(file, key):
    """What several lines of a table speak of together: an item, or the word of a limit whatever its pin is called."""
    return key[0].split(" ")[0] if file == "limits.csv" else "" if file == "pins.csv" else key[0]


def votes(x, y, z, item, room):
    """What a third reader has in each cell of a line, and whom that bears out: name -> (text, `A`, `B` or nothing)."""
    slack, texts, equal = item.curve if item else 0, dict(z.fields) if z else {}, []
    for line in (x, y):
        equal.append({name: not state for name, _, _, state in cells_of(line, z, slack, room)})
    names = dict.fromkeys([name for line in (x, y, z) if line for name in line.fields])
    who = {name: [reader for reader, alike in zip("AB", equal) if alike.get(name, True)] for name in names}
    return {name: (texts.get(name, ("-", None))[0], who[name][0] if len(who[name]) == 1 else "") for name in names}


def hold(a, b, decided, c=None):
    """Two forms of one part, and a third where there is one: the lines of agreed/, the open cells, and how many are equal,
    different and one-sided."""
    agreed, opened, count = {}, [], [0, 0, 0]
    for file, head in HEADS.items():
        merged, subjects = {}, ["all"] if file == "source.csv" else a.subjects(b)
        for subject in subjects:
            left, right, other = ({line.key: line for line in part.lines(file, subject)} if part else {} for part in (a, b, c))
            # Has the third a line for the same thing that neither of the two has, theirs is not gone because it is not among the third's.
            own = {topic(file, key) for key in other if key not in left and key not in right} if file != "source.csv" else set()
            for key in dict.fromkeys(list(left) + list(right)):
                x, y, item = left.get(key), right.get(key), a.form.items.get(key[0]) if file == "values.csv" else None
                room = ROOM if file == "lands.csv" else 0
                cells = cells_of(x, y, item.curve if item else 0, room)
                heard = votes(x, y, other.get(key), item, room) if c else {}
                heard = {name: (text, "") for name, (text, _) in heard.items()} if key not in other and topic(file, key) in own else heard
                line = merged.setdefault((key, str(cells)), (x, y, item, cells, [], []))
                line[4].append(subject)
                line[5].append(heard)
        said = {key[0] for (key, _), line in merged.items() if any(cell[3] is not None for cell in line[3])}
        head = ["part"] + [name for name in head if name not in ("part", "unit") and (name != "case" or file == "source.csv")]
        agreed[file] = [head]
        for (key, _), (x, y, item, cells, who, heard) in merged.items():
            many = item and item.keys
            if many and len(key) == 1 and key[0] in said:
                continue  # one has nothing for this item; what the other has is told line by line
            line, before, pages = x or y, "" if who == subjects else who[0] + ": ", [z.page if z else "-" for z in (x, y)]
            texts = dict(line.names, page=pages[0] if pages[0] != "-" else pages[1])
            for name, one, other, state in cells:
                text = one if one != "-" else other
                if state is not None:
                    count[state] += 1
                if state:
                    # Where a line stands alone, or an item has several, both hear only the name: more would say who has it.
                    look = before + (line.label if x and y and not many else line.coarse)
                    where = (a.name, file, before + line.label + " " + name.strip("="))
                    # What the third says counts if it is the same for all numbers that share the line.
                    said_c = {words.get(name, ("", "")) for words in heard}
                    third = said_c.pop() if len(said_c) == 1 else ("", "")
                    opened.append(where + (one, other, pages[0], pages[1], look) + third)
                    word = decided.get(where) or third[1]
                    text = {"": "?", "A": one, "B": other}.get(word, word)
                texts[name.strip("=")] = text
            asked = [name for name, _, _, _ in cells if name[-1] != "=" or not any(cell[3] for cell in cells)]
            if not (x and y) and all(texts[name.strip("=")] == "-" for name in asked):
                continue  # one of them alone had this line, and it was decided against it
            texts["condition"] = " ".join(name + texts[name.strip("=")] for name, _, _, _ in cells if name[-1] == "=") or "-"
            agreed[file] += [[dict(texts, part=part).get(name, "-") for name in head] for part in (who if before else ["all"])]
    return agreed, opened, count


def who_reads(block):
    return PAIRS[(block - 1) % len(PAIRS)] if block <= FIRST_LIST else SECOND_PAIR if block <= SECOND_LIST else THIRD_PAIR


def compare(readers, to):
    """Each part is held side by side for the two who read it, the pair of its block; a third who has it, too, settles where these differ."""
    forms, said, sums, waiting, differ = {}, {}, {}, 0, [DIFFER]
    for place, where in enumerate(readers, 1):
        parts, beside = load(where)
        found = re.search(r"(\d+)(/facts)?/*$", where)  # directory or branch end in the number of the reader
        number = int(found.group(1)) if found else place
        if number in forms:
            sys.exit("two readers have the number %d" % number)
        forms[number] = {name: Part(name, files) for name, files in parts.items()}
        for cells in [row.cells for row in table(beside.get("again.csv", ""))[1]]:
            said[(number,) + tuple(cells.get(name, "") for name in AGAIN[:3])] = cells.get("said", "")
    before, again = os.path.join(to, "differ.csv"), {number: [AGAIN] for number in forms}
    # What somebody has written under `decided` is used from now on.
    rows = table(Path(before).read_text("utf-8"))[1] if os.path.exists(before) else []
    decided = {tuple(row.cells[name] for name in DIFFER[:3]): row.cells["decided"] for row in rows}
    for name in [name for name in LIST if any(name in parts for parts in forms.values())]:
        ready = [number for number in forms if name in forms[number] and ": stays open" not in "".join(forms[number][name].faults)]
        pair = [number for number in sorted(who_reads(int(LIST[name]["block"]))) if number in ready]
        pair = pair if len(pair) == 2 else ready[:2]
        if len(pair) < 2:
            waiting += 1
            continue
        third = next((number for number in sorted(ready) if number not in pair), None)
        agreed, opened, count = hold(forms[pair[0]][name], forms[pair[1]][name], decided, forms[third][name] if third else None)
        for file in [file for file in agreed if len(agreed[file]) > 1]:
            write(os.path.join(to, "agreed", name, file), agreed[file])
        for part, file, item, a, b, page_a, page_b, look, c, vote in opened:
            words, word = [said.get((number, part, file, look), "") for number in pair], decided.get((part, file, item), "")
            differ.append([part, file, item, a, b, page_a, page_b, "%d %d" % tuple(pair)] + words + [c, vote, word])
            for number, answer in zip(pair, words):
                again[number] += [[part, file, look, ""]] if not answer + vote + word and [part, file, look, ""] not in again[number] else []
        family = name.split("/")[0]
        sums[family] = [one + other for one, other in zip(sums.get(family, [0] * 4), [1] + count)]
    write(before, differ)
    for number, rows in again.items():
        write(os.path.join(to, "again", "%02d.csv" % number), rows)
    print("%-18s %6s %8s %8s %10s %10s" % ("family", "parts", "numbers", "equal", "different", "one-sided"))
    for family, line in list(sums.items()) + [("all", [sum(column) for column in zip(*sums.values())] or [0] * 4)]:
        print("%-18s %6d %8d %8d %10d %10d" % (family, line[0], sum(line[1:]), line[1], line[2], line[3]))
    print("%d parts wait until two readers have finished them" % waiting)


def score(where, registry, known):
    """Pins and limits of a reader against test/pins.csv and test/limits.csv of packages; a line of `known` is `family/NAME
    path/of/the/package [Part]`. Of our tables only that counts which the forms ask for: not the limits of other families,
    and not the operating range of an output, which our packages compute from its tolerance."""
    (parts, _), sums, files = load(where), [0] * 4, ("pins.csv", "limits.csv")
    lines = [(line.split() + ["", ""])[:3] for line in Path(known).read_text("utf-8").splitlines() if line.strip() and line[0] != "#"]
    for name, path, word in [line for line in lines if line[0] in parts]:
        ours = Part(name, {file: Path(registry, path, "test", file).read_text("utf-8") for file in files})
        theirs, found = Part(name, parts[name]), []
        both = ((theirs, theirs.subjects()[0]), (ours, word or "all"))
        seen, pads = ([row.cells for row in part.told("pins.csv", subject)] for part, subject in both)
        if "EP" in [cells["pad"] for cells in seen] and pads[-1]["pad"] == str(len(seen)):
            pads[-1]["pad"] = "EP"  # our packages count the pad below the case as the last one
        outputs = ["operating " + plain(cells["name"]) for cells in pads if cells["kind"] == "power-out"]
        for part, subject in both:
            told = [line for file in files for line in part.lines(file, subject) if part is theirs or line.key[0] not in outputs]
            told = [line for line in told if part is theirs or line.coarse in ["pads", "over-supply"] + theirs.form.limits]
            fields = [(line.label + " " + field, value) for line in told for field, value in line.fields.items()]
            found.append({plain(label): (label,) + value for label, value in fields if value[1] is not None})
        a, b = found
        wrong, missed = [key for key in b if key in a and a[key][2] != b[key][2]], [key for key in b if key not in a]
        line = [len(b), len(wrong), len(missed), len(set(a) - set(b))]
        sums = [one + other for one, other in zip(sums, line)]
        words = (name, theirs.document.get("document"), theirs.document.get("revision")) + tuple(line)
        print("%s (%s, %s): %d numbers, %d differ, %d are missing, %d more" % words)
        for key in wrong + missed:
            print("    %s: %s, known %s" % (b[key][0], a[key][1] if key in a else "-", b[key][1]))
    print("all: %d numbers, %d differ, %d are missing, %d more" % tuple(sums))


def second_look(reader, facts, before):
    """Adds the lines that the coordinator has put on the main line to facts/again.csv; gives back how many are open."""
    words = ["git", "-C", HERE, "show", "origin/main:./again/%02d.csv" % reader]
    made = subprocess.run(words, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    rows, new = ([[row.cells.get(name, "") for name in AGAIN] for row in table(text)[1]] for text in (before, made.stdout.decode()))
    new = [row for row in new if row[:3] not in [old[:3] for old in rows]]
    if new:
        write(os.path.join(facts, "again.csv"), [AGAIN] + rows + new)
    return len([row for row in rows + new if not row[3]])


def lay(name, home, address=""):
    """The empty form: every line that has to be there, and every cell open that has to be filled in; `address` of the document if it is given."""
    form, numbers = FORMS[name.split("/")[0]], LIST[name]["numbers"].split()
    rows = {"source.csv": [[item, address if item == "address" else ""] + [""] * 5 for item in SOURCE] + [["number", number] + [""] * 5 for number in numbers]}
    rows["limits.csv"] = [["all", what] + [""] * 4 for what in form.limits]
    asked = [(item, " ".join(name + "=" for name in item.keys + item.at) or "-") for item in form.items.values()]
    rows["values.csv"] = [[item.name, "", "", "", "", condition, ""] for item, condition in asked]
    rows["case.csv"] = [["", item.name, "", "", "", item.units[0], ""] for item in CASE.values()]
    for file in [file for file in HEADS if file != "lands.csv" or name.split("/")[0] in DRAWN]:
        write(os.path.join(home, file), [HEADS[file]] + rows.get(file, []))
    write(os.path.join(home, "notes.md"), [])


def next_part(reader, facts, many=1):
    """The first parts of this reader's blocks, as many as are read at once, that are neither without faults nor in missing.csv or elsewhere.csv."""
    os.makedirs(facts, exist_ok=True)
    parts, beside = load(facts)
    if "missing.csv" not in beside:
        write(os.path.join(facts, "missing.csv"), [["family", "name", "what"]])
    look = second_look(reader, facts, beside.get("again.csv", ""))
    if look:
        print("First the second look: %d lines of facts/again.csv have no word under `said` (README.md)." % look)
    gone = [row.cells.get("family", "") + "/" + row.cells.get("name", "") for row in table(beside.get("missing.csv", ""))[1]]
    mine = [name for name, row in LIST.items() if int(row["block"]) and reader in who_reads(int(row["block"]))]
    # The fourth list comes before the third: a program makes packages of nearly all its parts at once.
    mine.sort(key=lambda name: SECOND_LIST < int(LIST[name]["block"]) <= THIRD_LIST)
    others = [name for name, row in THIRD.items() if int(row["reader"]) == reader and name not in mine]
    places = [(name, "Block %s, part %d of your %d" % (LIST[name]["block"], n, len(mine))) for n, name in enumerate(mine, 1)]
    left = many
    for name, place in places + [(name, "Third reading, part %d of your %d" % (n, len(others))) for n, name in enumerate(others, 1)]:
        if not left:
            return
        faults = Part(name, parts[name]).faults if name in parts else None
        if name in gone or name in ELSEWHERE or faults == []:
            continue
        row, home = LIST[name], os.path.join(facts, name)
        print("%s: %s, %s\nNumbers: %s\nForm: forms.md, section %s" % (place, name, row["maker"], row["numbers"], row["family"]))
        if name in others:
            print("Document: this edition and no other: {edition}, {address}\nLook twice at: {look}".format(**THIRD[name]))
        elif name in DOCUMENTS:
            print("Document: {document}\nIts sha256 was {sha256}; if yours has another one there is a new edition: read that, and say so in notes.md".format(**DOCUMENTS[name]))
        if faults is None:
            lay(name, home, THIRD[name]["address"] if name in others else DOCUMENTS.get(name, {"document": ""})["document"])
        print(home, "is laid out" if faults is None else "is begun and has %d faults" % len(faults))
        left -= 1
    if left == many:
        print("Nothing is left: you have read your blocks. Thank you.")


def check(places):
    """The faults of all forms below the directories, or of the one form that a directory holds."""
    faults, count = [], 0
    for where in places:
        if not os.path.isdir(where):
            sys.exit("%s is no directory" % where)
        only = "/".join(os.path.abspath(where).split(os.sep)[-2:]) if os.path.exists(os.path.join(where, "source.csv")) else ""
        root = os.path.relpath(os.path.join(where, "..", "..")) if only else where.rstrip("/")
        parts, beside = load(root)
        for name in [only] if only else parts:
            count += 1
            faults += Part(name, parts[name], root + "/").faults if name in LIST else ["%s/%s: not in list.csv" % (root, name)]
        for file, words in {} if only else WORDS.items():
            for row in table(beside.get(file, ""))[1]:
                name = row.cells.get("part") or row.cells.get("family", "") + "/" + row.cells.get("name", "")
                if name not in LIST or list(row.cells.values())[-1] not in words:
                    faults.append("%s/%s:%d: a part of the list, and at the end one of: %s" % (root, file, row.line, " ".join(words)))
    print("\n".join(faults + ["%d parts, %d faults" % (count, len(faults))]))
    return int(bool(faults))


def main(words):
    to = words[words.index("--to") + 1] if "--to" in words[:-1] else "."
    given = words[1 : words.index("--to")] if "--to" in words else words[1:]
    if words[:1] == ["check"] and given:
        return check(given)
    if words[:1] == ["next"] and len(given) in (2, 3) and given[0].isdigit() and int(given[0]) in READERS and re.fullmatch("[1-9]", (given + ["1"])[2]):
        return next_part(int(given[0]), given[1], int((given + ["1"])[2]))
    if words[:1] == ["compare"] and len(given) > 1:
        return compare(given, to)
    if words[:1] == ["score"] and len(given) == 3:
        return score(*given)
    return print(__doc__.strip()) or 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
