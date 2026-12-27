#!/usr/bin/env python3
"""third.py DIR FACTS.. [--only LIST] > third.csv: who reads as the third what two have looked at twice and still differ in.

DIR is that of `facts.py compare`, FACTS are the readers' directories (their names or parents end in the number of the reader). LIST holds one
part in a line, in the order in which they are to be read; without it all parts are taken in which the two have had their second look. A line
of the third.csv that lies beside this program stays as it is.

The edition: where the two have read two, the newer one. Which that is stands in the dates, else in the revisions, else under NEWER with its reason."""
import csv, os, re, sys
from collections import Counter, defaultdict
HERE = os.path.dirname(os.path.abspath(__file__))
# Which of two readers has the newer edition where their forms do not tell it, and why it is that one.
NEWER = {
    "connector/B-PH": (5, "the maker's file of June 2025, the other from a distributor"),
    "connector/S-PH-SM4": (5, "the maker's file of June 2025, the other from a distributor"),
    "connector/B-VH": (5, "jst.com, as README.md wants it"),
    "connector/B2PS-VH": (4, "jst.com, as README.md wants it"),
    "connector/BM-GHS": (4, "jst.com, as README.md wants it"),
    "connector/B-ZR": (2, "eZR.pdf is the document of the ZR series, eZH.pdf that of another one"),
    "connector/10118194": (4, "BASICS..0523 is of May 2023, ..0215 of February 2015"),
    "connector/FTSH-105": (1, "F-224 is of 2024, F-219 of 2019"),
    "charger/TP4057": (1, "from the maker"),
    "charger/TP5100": (2, "from the maker, uploaded in June 2026"),
    "inductor/DFE201612E": (1, "a catalogue of April 2017, the other a sheet without a date"),
    "inductor/DFE252012F": (3, "from the maker"),
    "cell/INR18650-P28A": (2, "1.3, with the title of the newer sheets"),
    "cell/INR21700-P42A": (2, "1.7, with the title of the newer sheets"),
    "cell/L91": (2, "0726 is July 2026, 0618 June 2018"),
    "relay/G5LE": (2, "the maker's file, the other is of August 2012"),
    "relay/G5NB": (2, "one edition from two places"),
    "relay/G5Q": (3, "0624 is June 2024, 0621 June 2021"),
    "fuse/0297": (1, "May 2023, the other without a date"),
    "switch/D2F": (3, "1122 is November 2022, 0318 March 2018"),
    "switch/PCM12": (5, "August 2019, the other without a date"),
    "switch/SS-5GL": (5, "0322 is March 2022, the other without a number"),
    "switch/B3U": (1, "E1-08 of November 2022, the other E1-03"),
    "lin/TJA1027": (5, "one edition, here from the maker"),
    "fan/9GA0412P6G001": (2, "October 2025, the other January 2017"),
    "mosfet/IRF4905": (2, "one edition from two places"),
}
MONTHS = {name: n + 1 for n, name in enumerate("jan feb mar apr may jun jul aug sep oct nov dec".split())}


def day(text):
    """The newest day that a cell names, `23 February 2024`, `11/2023`, `06/24`, `REVISED JULY 2025`; None if it names none."""
    text, found = text.lower(), []
    for year, month, rest in re.findall(r"((?:19|20)\d\d)[-/. 年]+(\d{1,2})(?!\d)(?:[-/. 月]+(\d{1,2}))?", text):
        found.append((int(year), int(month), int(rest or 0)))
    for month, rest, year in re.findall(r"(?<!\d)(\d{1,2})[-/.](\d{1,2})[-/.]((?:19|20)?\d\d)(?!\d)", text):
        month, rest = (rest, month) if int(month) > 12 else (month, rest)
        found.append((int(year) + (0 if len(year) == 4 else 2000 if int(year) < 60 else 1900), int(month), int(rest)))
    for month, year in re.findall(r"(?<![\d/])(\d{1,2})/((?:19|20)?\d\d)(?![\d/])", text):
        found.append((int(year) + (0 if len(year) == 4 else 2000 if int(year) < 60 else 1900), int(month), 0))
    for before, month, after, year in re.findall(r"(?:(\d{1,2})[ .-]*)?\b([a-z]{3})[a-z]*[ .,-]*(?:(\d{1,2})(?:st|nd|rd|th)?[ .,]+)?((?:19|20)\d\d|'?\d\d)(?!\d)", text):
        year = int(year.strip("'"))
        found.append((year if year > 99 else 2000 + year if year < 60 else 1900 + year, MONTHS.get(month, 0), int(before or after or 0)))
    for year, month, rest in re.findall(r"((?:19|20)\d\d)[ .-]+([a-z]{3})[a-z]*[ .-]+(\d{1,2})(?!\d)", text):
        found = [(int(year), MONTHS.get(month, 0), int(rest))]
    found = [(int(text), 0, 0)] if re.fullmatch(r"(19|20)\d\d", text) else [one for one in found if 1 <= one[1] <= 12]
    return max([one for one in found if 1980 <= one[0] <= 2027], default=None)


