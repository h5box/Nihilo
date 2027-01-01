"""Which numbers keep a part from becoming a package, for people who read datasheets: one line for each number that is not there.

    tools/parts/lacking.py plan/reading/agreed --shop shop.csv --registry registry --to plan/reading/missing.csv

What a program asks for first says nothing of what it would ask for next. So each number that is missing is lent from a part of the same
family, until the package can be written or something is in the way that is no number. Nothing of what was lent goes anywhere but into
the next try: the list says what is missing, and not what it might be.

The columns: how many numbers the part lacks; the part as in plan/reading/agreed; the order number to read for; the table and the item of
plan/reading/forms.md; the columns of that table to fill in; what the item means; why it is missing; the page a reader named, `-` if none
did; whether there is a package then; the document. `yes` was tried with numbers of other parts: one that does not go with the rest of its
own document can still be refused. `probably` could not be tried to the end, `no` needs a program first, `not known` says what was in the way.
"""

import collections
import copy
import csv
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import parts  # noqa: E402
import sheet as sheets  # noqa: E402
from sheet import Missing, Open, Trouble, split, table  # noqa: E402

ENDS = ("least", "typical", "most")
FORMS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "plan", "reading", "forms.md")
HEAD = "left,part,number,table,item,cells,meaning,why,page,then,document".split(",")
SHARED = ("chip", "enable", "lockout", "inputs")
TRIES, LENDERS = 40, 30
# What a program says in words of its own -> (table, item) that it means.
MEANT = (
    (r"theta_jc_bottom, theta_jc or theta_jb", [("values", "theta_jc_bottom")]),
    (r"limits theta-ja or watts", [("limits", "theta-ja")]),
    (r"^(closes|a place for its other pads|contacts)", []),
)
NO_NUMBER = re.compile(r"\bmodel\b|shop\.csv|nobody has written|which has|by which .* is chosen|looked-up\.csv")


def meanings(path=FORMS):
    """(family or block, item) -> what forms.md says of it."""
    out, family = {}, ""
    with open(path, encoding="utf-8") as file:
        for line in file:
            head = re.match(r"### ([a-z0-9-]+)|## \d+\. `(case|limits)\.csv`", line)
            if head:
                family = head.group(1) or head.group(2)
            elif line.startswith("| "):
                cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
                cells[:-1] = [cell.strip("`") for cell in cells[:-1]]
                if not cells[-1].startswith("---"):
                    at = cells[2] if len(cells) > 3 else ""
                    out[family, cells[0]] = (cells[-1] or cells[0].replace("_", " ")) + (" (name its %s)" % at.replace("each ", "").replace(";", "") if at else "")
    return out


MEANING = meanings()


def means(family, item):
    """What the form says of it: in the family, and for a limit also what the word means everywhere."""
    found = [MEANING[key, item] for key in (family, "case", *SHARED, "limits") if (key, item) in MEANING]
    return "; ".join(dict.fromkeys(found[:1] + ([MEANING["limits", item]] if ("limits", item) in MEANING else [])))


class Lent:
    """The tables of one part with what was lent to it."""

    def __init__(self, home):
        self.home, self.changes, self.asked, self.tried = home, [], [], collections.Counter()

    def sheet(self, home):
        out = sheets.Sheet(home)
        for change in self.changes:
            change(out)
        return out

    def build(self, shop):
        """The package of its first order number, as the program that writes them makes it."""
        first = next(iter(sheets.Sheet(self.home).numbers))
        here, parts.Sheet = parts.Sheet, self.sheet
        try:
            sold = [row for row in shop if row["number"] == first["value"]] or [dict(number=first["value"], supplier="anybody")]
            parts.package(self.home, [dict(row, supplier=row.get("supplier") or "anybody") for row in sold])
        finally:
            parts.Sheet = here


def rows_of(tables, kind, item, pin=None):
    column = {"values": "item", "case": "item", "limits": "what"}[kind]
    return [row for row in tables[kind] if row[column] == item and (pin is None or kind != "limits" or pin in row["pin"].split())]


