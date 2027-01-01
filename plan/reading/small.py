#!/usr/bin/env python3
"""Small forms: only the lines of forms.md that gaps.csv asks for, read by two people who do not know of each other, and put into agreed/.

    small.py lay PART.. --to DIR        an empty small form for each part, below DIR/<family>/<NAME>/
    small.py check DIR                  what is missing or cannot be in the small forms below DIR
    small.py take ONE OTHER [--agreed DIR] [--open FILE] [--half FILE]
                                        holds the forms below both directories side by side, writes what both have alike into agreed/ and
                                        what they have differently, or what contradicts agreed/, into FILE. The file after --half names the
                                        parts of which they had only the first of two documents: there a `-` says nothing.
                                        What not-taken.csv names stays open although both have it alike: it says why

A small form has the tables of facts.py with one column more, `words`: what stands beside the number in the document, so that somebody else
finds it. Words and small forms stay with who collects. An item is asked as a whole, with all its lines: which of them a reader takes is
what most of the open cells are open for."""
import csv, os, re, sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import facts  # noqa: E402
import gaps  # noqa: E402

AGREED = os.path.join(facts.HERE, "agreed")
NOT = os.path.join(facts.HERE, "not-taken.csv")
OPEN = "part table line cell one other page_one page_other agreed".split()
CASE = "asked"  # the name of the only case that a small form has
# An item that a program wants of a part and that stands in the form of other families only: it means the same there.
for part, lines in gaps.asked().items():
    for item in [row["item"].split(" at ")[0] for row in lines if row["table"] == "values.csv"]:
        if item not in facts.FORMS[part.split("/")[0]].items:
            facts.FORMS[part.split("/")[0]].items[item] = next(form.items[item] for form in facts.FORMS.values() if item in form.items)


def topics(part):
    """What is asked of a part: (table, topic), a topic being an item, a limit with its pin, or a pad; once each, in the order of gaps.csv.
    Pads on the board are asked all together, for where the zero lies is the reader's choice."""
    out = []
    for row in gaps.asked()[part]:
        item = row["item"].split(" at ")[0] if row["table"] != "limits.csv" else row["item"].replace(" of ", " ", 1)
        out.append((row["table"], "" if row["table"] == "lands.csv" else item))
    return list(dict.fromkeys(out))


def lay(part, to):
    form, rows = facts.FORMS[part.split("/")[0]], {}
    for file, item in topics(part):
        lines = rows.setdefault(file, [facts.HEADS[file] + ["words"]])
        if file == "pins.csv":
            lines.append([item, "", "", ""])
        elif file == "limits.csv":
            what, _, pin = item.partition(" ")
            lines.append(["all", what, pin, "", "", "", ""])
        elif file == "values.csv":
            known = form.items.get(item)
            lines.append([item, "", "", "", "", " ".join(name + "=" for name in known.keys + known.at) if known and known.keys + known.at else "-", "", ""])
        elif file == "case.csv":
            lines.append([CASE, item, "", "", "", facts.CASE[item].units[0], "", ""])
    for file, lines in rows.items():
        facts.write(os.path.join(to, part, file), lines)


def text(rows):
    return "\n".join(",".join('"%s"' % cell.replace('"', '""') if "," in cell else cell for cell in row) for row in rows)