def steps(text):
    """The number of a revision as it rises, `V2.10`, `Rev. 5 - 2`, or its letters; None for none."""
    text = re.sub(r"(?i)\b(rev(ision)?|ver(sion)?|v|issue)\b\.?|^v(?=\d)", " ", text).strip(" .-_").upper()
    if re.fullmatch(r"\d+([ .-]+\d+)*", text):
        return tuple(int(one) for one in re.findall(r"\d+", text))
    return (len(text), text) if re.fullmatch(r"[A-Z]{1,2}", text) else None


def told(place, part):
    """What stands in the first lines of source.csv."""
    try:
        with open(os.path.join(place, part, "source.csv"), encoding="utf-8", newline="") as file:
            return {row["item"]: row["value"] for row in csv.DictReader(file) if row["item"] != "number"}
    except FileNotFoundError:
        return {}


def shop(address):
    """Whether an address is that of a distributor or of somebody who keeps files of others."""
    return bool(re.search(r"lcsc|szlcsc|jlc|mouser|digikey|farnell|tme\.|rs-online|components|datasheet|alldata|arrow|verical|sparkfun|adafruit|cdn|wixstatic|octopart|rutronik|sos|github", address.split("/")[2]))


def newer(a, b):
    """0 or 1, whose edition is the newer one, with the reason; None if nobody can tell from the forms."""
    ways = [("the later date", [day(one.get("date", "-")) for one in (a, b)])]
    if a.get("sha256") == b.get("sha256"):
        return int(shop(a["address"]) and not shop(b["address"])), "one file"
    if a.get("document") == b.get("document"):
        ways.append(("the later revision", [steps(one.get("revision", "-")) for one in (a, b)]))
    for why, (one, other) in ways:
        if one and other and one[: len(other)] != other[: len(one)] and type(one[0]) is type(other[0]):
            return int(other > one), why
    if all(a.get(item) == b.get(item) for item in ("document", "revision")) and (a.get("revision", "-") != "-" or a.get("date", "-") != "-" and day(a["date"]) == day(b.get("date", "-"))):
        return int(shop(a["address"]) and not shop(b["address"])), "one edition from two places"
    return None, ""


def ask(rows):
    """The items to look at twice, by the names that forms.md has for them; not which end of them, nor what anybody wrote."""
    asked = defaultdict(list)
    for file, item in [(row["file"], re.sub(r"^\S+: ", "", row["item"])) for row in rows]:
        words = item.split()
        if file == "source.csv":
            name = words[0] if words[-1] == "value" else words[-1]
        elif file == "limits.csv":
            name = " ".join(words[:-1])
        else:
            name = " ".join(words[:2]) if words[0] == "pad" else words[0]
        name = "" if file == "lands.csv" else name
        asked[file] += [name] if name not in asked[file] else []
    return "; ".join((file + " " + ", ".join(names)).strip() for file, names in asked.items())


def main(words):
    only = words.pop(words.index("--only") + 1) if "--only" in words else ""
    words = [word for word in words if word != "--only"]
    places = {int(re.search(r"(\d+)(/facts)?/*$", place).group(1)): place for place in words[1:]}
    with open(os.path.join(words[0], "differ.csv"), encoding="utf-8", newline="") as file:
        left = [row for row in csv.DictReader(file) if not row["decided"] and not row.get("third")]
    by = defaultdict(list)
    for row in left:
        by[row["part"]].append(row)
    old = os.path.join(HERE, "third.csv")
    with open(old, encoding="utf-8", newline="") if os.path.exists(old) else open(os.devnull) as file:
        rows = [row for row in csv.DictReader(file)]
    has, done = Counter(int(row["reader"]) for row in rows), {row["part"] for row in rows}
    with open(only, encoding="utf-8") if only else open(os.devnull) as file:
        order = [line.strip() for line in file if line.strip() in by] or list(by)
    silent = []
    for part in [part for part in order if part not in done]:
        pair = [int(one) for one in by[part][0]["readers"].split()]
        if not only and not all(row["said_A"] and row["said_B"] for row in by[part]):
            continue  # first the two look again
        both = [told(places[reader], part) for reader in pair]
        found, _ = newer(*both)
        found = pair.index(NEWER[part][0]) if part in NEWER else found
        if found is None:
            silent.append(part)
            continue
        one = both[found]
        edition = ", ".join([one[item] for item in ("document", "revision", "date") if one.get(item, "-") != "-"] or ["without a number"])
        free = [reader for reader in sorted(places) if reader not in pair and (reader > 5) == (pair[0] > 5) or pair[0] > 5 and reader <= 5]
        reader = min(free, key=lambda reader: (has[reader], reader))
        has[reader] += 1
        rows.append({"part": part, "reader": reader, "address": one["address"], "edition": edition, "look": ask(by[part])})
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow("part reader address edition look".split())
    out.writerows([row[name] for name in "part reader address edition look".split()] for row in rows)
    print("%d parts, for %s; nobody knows the newer edition of: %s" % (len(rows), dict(sorted(has.items())), " ".join(silent) or "-"), file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
