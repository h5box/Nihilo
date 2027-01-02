"""A package as it stands in the registry, written from what a family has said about each of its order numbers."""

import csv
import math
import os
import re
from case import CUT, STANDS, behind, body, case_name, footprint, mm, narrowest, wired
from sheet import Missing, number, plain, si, split, standing

COLOR = "#202020"
# What the rules of a board ask for where nobody says otherwise, mm.
CLEARANCE = 0.2
# What a rating is called in the language and in limits.csv.
RATINGS = "watts volts amps peak-amps surge gate base hot theta-ja theta-jb junction ambient charge-ambient esd-hbm esd-contact esd-bus standoff leaks wires".split()
IN_LIMITS = [name for name in RATINGS if name not in ("theta-jb", "charge-ambient", "hot", "surge", "leaks", "wires")]


def camel(name):
    words = [w for w in re.split(r"[^A-Za-z0-9]+", name) if w]
    text = "".join(w[0].upper() + w[1:].lower() for w in words)
    return text if text[0].isalpha() else "N" + text


# K/W from the chip to the board through the pad below, where the document has none: small cases of that kind have 2 to 10, those with a tab 1 to 4.
BELOW = (("(SOICN?|H?SOP|ESOP|HTSOP-J)-?8", 10.0), ("TO-?252", 3.0), ("TO-?263", 2.0))


