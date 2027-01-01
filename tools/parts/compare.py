"""Holds what the program writes beside packages of the registry that somebody has written by hand: pins, limits, pads, model."""

import json
import os
import re
import shutil
import subprocess
import tempfile

from package import directory
from sheet import Sheet, Trouble, number, plain

# Two who draw pads for one case are so far apart without either being wrong, mm.
PADS = 0.1
RATED = ("watts", "volts", "amps", "peak_amps", "surge_seconds", "theta_ja", "theta_jb", "junction_c", "ambient_c", "esd_hbm_volts", "gate_volts", "hot")


def explain(nihilo, registry, path):
    env = dict(os.environ, NIHILO_REGISTRY=registry)
    made = subprocess.run([nihilo, "explain", path, "--json"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    found = json.loads(made.stdout.decode() or "{}")
    if not found.get("ok"):
        raise Trouble("%s: %s" % (path, "; ".join(d["message"] for d in found.get("diagnostics", [])) or made.stderr.decode()[:200]))
    return found["result"]["parts"]


def circuit(text, name):
    """The first element of a part's model as it is written: (its kind, {parameter: number})."""
    block = re.search(r"\npart %s \{(.*?)\n\}" % name, text, re.S)
    model = block and re.search(r"model \{(.*?)\}", block.group(1), re.S)
    lines = [line for line in model.group(1).replace(";", "\n").split("\n") if line.strip() and "//" not in line] if model else []
    words, found = lines[0].split() if lines else [""], {}
    for key, value in zip(words, words[1:]):
        try:
            if not key[0].isdigit() and key.islower():
                found[key] = number(value)
        except Trouble:
            continue
    return words[0], found


def products(part, text=""):
    """Order number -> (definition, model) of a part and of each row of its catalog."""
    rows, elements = part.get("rows") or [], circuit(text, part["def"]["name"])
    if not rows:
        return {part["source"]["mpn"]: (part["def"], elements)}
    variants = part.get("variants") or []
    out = {}
    for i, row in enumerate(rows):
        source = row[1] if isinstance(row, list) else row
        out[source["mpn"]] = (variants[i] if i < len(variants) else part["def"], elements)
    return out


def flat(value):
    if isinstance(value, dict) and set(value) == {"min", "max"}:
        return "%s..%s" % tuple("" if value[end] is None else plain(value[end]) for end in ("min", "max"))
    return "-" if value is None else plain(value) if isinstance(value, float) else str(value)


def pads(definition):
    """Pad -> [x, y, w, h, drill], around the middle of all; vias and the openings of the paste are left out."""
    shapes = (definition.get("footprints") or [{}])[0].get("pads") or []
    shapes = [s for s in shapes if s["kind"] in ("smd", "tht") and s.get("num")]
    if not shapes:
        return {}
    dx = (min(s["x"] for s in shapes) + max(s["x"] for s in shapes)) / 2
    dy = (min(s["y"] for s in shapes) + max(s["y"] for s in shapes)) / 2
    out = {}
    for s in shapes:
        out.setdefault(s["num"], [s["x"] - dx, s["y"] - dy, s["w"], s["h"], (s.get("drill") or [0])[0]])
    return out


def differences(hand, made):
    """(what, by hand, from the tables) wherever the two are not alike."""
    (old, old_model), (new, new_model) = hand, made
    out = []
    by_pad = [{pad: pin for pin in side["pins"] for pad in pin["pads"]} for side in (old, new)]
    for pad in dict.fromkeys(list(by_pad[0]) + list(by_pad[1])):
        one, other = by_pad[0].get(pad), by_pad[1].get(pad)
        if one is None or other is None:
            out.append(("pad " + pad, one["name"] if one else "-", other["name"] if other else "-"))
            continue
        for key in ("name", "kind", "operating", "absolute", "absolute_over_supply", "vih", "vil", "max_amps"):
            if flat(one.get(key)) != flat(other.get(key)):
                out.append(("%s of pad %s" % (key, pad), flat(one.get(key)), flat(other.get(key))))
    for key in RATED:
        if flat(old["ratings"].get(key)) != flat(new["ratings"].get(key)):
            out.append((key, flat(old["ratings"].get(key)), flat(new["ratings"].get(key))))
    lands = [pads(side) for side in (old, new)]
    for pad in dict.fromkeys(list(lands[0]) + list(lands[1])):
        one, other = lands[0].get(pad), lands[1].get(pad)
        if one and other and max(abs(a - b) for a, b in zip(one, other)) > PADS:
            out.append(("land %s: x y w h drill, mm" % pad, " ".join(plain(v, 4) for v in one), " ".join(plain(v, 4) for v in other)))
    if old.get("body", {}).get("size_mm") != new.get("body", {}).get("size_mm"):
        out.append(("body, mm",) + tuple(" x ".join(plain(v, 4) for v in side["body"]["size_mm"]) for side in (old, new)))
    if old_model[0] == new_model[0]:
        for key, value in sorted(old_model[1].items()):
            other = new_model[1].get(key)
            if other is not None and abs(value - other) > 0.1 * max(abs(value), abs(other)):
                out.append(("model " + key, plain(value, 3), plain(other, 3)))
    return out


def compare(homes, registry, nihilo, package):
    """One line for each difference; what no package of the registry has is passed over."""
    texts = {}
    for home, _, files in sorted(os.walk(registry)):
        if "package.nhl" in files and os.sep + "test" not in home:
            words = [open(os.path.join(home, f), encoding="utf-8").read() for f in sorted(files) if f.endswith((".nhl", ".csv"))]
            texts[os.path.relpath(home, registry).replace(os.sep, "/")] = "\n".join(words)
    failed = held = 0
    print("part,number,what,by hand,from the tables")
    with tempfile.TemporaryDirectory() as room:
        shutil.copytree(registry, os.path.join(room, "registry"), ignore=shutil.ignore_patterns("test"))
        for home in homes:
            sheet = Sheet(home)
            name = sheet.family + "/" + sheet.name
            numbers = [row["value"] for row in sheet.numbers]
            found = [(n, path) for n in numbers for path, text in texts.items() if '"%s"' % n in text or "\n%s," % n in text]
            found = [one for one in found if "Written by tools/parts" not in texts[one[1]]]
            if not found:
                continue
            try:
                # As if somebody sold exactly these.
                path, files = package(home, [{"number": n} for n, _ in found])[:2]
                place = "made/" + directory(sheet.name)
                target = os.path.join(room, "registry", place)
                for file, text in files.items():
                    if not file.startswith("test/"):
                        os.makedirs(target, exist_ok=True)
                        with open(os.path.join(target, file), "w", encoding="utf-8") as out:
                            out.write(text)
                made = {n: d for part in explain(nihilo, os.path.join(room, "registry"), place) for n, d in products(part, "\n" + files["package.nhl"]).items()}
            except Trouble as why:
                print('%s,-,no package,-,"%s"' % (name, why))
                failed += 1
                continue
            for n, path in found:
                hand = {m: d for part in explain(nihilo, registry, path) for m, d in products(part, texts[path]).items()}
                if n not in hand or n not in made:
                    continue
                held += 1
                for what, one, other in differences(hand[n], made[n]):
                    print('%s,%s,"%s",%s,%s' % (name, n, what, one, other))
    print("# %d numbers beside packages that were written by hand, %d parts without a package" % (held, failed))
    return 0
