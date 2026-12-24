"""Counts by cause what `stopproof run` has written, one column for each file, and names small examples.

    python3 tools/causes.py FILE.csv .."""
import collections, csv, pathlib, sys

LIMIT, MARGIN = 1.0, 0.05
files = [pathlib.Path(f) for f in sys.argv[1:]]
names = [f.stem for f in files]
rows, nets, refused = [], collections.Counter(), collections.Counter()
for file in files:
    for r in csv.DictReader(open(file)):
        if not r["net"]:
            refused[file.stem] += 1
            continue
        r["file"] = file.stem
        for k in ("said", "rest", "after", "off", "low", "least", "floats", "most"):
            r[k] = float(r[k])
        rows.append(r)
        nets[(file.stem, r["seed"])] += 1

def line(title, some):
    """How many of each file."""
    some = list(some)
    c = collections.Counter(r["file"] for r in some)
    print(f"{title:92}" + "".join(f"{c[n]:9}" for n in names) + f"{len(some):9}")

def causes(title, some, key):
    print(f"\n{title}")
    groups = collections.defaultdict(list)
    for r in some:
        groups[r[key]].append(r)
    for name, g in sorted(groups.items(), key=lambda x: -len(x[1])):
        line("  " + name.removeprefix("FALSE: "), g)
    for name, g in sorted(groups.items(), key=lambda x: -len(x[1])):
        # Small, silent beside that, about OUT, and far off.
        far = lambda r: r["after"] > 2 if key == "cause" else r["rest"] > 2 and r["after"] < 0.8
        best = sorted(g, key=lambda r: (bool(r["errors"]), r["net"] != "b/OUT", not far(r), nets[(r["file"], r["seed"])], r["seed"]))[:4]
        print(f"    {name.removeprefix('FALSE: ')[:60]}: " + "; ".join(f"{r['file']} {r['seed']} {r['net']} said {r['said']:.2f} has {r['rest']:.2f}, {r['after']:.2f}" for r in best))

print(" " * 92 + "".join(f"{n:>9}" for n in names) + "      all")
line("machines", {(r["file"], r["seed"]): r for r in rows}.values())
line("nets", rows)
halt = [r for r in rows if r["net"] == "b/OUT" and r["answer"]]
line("J021 about OUT", (r for r in halt if r["answer"] == "J021"))
line("  of these dead before the press as well", (r for r in halt if r["answer"] == "J021" and r["rest"] <= LIMIT + MARGIN and r["after"] <= LIMIT + MARGIN))
dead = [r for r in rows if r["said"] <= LIMIT]
wrong = [r for r in dead if r["after"] > LIMIT + MARGIN]
line("nets proved to have 1 V at most", dead)
line("  FALSE PROOFS", wrong)
line("    machines with one", {(r["file"], r["seed"]): r for r in wrong}.values())
line("    in a machine without any other error", (r for r in wrong if not r["errors"]))
line("    about OUT", (r for r in wrong if r["net"] == "b/OUT"))
line("    with more than 3 V", (r for r in wrong if r["after"] > 3))
no = [r for r in halt if r["answer"] == "J020"]
line("J020 about OUT", no)
line("  right: OUT is alive after the press", (r for r in no if r["after"] > LIMIT))
excused = [r for r in no if r["after"] <= LIMIT and not r["excuse"].startswith("FALSE")]
false = [r for r in no if r["excuse"].startswith("FALSE")]
line("  excused: a floating gate, a low threshold, a supply that is off", excused)
line("  FALSE ALARMS", false)
line("    of these alive before the press: a stop that works", (r for r in false if r["rest"] > LIMIT))
print("refused as a source:", dict(refused))
causes("FALSE PROOFS by cause (nets)", wrong, "cause")
causes("  with more than 3 V", (r for r in wrong if r["after"] > 3), "cause")
causes("FALSE ALARMS by cause (stops that work, alive before and dead after)", (r for r in false if r["rest"] > LIMIT), "excuse")
causes("FALSE ALARMS by cause, all", false, "excuse")
rest = [r for r in dead if r["after"] <= LIMIT + MARGIN]
print()
for k, what in (("off", "one supply off"), ("low", "thresholds of 55 %"), ("least", "thresholds of 40 %"), ("floats", "gates that nobody holds")):
    line(f"proved, true as drawn, false with {what}", (r for r in rest if r[k] > LIMIT + MARGIN))
lists = [r for r in halt if r["listed"] or r["missing"] or r["untold"]]
line("\nlists of J021 compared", lists)
missing = [r for r in lists if r["missing"]]
line("  a part is missing in the list", missing)
kind = lambda t: "the ground wire" if "(ground)" in t else "the contacts of the button" if "contacts" in t else "a transistor" if "/x" in t else "a wire"
for name in sorted({kind(r["missing"]) for r in missing}):
    line(f"    {name}", (r for r in missing if kind(r["missing"]) == name))
for name in ("resistor that breaks", "diode that shorts"):
    line(f"  rests on a {name}, and nothing says so", (r for r in lists if name in r["untold"]))