def says(row, kind):
    return any(row[end] not in ("-", "", "?") for end in (("low", "high") if kind == "limits" else ENDS))


class Family:
    """All parts of a family, and what one may lend another."""

    def __init__(self, homes, shop):
        self.ready, self.kinds, self.others = [], {}, []
        for home in homes:
            try:
                Lent(home).build(shop)
            except Trouble:
                continue
            self.ready.append(sheets.Sheet(home).tables)

    def lend(self, kind, item, turn):
        """The lines that one of them has for an item, another one each turn."""
        have = []
        # Nobody in the family has it: then one of another family that has the same item, for it is a number as good to try with.
        for tables in self.ready + [there for there in self.others if kind != "limits"]:
            rows = [row for row in rows_of(tables, kind, item) if says(row, kind)]
            if rows and not any("?" in str(cell) for row in rows for cell in row.values()):
                have.append(rows)
            if len(have) > turn:
                return copy.deepcopy(have[turn])
        return None


def words_of(message, family, tables):
    """(table, item) of each item that a message names, and the pin of a limit."""
    for pattern, found in MEANT:
        if re.search(pattern, message):
            return found, None
    said = re.match(r"limits? (operating|absolute|over-supply|max)\b ?(\S*)", message) or re.match(r"(operating|absolute|over-supply|max) (\S+)$", message)
    if said:
        return [("limits", said.group(1))], said.group(2).rstrip(",") or None
    out = []
    for word in re.findall(r"[a-z][a-z0-9_-]*", message.split(":")[0].split(", or ")[0]):
        for kind in ("values", "case", "limits"):
            column = "what" if kind == "limits" else "item"
            known = (family, word) in MEANING or any((block, word) in MEANING for block in SHARED) if kind == "values" else ("case" if kind == "case" else "limits", word) in MEANING
            explicit = "limits " in message and kind == "values" or message.startswith("case ") and kind != "case"
            if known and not explicit and (any(row[column] == word for row in tables[kind]) or kind == "values" or message.startswith("limits")):
                if (kind, word) not in out and not any(word == one for _, one in out):
                    out.append((kind, word))
    return out, None


def page_of(rows):
    return " ".join(dict.fromkeys(row["page"] for row in rows if row.get("page", "-") not in ("-", ""))) or "-"


def open_cells(tables, what):
    """The rows in the way of an `Open`, with the cells that nobody agreed on: (table, item, rows, columns)."""
    what = re.sub(r", (its \w+ number|at wh.*)$", lambda m: "|" + m.group(1), what)
    name, _, where = what.partition("|")
    if name == "pins":
        kind, rows, label = "pins", tables["pins"], "pad"
    elif name.startswith("lands"):
        kind, rows, label = "lands", tables["lands"], "pad"
    elif name.startswith("case "):
        kind, rows, label = "case", rows_of(tables, "case", name[5:]), "item"
    else:
        word, _, pin = name.partition(" ")
        kind, label = "values", "item"
        rows = rows_of(tables, "values", word)
        if not any("?" in str(cell) for row in rows for cell in row.values()):
            kind, label, rows = "limits", "what", rows_of(tables, "limits", word)
    out = []
    for row in rows:
        columns = [column for column, cell in row.items() if re.search(r"(^|=)\?", str(cell)) and column != "page"]
        if columns:
            at = row.get("condition", "-")
            out.append((kind, row[label] + (" of " + row["pin"] if row.get("pin") else "") + (" at " + at if at not in ("-", "", "?") else ""), [row], columns))
    return out