class Part:
    """One order number. What differs between the numbers of a package is written as an atom, `self.atom(name, text)`: it stays
    a text where all are alike, and becomes a column of the catalog where they are not."""

    def __init__(self, product, cls, brief):
        self.product, self.cls, self.brief = product, cls, brief
        self.atoms, self.uses, self.estimates, self.notes = {}, [], [], []
        self.pins, self.table, self.needs, self.model, self.behavior, self.ratings, self.params = [], [], [], [], [], {}, []
        self.limits, self.extra, self.through, self.top = [], [], "", []
        # Further files of the package: path -> text.
        self.files = {}
        self.color, self.body, self.leads = COLOR, None, None
        self.lands, self.land_notes = [], []
        # Params that a single number has as well, for whoever asks the part.
        self.always = []
        if product.lines("enable_rise") and not product.lines("enable_low") and not product.lines("enable_fall"):
            self.estimate("What surely switches it off is an estimate, four fifths of the least that switches it on.")

    def atom(self, name, text):
        self.atoms[name] = text
        return "{%s}" % name

    def estimate(self, text):
        """What no document says, and why it is good enough. It stands beside the model."""
        self.estimates.append(text)

    def capacitor(self, text, volts=0.0):
        """What a need asks for: the next larger one that `passive` has for so many volts, for a maker adds up several that stand side by side."""
        has = sorted({number(row["value"]) for row in shelf("capacitors.csv") if number(row["volts"]) >= volts})
        wanted = number(text)
        larger = [one for one in has if one >= wanted * (1 - 1e-9)]
        if not larger:
            found = si(has[-1], "F")
            self.notes.append("The document has %s at its input, several side by side: asked for is one of %s beside the part, the others are up to whoever uses it." % (words(text), words(found)))
            return found
        if larger[0] <= wanted * (1 + 1e-9):
            return text
        found = si(larger[0], "F")
        self.notes.append("The document has %s, several side by side or a size that `passive` lacks: here it is one of %s." % (words(text), words(found)))
        return found

    # Pins

    def pin(self, name, kind, pads, words=""):
        self.pins.append("pin %s %s %s%s" % (" ".join(pads), name, kind, " " + words.strip() if words.strip() else ""))
        self.table += [(pad, name, kind) for pad in pads]

    def absolute(self, pin, shown=None, below=0.0):
        """`absolute` and `over-supply` of a pin, as words, and their lines for limits.csv; `shown` is its name in the package, `below`
        how many volts below ground the supply may be that the lower end of the document counts from."""
        out = ""
        low, high, page = self.product.limit("absolute", pin)
        if low and below:
            low = si(number(low) - below, "V", 4)
        if low or high:
            out += " absolute %s..%s" % (low or "", high or "")
            self.limits.append(("absolute", shown or pin, low or "", high or "", page))
        _, over, page = self.product.limit("over-supply", pin, top=True)
        if over and not low and not high:
            out = " absolute %s.." % (si(-0.3 - below, "V", 4) if below else "-0.3V")
            self.estimate("That a pin whose document names only a highest voltage bears 0.3 V below ground, where a diode begins to conduct, is an estimate.")
            self.limits.append(("absolute", shown or pin, "", "", "-"))
        if over:
            out += " over-supply " + over
            self.limits.append(("over-supply", shown or pin, "", over, page))
        return out

    # Ratings

    def rate(self, what, text, page):
        """`page` is None for a number that the document does not have."""
        if text is None:
            return
        self.ratings[what] = self.atom(what.replace("-", "_"), text)
        if what in IN_LIMITS:
            low, high = text.split("..") if ".." in text else ("", text)
            # The second reader has one word for the control voltage of both kinds of transistor.
            what = {"base": "gate"}.get(what, what)
            self.limits.append((what, "", low, high, page) if page else (what, "", "", "", "-"))

    def rate_as_read(self, *names):
        for what in names:
            low, high, page = self.product.limit(what)
            most = self.product.limit("junction")[1]
            if what == "ambient" and high and most and number(high) > number(most):
                self.notes.append("The document has %s for the air, more than its junction may have: here it is that of the junction." % words(high))
                high = most
            if what in ("junction", "ambient"):
                self.rate(what, "%s..%s" % (low or "", high or "") if low or high else None, page)
            else:
                self.rate(what, high, page)

    def to_board(self, *items):
        """`theta-jb` from the first of these items that the document has."""
        if standing(self.product):
            # What it has there leads to the tab, which is in the air.
            return
        for item in items:
            line = (self.product.lines(item) or [None])[0]
            if line and (line.typical or line.most):
                self.ratings["theta-jb"] = self.atom("theta_jb", line.typical or line.most)
                return

    def guess_board(self):
        """`theta-jb` of a case with a pad below for which the document has no number."""
        if "theta-jb" in self.ratings or "EP" not in [one[0] for one in self.table]:
            return
        for named, kelvin in BELOW:
            if re.match(named, self.product.case_name):
                self.ratings["theta-jb"] = self.atom("theta_jb", "%sC/W" % plain(kelvin))
                self.estimate("How well the pad below takes the heat is an estimate, %s K for each watt: the document has no number for it." % plain(kelvin))

    def draw(self, pads):
        if "EP" in pads and "theta-ja" in self.ratings and "theta-jb" not in self.ratings:
            raise Missing("how well the pad below takes the heat, theta_jc_bottom, theta_jc or theta_jb")
        pads = sorted(pads, key=lambda pad: (not pad.isdigit(), int(pad) if pad.isdigit() else 0))
        # The dot lies beside pad 1, that of a diode beside its cathode.
        ends = [(pad, name) for pad, name, kind in self.table if kind != "no-connect"]
        marked = next((pad for pad, name in ends if name == "K"), pads[0]) if self.cls in ("diode", "led") and len(ends) == 2 else pads[0]
        self.lands, self.land_notes = footprint(self.product, pads, marked)
        self.body = body(self.product)
        if wired(self.product):
            self.leads = min(self.product.size("leads_down"), CUT)
        if standing(self.product):
            self.at, self.leads = " at 0mm 0mm %s" % mm(STANDS), CUT
            self.notes.append("It stands on its leads, and its tab has no heat sink: what theta-ja says is what it bears. That it stands %s mm above the board and its leads are cut %s mm below that are estimates." % (plain(STANDS), plain(CUT)))
        back = behind(self.product, pads)
        if back is not None:
            self.at = " at %s 0mm 0mm" % mm(back)
        self.room = narrowest(self.product, pads)

    def template(self):
        """All that has to be alike for two numbers to be one part."""
        return repr((self.cls, self.pins, self.needs, self.model, self.behavior, sorted(self.ratings), self.params, self.extra))


def shopping(shop, maker, num):
    for row in shop:
        if row["number"] == num and row.get("maker", maker).lower() in ("", maker.lower()):
            return row
    return {}


# The table beside the packages: a price changes from day to day, a part does not.
PRICE_COLUMNS = ("lcsc", "maker", "mpn", "as_of", "usd", "note")