def read(where, part):
    """A small form as facts.py takes it, and its words: (Part, faults of our own)."""
    files, faults = {}, []
    numbers = facts.LIST[part]["numbers"].split()
    source = [facts.HEADS["source.csv"]] + [["number", number, CASE, "", "", "-", "-"] for number in numbers]
    files["source.csv"] = text(source)
    for file in sorted({file for file, _ in topics(part)}):
        path = os.path.join(where, part, file)
        if not os.path.exists(path):
            faults.append("%s/%s: stays open: no such file" % (part, file))
            continue
        rows = list(csv.reader(Path(path).read_text("utf-8").splitlines()))
        head = facts.HEADS[file] + ["words"]
        if not rows or rows[0] != head:
            faults.append("%s/%s: the first line has to be %s" % (part, file, ",".join(head)))
            continue
        kept = []
        for line, row in enumerate(rows[1:], 2):
            row = [cell.strip() for cell in row]
            if not any(row):
                continue
            here = "%s/%s:%d: " % (part, file, line)
            if len(row) != len(head):
                faults.append(here + "%d cells, the first line has %d" % (len(row), len(head)))
                continue
            page = dict(zip(head, row)).get("page", "-")
            if page != "-" and not row[-1]:
                faults.append(here + "the words beside the number")
            if len(row[-1].split()) > 12:
                faults.append(here + "twelve words at most")
            kept.append(row[:-1])
        have = [" ".join(row[1:3]).strip() if file == "limits.csv" else row[1] if file == "case.csv" else row[0] for row in kept]
        for item in [item for table, item in topics(part) if table == file and item and facts.plain(item) not in map(facts.plain, have)]:
            faults.append("%s/%s: no line `%s`" % (part, file, item))
        wanted = [item.split(" ")[0] if file == "limits.csv" else item for table, item in topics(part) if table == file]
        if file in ("values.csv", "case.csv", "limits.csv"):
            faults += ["%s/%s: nobody asks for `%s`" % (part, file, name) for name in have if name.split(" ")[0] not in wanted]
        elif file == "lands.csv" and not kept:
            faults.append("%s/%s: stays open: no pad; if the document has no pattern for the board, one line of `-`" % (part, file))
        if file == "lands.csv" and kept and all(cell == "-" for cell in kept[0]):
            kept = []
        files[file] = text([facts.HEADS[file]] + kept)
    made = facts.Part(part, files)
    skip = re.compile(r"stays open: (no line|no such file|the first lines)|there is no (pin|pad) |pads, but case.csv|source\.csv|does not belong|counts_from")
    return made, faults + [fault for fault in made.faults if not skip.search(fault)]


def parts_of(where):
    return [part for part in gaps.asked() if os.path.isdir(os.path.join(where, part))]


def check(where):
    found = [fault for part in parts_of(where) for fault in read(where, part)[1]]
    print("\n".join(found + ["%d parts, %d faults" % (len(parts_of(where)), len(found))]))
    return int(bool(found))


def key(file, row, form):
    """By which a line of agreed/ and a new one are the same."""
    if file == "pins.csv":
        return (row["pad"].upper(),)
    if file == "limits.csv":
        return (row["what"], facts.plain(row["pin"]))
    if file == "case.csv":
        return (row["item"],)
    known, said = form.items.get(row["item"]), facts.conditions(row["condition"]) or {}
    if all(row[end] == "-" for end in facts.ENDS):
        return (row["item"],)
    return (row["item"],) + tuple(facts.meaning(said.get(name, "-")) for name in (known.keys if known else []))


def merge(part, file, new, old, asked, half=False):
    """The lines of agreed/ with what two new readers have alike: (lines, cells filled, contradictions)."""
    form, number = facts.FORMS[part.split("/")[0]], gaps.asked()[part][0]["number"]
    numbers = facts.LIST[part]["numbers"].split()
    mine = [row for row in old if row["part"] in ("all", number)]
    filled, against, out = 0, [], list(old)
    for topic in asked:
        name = (lambda row: row["pad"]) if file == "pins.csv" else (lambda row: (row["what"] + " " + row["pin"]).strip()) if file == "limits.csv" else (lambda row: row["item"])
        fresh = [row for row in new if facts.plain(name(row)) == facts.plain(topic)]
        if half and not any(row.get(cell, "-") != "-" for row in fresh for cell in facts.ENDS + ("low", "high", "kind")):
            continue
        there = [row for row in mine if facts.plain(name(row)) == facts.plain(topic)]
        whole = not any("?" in cell for row in fresh for cell in row.values())
        keys = {key(file, row, form): row for row in fresh}
        above = min([out.index(row) for row in there], default=len(out))
        for row in there:
            got, own = keys.pop(key(file, row, form), None), list(row.values())
            if got is None and len(there) == len(fresh) == 1:
                got = fresh[0]  # the same line under a condition that was open
                keys = {}
            if got is None:
                if whole and any("?" in cell for cell in own):
                    out.remove(row)
                elif whole and any(row.get(end, "-") != "-" for end in facts.ENDS):
                    against.append((topic, "line", "-", " ".join(cell for cell in own if cell != "-")))
                continue
            for cell in [cell for cell in row if cell not in ("part", "page")]:
                if "?" in row[cell] and "?" not in got[cell] and not (half and got[cell] == "-"):
                    row[cell], filled = got[cell], filled + 1
                    if got.get("page", "-") != "-":
                        row["page"] = got["page"]
                elif "?" not in row[cell] + got[cell] and cell != "condition" and facts.meaning(row[cell]) != facts.meaning(got[cell]):
                    if row[cell] == "-" and not any("?" in text for text in own):
                        # Two said that there is nothing, two others have found it.
                        against.append((topic, cell, got[cell], row[cell]))
                    elif row[cell] != got[cell]:
                        against.append((topic, cell, got[cell], row[cell]))
        place = max([out.index(row) for row in there if row in out] or [above - 1]) + 1
        for row in keys.values():
            if all(row.get(end, "-") == "-" for end in facts.ENDS) and there and file == "values.csv":
                continue
            row = dict(row, part="all" if len(numbers) == 1 else number)
            out.insert(place, row)
            place, filled = place + 1, filled + sum(cell not in ("-",) for name, cell in row.items() if name not in ("part", "item", "page"))
    return out, filled, against


