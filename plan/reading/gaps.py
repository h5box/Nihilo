#!/usr/bin/env python3
"""The last numbers: single cells that two or three readers have left open, asked of two others who have not read that part.

    gaps.py next N [MANY]       the next parts for reader N, as many as are read at once; lays an empty list into gaps/<family>/<NAME>.csv
    gaps.py check [FILE..]      the faults of these lists, or of all below gaps/
    gaps.py give MISSING PARTS.. > gaps.csv     who is asked for what: MISSING is missing.csv, PARTS are the readers' directories, facts/ of 01 to 07.
                                A part that stands in gaps.csv already keeps its two readers
    gaps.py settle DIR.. --to FILE     DIR are the readers' directories gaps/, in the order of their numbers; FILE gets what two have read alike

A list has a line for each cell: the table and the item of forms.md, the column, and to fill in: the value, the page, and the words that stand
beside the number in the document, twelve at most, so that somebody else finds it again. They stay on the branch of the reader."""
import csv, os, re, sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import facts  # noqa: E402

LIST = os.path.join(facts.HERE, "gaps.csv")
HEAD = "part number table item cells meaning page then document first second".split()
FORM = "table item cell value page words".split()
ENDS = {"least", "typical", "most", "low", "high"}
# Who was asked for the last numbers. The readers 8 and 9 came later.
READERS = facts.READERS[:7]


def rows(path):
    return list(csv.DictReader(Path(path).read_text("utf-8").splitlines())) if os.path.exists(path) else []


def asked():
    """part -> its lines of gaps.csv, in their order."""
    out = defaultdict(list)
    for row in rows(LIST):
        out[row["part"]].append(row)
    return out


def blank(part):
    return [[row["table"], row["item"], cell, "", "", ""] for row in asked()[part] for cell in row["cells"].split()]


def wrong(part, table, item, cell, value):
    """What cannot be right about a value, in words; None if it may be."""
    if value == "-":
        return None
    if cell == "condition":
        return None if facts.conditions(value) else "names with their values are meant, `vgs=10V id=5A`"
    if cell == "kind":
        return None if value in facts.KINDS else "one of: " + " ".join(facts.KINDS)
    if table == "lands.csv":
        return None if cell in ("drill", "case") or re.fullmatch(r"-?\d+(\.\d+)?( -?\d+(\.\d+)?)*", value) else "millimetres without a unit"
    if cell not in ENDS:
        return None
    units = ["mm"] if table == "case.csv" else [facts.LIMIT_UNITS.get(item.split(" ")[0], "V")]
    if table == "values.csv":
        known = facts.FORMS[part.split("/")[0]].items.get(item.split(" ")[0])
        units = known.units if known else []
    if item in ("pads", "esd-hbm") or not units:
        return None
    number = facts.quantity(value)
    if number and number[0] in [facts.unit(unit)[0] for unit in units]:
        return None
    return "a number in %s is meant, with its unit" % " or ".join(units)


def faults(path, part):
    """What is missing or cannot be in one list."""
    wanted, out = [tuple(line[:3]) for line in blank(part)], []
    if not wanted:
        return ["%s: nobody is asked for this part" % path]
    given = rows(path)
    if Counter(tuple(row.get(name) for name in FORM[:3]) for row in given) != Counter(wanted):
        return ["%s: its lines are others than `next` has laid out; only value, page and words are filled in" % path]
    for number, row in enumerate(given, 2):
        value, here = (row["value"] or "").strip(), "%s:%d: %s %s: " % (path, number, row["item"], row["cell"])
        if not value or value == "?":
            out.append(here + "stays open: a value, or `-` if the document has none")
        elif said := wrong(part, row["table"], row["item"], row["cell"], value):
            out.append(here + "`%s`: %s" % (value, said))
        if value not in ("", "-", "?") and not (row["page"] and row["words"]):
            out.append(here + "the page and the words beside it")
        if len((row["words"] or "").split()) > 12:
            out.append(here + "twelve words at most")
    return out