def price_rows(parts, shop):
    """What the shop said of these numbers, as rows of prices.csv."""
    out = []
    for part in parts:
        maker, number = part.product.sheet.about["maker"], part.product.number
        row = shopping(shop, maker, number)
        if row.get("usd"):
            out.append({"lcsc": row.get("lcsc", ""), "maker": maker, "mpn": number, "as_of": row["as_of"], "usd": row["usd"], "note": ""})
    return out


def price_key(row):
    """What is sold by LCSC goes by its number there, all else by maker and order number."""
    lcsc = row["lcsc"]
    return (0, int(lcsc[1:]), "", "") if lcsc else (1, 0, row["maker"].lower(), row["mpn"])


def cheapest_first(parts, columns, params, shop):
    """Whoever asks for 30 V gets the first row that has as much, so of those that can stand for each other the cheapest comes first."""
    exact = [key for key, kind in params if key in columns and "at-least" not in kind]
    places = {}
    for i in range(len(parts)):
        places.setdefault(tuple(columns[key][i] for key in exact), []).append(i)

    def usd(i):
        row = shopping(shop, parts[i].product.sheet.about["maker"], parts[i].product.number)
        return float(row["usd"].split()[0].split(":")[1]) if row.get("usd") else float("inf")

    order = list(range(len(parts)))
    for alike in places.values():
        for place, i in zip(alike, sorted(alike, key=usd)):
            order[place] = i
    return order


# How far the assembler's drawings are turned against ours, for most of the packages in the registry whose drawings somebody has compared.
USUAL = (("SOT", "180deg"), ("TSOT", "180deg"), ("SC-70", "180deg"), ("SC70", "180deg"), ("SOIC", "270deg"), ("SO-", "270deg"), ("SOP", "270deg"), ("ESOP", "270deg"), ("HSOP", "270deg"), ("TSSOP", "270deg"),
         ("VSSOP", "270deg"), ("MSOP", "270deg"), ("SSOP", "270deg"), ("WSON", "270deg"), ("VSON", "270deg"), ("X2SON", "270deg"), ("SON", "270deg"), ("DFN", "270deg"), ("TO-252", "270deg"), ("DPAK", "270deg"))


def usual(product):
    name = case_name(product).upper()
    return next((angle for begin, angle in USUAL if name.startswith(begin)), "0deg") + " guessed"


def source(part, shop):
    p, about = part.product, part.product.sheet.about
    row = shopping(shop, about["maker"], p.number)
    out = ['maker "%s"; mpn "%s"%s' % (about["maker"], p.number, '; lcsc "%s"' % row["lcsc"] if row.get("lcsc") else "")]
    if "off-board" in part.extra:
        if not row.get("supplier"):
            raise Missing("in shop.csv who sells %s: it is ordered beside the board" % p.number)
        out[0] += '; supplier "%s"' % row["supplier"]
    by_hand = part.leads and not row.get("cpl")
    if row.get("lcsc"):
        out.append("by-hand" if by_hand else "cpl " + (row.get("cpl") or usual(p)) + ("; basic" if row.get("basic") == "1" else ""))
    return out + ['datasheet "%s"' % about["address"]]


def shape_name(part):
    """What its footprint is called: the case, and what else makes another of it, such as the length of a shaft."""
    return getattr(part, "shape", "") or case_name(part.product)


def block(head, lines):
    return ["%s {" % head] + ["    " + line for line in lines] + ["}"]


def wrap(text, width=125):
    out, line = [], "//"
    for word in text.split():
        if len(line) + len(word) + 1 > width:
            out.append(line)
            line = "//"
        line += " " + word
    return out + [line]