def stand_in(family, kind, row, column, count):
    """Something for a cell that is open, out of the same column of another part."""
    if kind == "lands":
        return {"drill": "-", "width": "0.5", "height": "0.5"}.get(column, str(3 * count))
    if kind == "pins":
        # By the name one knows the kind; from the kind nobody knows the name.
        return family.kinds.get(row["name"]) if column == "kind" else None
    label = "what" if kind == "limits" else "item"
    for rows in (family.lend(kind, row[label], turn) for turn in range(LENDERS)):
        if rows is None:
            break
        for other in rows:
            if column == "condition":
                # Each name whose value is open gets one, and the rest stays.
                theirs = sheets.conditions(other["condition"])
                filled = {key: theirs.get(key, "-") if value == "?" else value for key, value in sheets.conditions(row["condition"]).items()}
                if filled or theirs:
                    return " ".join("%s=%s" % pair for pair in (filled or theirs).items())
            elif other.get(column) not in ("-", "", "?", None):
                return other[column]
    near = [row[end] for end in ENDS if row.get(end) not in ("-", "", "?", None)]
    return near[0] if near else None


def change_of(kind, rows, column, value):
    keys = [{k: v for k, v in row.items()} for row in rows]

    def change(there):
        for row in there.tables[kind]:
            if any(all(row.get(k) == v for k, v in key.items() if k != "part" or v) for key in keys):
                row[column] = value
    return change


def add_of(kind, item, rows, pin=None):
    def change(there):
        mine = there.tables[kind]
        column = "what" if kind == "limits" else "item"
        mine[:] = [row for row in mine if row[column] != item or pin is not None and pin not in row["pin"].split()]
        for row in rows:
            new = dict(row, part="all")
            if pin is not None:
                new["pin"] = pin
            mine.append(new)
    return change


def examine(home, family, shop):
    """([(table, item, cells, meaning, why, page)], what is then)"""
    lent, name = Lent(home), os.path.basename(os.path.dirname(home))
    for _ in range(TRIES):
        try:
            lent.build(shop)
            return lent.asked, "yes"
        except Open as why:
            tables = lent.sheet(home).tables
            stuck = True
            cells = open_cells(tables, str(why))
            for count, (kind, item, rows, columns) in enumerate(cells):
                meaning = {"pins": "the name and the kind of this pad", "lands": "where this pad stands on the board, and its size"}.get(kind) or means(name, re.split(" of | at ", item)[0])
                lent.asked.append((kind, item, " ".join(columns), meaning, "the two readers differ", page_of(rows)))
                for column in columns:
                    value = stand_in(family, kind, rows[0], column, count)
                    if value is None:
                        continue
                    stuck = False
                    lent.changes.append(change_of(kind, rows, column, value))
                    rows[0][column] = value
            if stuck:
                named = any(kind == "pins" for kind, _, _, _ in cells)
                return lent.asked, "probably: %s" % ("nothing else was missing so far, and the program needs the names of these pads to go on" if named else "no other part has this number, so nobody could try") if cells else "not known: %s" % why
        except Missing as why:
            message = str(why)
            tables = lent.sheet(home).tables
            items, pin = words_of(message, name, tables)
            if re.match(r"lands \S+: its size", message):
                return lent.asked, "probably: nothing else was missing so far, and the program needs the size of these pads to go on"
            if NO_NUMBER.search(message) or not items and "lands.csv" not in message:
                return lent.asked, ("no, " if NO_NUMBER.search(message) else "not known: ") + message
            if not items:
                lent.asked.append(("lands", "all pads", "x y width height drill", "where each pad stands on the board, and its size, from the land pattern of the maker", "no reader found a land pattern", "-"))
                return lent.asked, "probably: nothing else was missing so far, and the program needs the pads to go on"
            turn = lent.tried[message]
            lent.tried[message] += 1
            done = False
            for kind, item in items:
                mine = rows_of(tables, kind, item, pin)
                lines = family.lend(kind, item, turn)
                if not turn:
                    has = any(says(row, kind) for row in mine)
                    lent.asked.append((kind, item + (" of " + pin if pin else ""), "low high" if kind == "limits" else " ".join(ENDS) + (" condition" if kind == "values" else ""), means(name, item),
                                       "what is there does not do: " + message if has else ("no reader found it" if "theta-ja or watts" not in message else "no reader found it, nor `watts`, which would do as well"), page_of(mine)))
                if lines:
                    done = True
                    lent.changes.append(add_of(kind, item, lines[:1] if pin else lines, pin))
            if not done and not turn:
                return lent.asked, "probably: no other part has this number, so nobody could try"
            if not done or turn >= LENDERS:
                return lent.asked, "not known: " + message
        except Trouble as why:
            return lent.asked, "not known: %s" % why
        except (ValueError, TypeError, KeyError, IndexError, ZeroDivisionError, AttributeError) as why:
            # A number that was lent does not go with the others.
            return lent.asked, "not known: what was lent does not go with the rest (%s)" % type(why).__name__
    return lent.asked, "not known: too much is missing"