def next_part(reader, many):
    left, mine = many, [part for part, lines in asked().items() if str(reader) in (lines[0]["first"], lines[0]["second"])]
    for count, part in enumerate(mine, 1):
        path = os.path.join("gaps", part + ".csv")
        found = faults(path, part) if os.path.exists(path) else None
        if found == [] or not left:
            continue
        lines = asked()[part]
        print("%d of your %d: %s, order number %s\nDocument: %s" % (count, len(mine), part, lines[0]["number"], lines[0]["document"]))
        for row in lines:
            print("- %s, %s (%s): %s%s" % (row["table"], row["item"], row["cells"], row["meaning"], "" if row["page"] in ("", "-") else ". Look at page %s first" % row["page"]))
        if found is None:
            facts.write(path, [FORM] + blank(part))
        print("%s %s\n" % (path, "is laid out" if found is None else "is begun and has %d faults" % len(found)))
        left -= 1
    if left == many:
        print("Nothing is left: you have answered all you were asked. Thank you.")


def check(paths):
    paths = paths or [str(path) for path in sorted(Path("gaps").glob("*/*.csv"))]
    found = [fault for path in paths for fault in faults(path, "/".join(Path(path).with_suffix("").parts[-2:]))]
    print("\n".join(found + ["%d parts, %d faults" % (len(paths), len(found))]))
    return int(bool(found))


def give(missing, places):
    """Two readers for each part who have not read it, so that all have about as much to do."""
    has, load, out = {}, Counter({number: 0 for number in READERS}), csv.DictWriter(sys.stdout, HEAD, extrasaction="ignore", lineterminator="\n")
    for number, place in zip(READERS, places):
        has[number] = {"/".join(path.parts[-2:]) for path in Path(place).glob("*/*") if path.is_dir()}
    before, new = asked(), defaultdict(list)
    for row in rows(missing):
        if not row["then"].startswith("no,"):
            new[row["part"]].append(row)
    out.writeheader()
    for part, lines in before.items():
        for name in ("first", "second"):
            load[int(lines[0][name])] += len(lines)
        out.writerows(lines)
    for part, lines in new.items():
        if part not in before:
            free = [number for number in READERS if part not in has[number]]
            pair = sorted(sorted(free, key=lambda number: (load[number], number))[:2])
            assert len(pair) == 2, part + ": all have read it"
            load.update({number: len(lines) for number in pair})
            out.writerows(dict(row, first=pair[0], second=pair[1]) for row in lines)
    print("  ".join("%d: %d" % one for one in sorted(load.items())), file=sys.stderr)


def settle(places, to):
    """A cell counts if both have the same. What only one has, or what they have differently, is printed."""
    out, count = [["part", "table", "item", "cell", "value", "page"]], Counter()
    for part, lines in asked().items():
        pair = [os.path.join(places[int(lines[0][name]) - 1], part + ".csv") for name in ("first", "second")]
        if not all(os.path.exists(path) and not faults(path, part) for path in pair):
            count["wait"] += len(blank(part))
            continue
        one, other = ({(row["table"], row["item"], row["cell"]): row for row in rows(path)} for path in pair)
        for key, row in one.items():
            a, b = row["value"].strip(), other[key]["value"].strip()
            if facts.meaning(a) != facts.meaning(b):
                count["differ"] += 1
                print("%s %s: `%s` on page %s, `%s` on page %s" % (part, " ".join(key), a, row["page"], b, other[key]["page"]))
            else:
                count["nothing there" if a == "-" else "settled"] += 1
                out.append([part, *key, a, row["page"] or "-"])
    facts.write(to, out)
    print(", ".join("%s %d" % one for one in sorted(count.items())))


def main(words):
    if words[:1] == ["next"] and len(words) in (2, 3) and words[1].isdigit() and int(words[1]) in READERS:
        return next_part(int(words[1]), int((words + ["1"])[2]))
    if words[:1] == ["check"]:
        return check(words[1:])
    if words[:1] == ["give"] and len(words) == 2 + len(READERS):
        return give(words[1], words[2:])
    if words[:1] == ["settle"] and len(words) == 3 + len(READERS) and words[-2] == "--to":
        return settle(words[1:-2], words[-1])
    return print(__doc__.strip()) or 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