def merge(parts, name, shop):
    """The lines of one part of the package, and its catalog if it has one."""
    first = parts[0]
    atoms = {key: [part.atoms[key] for part in parts] for key in first.atoms}
    # In a part with a catalog each parameter is a column of it.
    columns = {key: texts for key, texts in atoms.items() if len(set(texts)) > 1 or (len(parts) > 1 and key in first.always)}
    if len(parts) > 1 and not any(key in columns for key, _ in first.params) and any(line.startswith("param") for line in first.extra):
        # What a catalog is searched by comes first; here nothing but the order number tells its rows apart.
        first.params = [("version", "text")] + first.params
        columns = {"version": [part.product.number for part in parts], **columns}
    fill = {key: key.replace("_", "-") if key in columns else texts[0] for key, texts in atoms.items()}

    def put(text):
        return re.sub(r"\{(\w+)\}", lambda m: fill[m.group(1)], text)

    cases = {}
    for part in parts:
        cases.setdefault(shape_name(part), part)
    lines = ["class " + first.cls, 'brief "%s"' % (first.brief if len(parts) == 1 else "%s, %s; and %d more" % (first.product.sheet.name, first.brief.split(", ", 1)[1], len(parts) - 1))]
    rows = []
    if len(parts) > 1:
        shop = [dict(row, cpl=row.get("cpl") or usual(by[row["number"]])) if row.get("lcsc") and row["number"] in by else row for by in [{part.product.number: part.product for part in parts}] for row in shop]
        lines += ["param %s %s" % (key.replace("_", "-"), kind) for key, kind in first.params if key in columns]
        lines.append('catalog "%s.csv"' % name.lower())
        maker = first.product.sheet.about["maker"]
        many = len(cases) > 1
        found = [shopping(shop, maker, part.product.number) for part in parts]
        shown = [c for c in ("lcsc", "cpl", "basic") if any(row.get(c) for row in found)]
        rows.append(["mpn"] + shown + (["footprint"] if many else []) + [key.replace("_", "-") for key in columns])
        for i in cheapest_first(parts, columns, first.params, shop) if any(key in columns for key, _ in first.params) else range(len(parts)):
            part = parts[i]
            rows.append([part.product.number] + [found[i].get(c, "") for c in shown] + ([shape_name(part)] if many else [])
                        + [columns[key][i] for key in columns])
    for key, kind in first.params:
        if key in first.always and key not in columns:
            lines.append("param %s %s %s" % (key.replace("_", "-"), kind.split(" at-least")[0], first.atoms[key]))
    lines += [put(pin) for pin in first.pins]
    lines += first.extra + (["through " + first.through] if first.through else [])
    lines += [put(need) for need in first.needs]
    # Whoever uses the part reads these with `nihilo explain`, and in the report of each device that has it.
    lines += ['assumes "%s"' % text.replace('"', "'") for text in dict.fromkeys(note for part in parts for note in part.notes + part.estimates)]
    if first.model:
        lines += block("model", [put(line) for line in first.model])
    lines += [put(line) for line in first.behavior]
    if first.ratings:
        lines.append("rating { %s }" % "; ".join("%s %s" % (what, put(first.ratings[what])) for what in RATINGS if what in first.ratings))
    if len(parts) == 1:
        lines += block("source", source(first, shop))
    else:
        sells = ""
        if "off-board" in first.extra:
            sellers = {row.get("supplier") for row in found}
            if len(sellers) != 1 or not all(sellers):
                raise Missing("in shop.csv one who sells all of %s: they are ordered beside the board" % name)
            sells = '; supplier "%s"' % sellers.pop()
        lines += block("source", ['maker "%s"%s; datasheet "%s"' % (first.product.sheet.about["maker"], sells, first.product.sheet.about["address"])])
    shapes = []
    for case, part in cases.items():
        w, d, h = part.body
        shape = "body %s x %s x %s%s%s color \"%s\"" % (mm(w), mm(d), mm(h), part.at if getattr(part, "at", "") else "",
                                                        " leads " + mm(part.leads) if part.leads else "", part.color)
        shapes.append(shape)
        for note in part.land_notes:
            lines += wrap(note)
        # A cell lies in a holder, and has no copper of its own.
        if part.lands:
            own = part.top if any(one.top != first.top for one in cases.values()) else []
            lines += block('footprint "%s"' % case, part.lands + ([shape] + own if len(cases) > 1 else []))
    lines.append(shapes[0])
    lines += first.top
    return block("part " + name, lines), rows


def cell(text):
    """One of a CSV: some order numbers have a comma."""
    return '"%s"' % text if "," in text else text


def number_table(names, parts):
    out = ["part,what,pin,low,high,page"]
    for name, group in names:
        for part in group:
            who = name if len(group) == 1 else part.product.number
            out += ["%s,%s,%s,%s,%s,%s" % ((cell(who),) + line) for line in part.limits]
    return out