def in_registry(registry):
    text = []
    for home, _, files in os.walk(registry):
        for name in files:
            if name == "package.nhl" or name.endswith(".csv") and "test" not in home.split(os.sep):
                with open(os.path.join(home, name), encoding="utf-8") as file:
                    text.append(file.read().upper())
    return "\n".join(text)


def lines_of(homes, shop, have):
    by = {}
    for home in homes:
        by.setdefault(os.path.basename(os.path.dirname(home)), []).append(home)
    kinds = collections.defaultdict(collections.Counter)
    for home in homes:
        for row in table(os.path.join(home, "pins.csv")):
            if "?" not in (row["name"], row["kind"]):
                kinds[row["name"]][row["kind"]] += 1
    usual = {name: sorted(count.items(), key=lambda one: (-one[1], one[0]))[0][0] for name, count in kinds.items()}
    families = {name: Family(mine, shop) for name, mine in sorted(by.items())}
    ready, out = {name: family.ready for name, family in families.items()}, []
    for name, mine in sorted(by.items()):
        family = families[name]
        family.kinds = usual
        family.others = [tables for other, those in sorted(ready.items()) if other != name for tables in those]
        for home in mine:
            part = os.path.basename(home)
            if re.search(r"(?<![A-Z0-9])" + re.escape(part.upper()), have):
                continue
            try:
                asked, then = examine(home, family, shop)
                there = sheets.Sheet(home)
            except Trouble as why:
                asked, then, there = [], "not known: %s" % why, None
            # A number that was lent and then did not go with the others is missing once, and not twice.
            first = {}
            for one in asked:
                first.setdefault(one[:2], one)
            asked = list(first.values())
            # What needs a program first is not for a reader, until there is one.
            if not asked:
                continue
            about = there.about.get("address", "-") if there else "-"
            number = there.numbers[0]["value"] if there else "-"
            out += [(len(asked), name + "/" + part, number, kind + ".csv", item, cells, meaning, why, page, then, about) for kind, item, cells, meaning, why, page in asked]
    rank = {"y": 0, "p": 1}
    return sorted(out, key=lambda row: (rank.get(row[9][0], 2), row[0], row[1]))


def main(words):
    options, places = {}, []
    words = list(words)
    while words:
        word = words.pop(0)
        if word.startswith("--") and words:
            options[word] = words.pop(0)
        else:
            places.append(word)
    if not places or not {"--to", "--shop", "--registry"} <= set(options):
        sys.exit(__doc__)
    lines = lines_of(parts.homes(places), table(options["--shop"]), in_registry(options["--registry"]))
    with open(options["--to"], "w", encoding="utf-8", newline="") as file:
        out = csv.writer(file, lineterminator="\n")
        out.writerow(HEAD)
        out.writerows(lines)
    count = collections.Counter(then.split(":")[0].split(",")[0] for _, then in {(row[1], row[9]) for row in lines})
    print("%d numbers of %d parts; a package then: %s" % (len(lines), sum(count.values()), ", ".join("%s %d" % one for one in sorted(count.items()))))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