def take(one, other, agreed, to, half):
    count, opened, refused = Counter(), [OPEN], {(row["part"], row["table"], row["item"]) for row in gaps.rows(NOT)}
    for part in parts_of(one):
        if not os.path.isdir(os.path.join(other, part)):
            continue
        (a, wrong), (b, faulty) = read(one, part), read(other, part)
        if wrong or faulty:
            count["parts with faults"] += 1
            print("%s: %s" % (part, (wrong + faulty)[0]))
            continue
        tables, cells, _ = facts.hold(a, b, {})
        count["parts"] += 1
        opened += [[part, file, item.rpartition(" ")[0], item.rpartition(" ")[2], x, y, page_x, page_y, ""] for _, file, item, x, y, page_x, page_y, *_ in cells]
        count["differ"] += len(cells)
        for file in sorted({file for file, _ in topics(part)}):
            path = os.path.join(agreed, part, file)
            head, *rows = tables[file]
            new = [dict(zip(head, row)) for row in rows]
            old = facts.table(Path(path).read_text("utf-8"))[1] if os.path.exists(path) else []
            old = [dict(row.cells) for row in old]
            if file == "lands.csv":
                if (part, file, "") in refused:
                    continue
                if not new or any("?" in cell for row in new for cell in row.values()):
                    count["patterns open"] += 1
                    continue
                number, numbers = gaps.asked()[part][0]["number"], facts.LIST[part]["numbers"].split()
                new = [dict(row, part="all" if len(numbers) == 1 else number) for row in new]
                if [[row[name] for name in head] for row in new] == [[row[name] for name in head] for row in old]:
                    continue
                if len(numbers) > 1 and old:
                    opened.append([part, file, "all pads", "-", "-", "-", "-", "-", "several numbers"])
                    continue
                count["filled"] += sum(cell != "-" for row in new for cell in row.values())
                facts.write(path, [head] + [[row[name] for name in head] for row in new])
                continue
            lines, filled, against = merge(part, file, new, old, [item for table, item in topics(part) if table == file and (part, file, item) not in refused], part in half)
            count["filled"] += filled
            opened += [[part, file, line, cell, got, got, "-", "-", had] for line, cell, got, had in against]
            count["against agreed/"] += len(against)
            if filled or len(lines) != len(old):
                facts.write(path, [head] + [[row[name] for name in head] for row in lines])
    if to:
        facts.write(to, opened)
    print(", ".join("%s %d" % pair for pair in sorted(count.items())))


def main(words):
    options = {}
    for name in ("--to", "--agreed", "--open", "--half"):
        if name in words[:-1]:
            place = words.index(name)
            options[name] = words[place + 1]
            words = words[:place] + words[place + 2 :]
    if words[:1] == ["lay"] and len(words) > 1 and "--to" in options and all(part in gaps.asked() for part in words[1:]):
        return [lay(part, options["--to"]) for part in words[1:]] and None
    if words[:1] == ["check"] and len(words) == 2:
        return check(words[1])
    if words[:1] == ["take"] and len(words) == 3:
        return take(words[1], words[2], options.get("--agreed", AGREED), options.get("--open"), Path(options["--half"]).read_text("utf-8").split() if "--half" in options else ())
    return print(__doc__.strip()) or 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