def document(about):
    """How the first comment names what the numbers come from."""
    words = [about.get("document", "-"), about.get("revision", "-"), about.get("date", "-")]
    words = [w if i != 1 else "revision " + w for i, w in enumerate(words) if w not in ("-", "?", "")]
    return "%s, %s" % (about["maker"], ", ".join(words) if words else "a document without number or date")


def write(parts, shop, title, bench):
    """All files of the package: path below its directory -> text."""
    sheet = parts[0].product.sheet
    groups = {}
    for part in parts:
        groups.setdefault(part.template(), []).append(part)
    base, files, names = camel(sheet.name), {}, []
    for group in groups.values():
        tail = "" if len(groups) == 1 else camel(group[0].product.number)
        name = base if not tail else tail if tail[:2].lower() == base[:2].lower() else base + tail
        names.append((name, group))
    out = ['package "1.0.0"', 'brief "%s"' % title]
    uses = sorted({use for part in parts for use in part.uses})
    out += [""] + ["use " + use for use in uses] if uses else []
    second = sheet.about.get("title_b", "-")
    out += [""] + wrap("Written by tools/parts from the tables that were read from its datasheet: %s.%s" % (
        document(sheet.about), " The case is drawn in " + second + "." if second not in ("-", "?") else ""))
    for name, group in names:
        lines, rows = merge(group, name, shop)
        out += lines + [""]
        if rows:
            files[name.lower() + ".csv"] = "\n".join(",".join(cell(c) for c in row) for row in rows) + "\n"
    for part in parts:
        files.update(part.files)
    files["package.nhl"] = "\n".join(out).rstrip() + "\n"
    files["test/pins.csv"] = "\n".join(["part,pad,name,kind"] + ["%s,%s,%s,%s" % ((name,) + line) for name, group in names for line in group[0].table]) + "\n"
    files["test/limits.csv"] = "# %s\n" % document(sheet.about) + "\n".join(number_table(names, parts)) + "\n"
    files["test/nihilo.toml"] = '[device]\nname = "%s-test"\nversion = "0.1.0"\nhardware = "main.nhl"\n' % directory(sheet.name)
    room = min(part.room for part in parts)
    for path, text in bench(names).items():
        if room < CLEARANCE:
            text = text.replace("    board { test-points none }\n", "    board {\n        test-points none\n        // The pads of the part leave no more.\n        rules { clearance %s }\n    }\n" % mm(max(room - 0.0005, 0.1)))
        files["test/" + path] = text.rstrip() + "\n"
    return files


def call(name, group, part):
    return '%s(mpn: "%s")' % (name, part.product.number) if len(group) > 1 else name


def stacked(volts):
    """Nets, their lines in a device, the supplies in its harness and the lines that set them, for a voltage that a supply of the
    bench (30 V) may not reach alone: as many as it takes stand on each other."""
    many = max(1, math.ceil(volts / 30))
    nets = ["V%d" % (i + 1) for i in range(many)]
    device = "".join("    net %s %s\n" % (net, si(volts * (i + 1) / many, "V", 5)) for i, net in enumerate(nets))
    harness = "".join("        s%d: BenchSupply\n        s%d.P -- %s\n        s%d.N -- %s\n" % (i + 1, i + 1, net, i + 1, nets[i - 1] if i else "GND") for i, net in enumerate(nets))
    return nets, device, harness, "".join("    set s%d.volts %s\n" % (i + 1, si(volts / many, "V", 5)) for i in range(many))


def shelf(name):
    """The rows of a catalog of `passive`."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "registry", "passive", name)
    with open(path, encoding="utf-8") as one:
        return list(csv.DictReader(one))


def resistors():
    """Ohms of the series E12 that `passive` has with 1 %."""
    has = [number(row["value"] + "ohm") for row in shelf("resistors.csv") if row["tolerance"] == "1%"]
    return [ohms for ohms in has if any(abs(ohms / 10.0 ** math.floor(math.log10(ohms) + 1e-9) / step - 1) < 1e-6 for step in E12)]


def capacitor_above(farads):
    """The smallest capacitance that `passive` has and that is not below this one, or None."""
    return min((has for has in (number(row["value"]) for row in shelf("capacitors.csv")) if has > 0.99 * farads), default=None)


E12 = (1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2)


def lockout(part, least, start=None):
    """Above which input it starts and below which it stops: every number of the document that there is, and an estimate for the other."""
    p = part.product
    begins, ends, gap = p.value("lockout_rise"), p.value("lockout_fall"), p.value("lockout_hysteresis")
    if begins and not ends:
        ends = begins - (gap or 0.05 * begins)
        if not gap:
            part.estimate("At which input it stops is an estimate, a twentieth below where it starts.")
    elif ends and gap:
        begins = begins or ends + gap
    elif ends and not begins:
        begins = max(0.95 * (start or least), 1.05 * ends)
        part.estimate("At which input it starts is an estimate, %s; that it stops at %s is the document's." % (words(si(begins, "V", 3)), words(si(ends, "V"))))
    elif not begins:
        begins, ends = 0.95 * (start or least), 0.88 * least
        part.estimate("At which input it starts is an estimate, a twentieth below the lowest.")
    line = (p.lines("lockout_rise") or [None])[0]
    if line and line.most and number(line.most) > least and not start:
        part.notes.append("One piece or another starts only at %s, more than the %s at which it goes on working: a battery that is nearly empty may not start it." % (words(line.most), words(si(least, "V"))))
    return begins, min(ends, 0.98 * begins)


def no_lockout(part):
    begins = part.product.value("lockout_rise")
    if begins:
        part.notes.append("Left out: that it stays off below %s." % words(si(begins, "V")))


def stocked(ohms):
    """The nearest of them."""
    return min(resistors(), key=lambda one: abs(math.log(one / ohms)))


def words(text):
    """`30V` as a sentence has it, `30 V`."""
    found = split(text)
    return "%s %s" % found if found else text


def directory(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def floor(value):
    """Two digits, never more than the value."""
    size = 10 ** (math.floor(math.log10(value)) - 1)
    return plain(math.floor(value / size + 1e-9) * size, 3)


def derived_theta(part):
    """Of an old document that has only a dissipation: what brings the junction to 125 degrees with that in air of 25."""
    watts = part.product.limit("watts")[1]
    if "theta-ja" in part.ratings or not watts:
        return
    top = part.product.limit("junction")[1]
    theta = plain(math.ceil((number(top or "125C") - 25) / number(watts) - 1e-9))
    part.rate("theta-ja", "%sC/W" % theta, None)
    if not top:
        part.rate("junction", "..125C", None)
    part.estimate("The document has no thermal resistance%s, only that it takes %sW: that this counts for air of 25 C and ends at %s C is an estimate, and %s C/W follow from it." % (
        "" if top else " and no limit of the junction", plain(number(watts)), plain(number(top or "125C")), theta))


# K/W in still air where the document has none: what other chips of this registry have in such a case.
THETA = {"SOT-23-6": 200.0, "DFN-8": 60.0, "SOIC-8": 170.0, "SOP-8": 170.0, "SO-8": 170.0, "SO8": 170.0, "DFN3x3-8": 60.0}


def usual_theta(product):
    return THETA.get(re.sub("(?<=SOT-23-6)L$|(?<=DFN-8)L$", "", product.case_name))


def assumed_theta(part):
    """The heat of a chip of whose thermal resistance its document says nothing."""
    usual = usual_theta(part.product)
    if "theta-ja" in part.ratings or not usual:
        return
    part.rate("theta-ja", plain(usual) + "C/W", None)
    if "junction" not in part.ratings:
        part.rate("junction", "..125C", None)
    part.estimate("How warm it gets is an estimate, %s K for each watt: the document has no number for it." % plain(usual))


def derived_watts(part):
    """What brings the junction from 25 degrees to its limit in still air, where the document has no number."""
    p = part.product
    junction, theta = number(p.limit("junction")[1] or "150C"), p.high("theta-ja")
    if p.limit("watts")[1]:
        part.rate_as_read("watts")
    elif theta:
        part.rate("watts", floor((junction - 25) / theta) + "W", None)
        part.notes.append("`watts` is what warms the junction from 25 C to its limit in still air: the document names no dissipation of its own.")
