"""Full-wave referee for the emission estimates.

NEC2, the method of moments for thin wires, by way of PyNEC (`pip install PyNEC`). The
board is a grid of wires that lies about a metre above a floor of metal. One cable hangs
down from its edge and ends on the floor, or two leave it level, in opposite directions. A
driver of one volt behind a resistor sits either between the board and a wire of its
cable, or at one end of a track above the board whose other end has a capacitor. Looks
for the largest field 3 m away, 1 to 4 m high, and prints it in millivolts per metre: the
tables for the tests of `src/antenna.rs` and `src/emissions.rs`. Takes a few minutes. Not
part of the tests.

    python3 antenna.py cables                > signals that leave the board
    python3 antenna.py tracks 120            > signals on it, that many random ones, at
                                               frequencies at which cables radiate best
    python3 antenna.py tracks 60 30 50       > the same between 30 and 50 MHz, with the
                                               worst length of cable
    python3 antenna.py slots [cell in mm, 2] > a track across a slot in the ground

How good it is itself: segments of half the length at the ends of cables change their
fields by up to 0.5 dB, cells of 2 mm instead of 4 those of tracks by -1.9 to +1.5 dB.
Two wires side by side need segments side by side, short ones where the driver is.
"""
import sys

import numpy as np
import PyNEC

BOARDS = ((0.060, 0.040), (0.100, 0.060), (0.080, 0.052))
THICK, WIDTH = 1.6e-3, 0.25e-3
HEIGHT = 1.0
WIRE_RADIUS = 0.4e-3
PAIR_GAP = 2.5e-3


class Antenna:
    def __init__(self, size, cell, cables=(), length=1.0, slot=None):
        """Of level cables or of the one that hangs down, which is as long as the board is high."""
        self.nec = PyNEC.nec_context()
        self.wires = self.nec.get_geometry()
        self.size, self.length, self.tags, self.fields = size, length, 0, 0
        self.height = height = HEIGHT if len(cables) == 2 else length
        nx, ny = (round(s / cell) for s in size)
        # As much wire as a closed sheet has surface.
        radius = cell / (2 * np.pi)

        def grid(a, b):
            if not slot or not crosses(a, b, slot):
                self.wire((*a, height), (*b, height), 1, radius)

        for i in range(nx + 1):
            for j in range(ny + 1):
                if i < nx:
                    grid((i * cell, j * cell), ((i + 1) * cell, j * cell))
                if j < ny:
                    grid((i * cell, j * cell), (i * cell, (j + 1) * cell))
        self.cables = [self.cable(x, y) for x, y in cables] if len(cables) < 2 else [self.level(x, y) for x, y in cables]

    def wire(self, a, b, parts, radius):
        self.tags += 1
        self.wires.wire(self.tags, parts, *a, *b, radius, 1.0, 1.0)
        return self.tags

    def cable(self, x, y):
        return self.wire((x, y, self.height), (x, y, 0.0), round(self.height / 0.025), WIRE_RADIUS)

    def hanging(self, x, y, end):
        """In pieces that are short at both ends. Returns the first."""
        half, steps, step = (self.height - end) / 2, [0.0], PAIR_GAP
        while steps[-1] + step < half:
            steps.append(steps[-1] + step)
            step = min(1.5 * step, 0.02)
        steps = np.array(steps) * half / steps[-1]
        heights = np.concatenate([self.height - steps, (end + steps)[-2::-1]])
        return [self.wire((x, y, a), (x, y, b), 1, WIRE_RADIUS) for a, b in zip(heights, heights[1:])][0]

    def level(self, x, y):
        """Goes straight away from the edge."""
        w, h = self.size
        far = {0.0: (-self.length, y), w: (w + self.length, y)}.get(x) or (x, -self.length if y == 0.0 else h + self.length)
        return self.wire((x, y, self.height), (*far, self.height), 40, WIRE_RADIUS)

    def resistor(self, tag, ohms, farads=0.0):
        self.nec.ld_card(0, tag, 1, 1, ohms, 0, farads)

    def track(self, a, b, cell):
        """Returns source and load. A flat strip acts like a wire of a quarter of its width."""
        top, radius = self.height + THICK, WIDTH / 4
        source = self.wire((*a, self.height), (*a, top), 1, radius)
        self.wire((*a, top), (*b, top), round(np.hypot(b[0] - a[0], b[1] - a[1]) / cell), radius)
        return source, self.wire((*b, top), (*b, self.height), 1, radius)

    def close(self):
        self.nec.geometry_complete(1)
        self.nec.gn_card(1, 0, 0, 0, 0, 0, 0, 0)

    def solve(self, hertz, source):
        self.nec.ex_card(0, source, 1, 0, 1.0, 0, 0, 0, 0, 0)
        self.nec.fr_card(0, 1, hertz / 1e6, 0)
        self.nec.xq_card(0)

    def largest(self, step):
        """Volts per metre, upright or level, all around."""
        most = 0.0
        for angle in np.radians(np.arange(0, 360, step)):
            c, s = np.cos(angle), np.sin(angle)
            x, y = self.size[0] / 2 + 3 * c, self.size[1] / 2 + 3 * s
            self.nec.ne_card(0, 1, 1, 13, x, y, 1.0, 0, 0, 0.25)
            e = self.nec.get_near_field_pattern(self.fields)
            self.fields += 1
            ex, ey, ez = (np.array(v()).ravel() for v in (e.get_field_x, e.get_field_y, e.get_field_z))
            most = max(most, abs(ez).max(), abs(c * ey - s * ex).max())
        return most


def crosses(a, b, slot):
    """Whether a piece of the grid goes over the slot: x, and y from and to."""
    x, low, high = slot
    return a[1] == b[1] and min(a[0], b[0]) < x < max(a[0], b[0]) and low < a[1] < high


def driven(size, hertz, length, ohms, pair):
    """The driver feeds a wire that goes to the floor, or one that ends just above it
    beside another that connects the board with the floor."""
    a, y, end = Antenna(size, 0.01, length=length), size[1] / 2, 0.01 if pair else 0.0
    source = a.hanging(0.0, y, end)
    if pair:
        a.wire((0.0, y, end), (0.0, y, 0.0), 4, WIRE_RADIUS)
        a.hanging(-PAIR_GAP, y, end)
        source = a.wire((0.0, y, length), (-PAIR_GAP, y, length), 1, WIRE_RADIUS)
    a.close()
    a.resistor(source, ohms)
    a.solve(hertz, source)
    return a.largest(30)


def signal(size, cell, hertz, ends, cables, ohms, farads, length=1.0, slot=None):
    antenna = Antenna(size, cell, cables, length, slot)
    source, load = antenna.track(*ends, cell)
    antenna.close()
    antenna.resistor(source, ohms)
    antenna.resistor(load, 1e-3, farads)
    antenna.solve(hertz, source)
    return antenna.largest(30)


def resonances(size, cell, cables):
    """Where cables radiate more than at frequencies beside."""
    hertz = np.geomspace(35e6, 1e9, 110)
    field = []
    for f in hertz:
        a = Antenna(size, cell, cables)
        a.close()
        a.solve(f, a.cables[0])
        field.append(a.largest(60))
    return [f for f, (a, b, c) in zip(hertz[1:], zip(field, field[1:], field[2:])) if b > max(a, c)]


def cable_table():
    single = [(size, 25.0, False) for size in ((0.060, 0.040), (0.100, 0.060), (0.150, 0.100))]
    pairs = [(BOARDS[0], ohms, True) for ohms in (25.0, 100.0, 500.0, 2000.0)] + [((0.100, 0.060), 500.0, True)]
    for mhz in (30, 35, 40, 50, 65, 80, 110, 150, 230, 300, 400, 550, 700, 1000):
        lengths = np.arange(0.6, 1.41, 0.025)
        most = [max(driven(size, mhz * 1e6, length, *how) for length in lengths) for size, *how in single + pairs]
        print(f"({mhz}.0, [{', '.join(f'{m * 1e3:.1f}' for m in most)}]),", flush=True)


def track_table(count, band=None):
    """Millimetres of the board, MHz, driver, load, cable, second cable or -1 -1, ohms,
    pF, mV/m in the worst case; one line per track."""
    cell, random, known = 4e-3, np.random.default_rng(1), {}
    for i in range(count):
        size = BOARDS[i % 3]
        nx, ny = (round(s / cell) for s in size)
        spot = [random.integers(1, nx), random.integers(1, ny)]
        length = random.integers(2, (nx, ny)[i % 2] - 1)
        ends = [list(spot), list(spot)]
        start = random.integers(1, (nx, ny)[i % 2] - length)
        ends[0][i % 2], ends[1][i % 2] = start, start + length
        if random.random() < 0.5:
            ends.reverse()
        x, y = random.integers(0, nx + 1), random.integers(0, ny + 1)
        edges = [(0, y), (nx, y), (x, 0), (x, ny)]
        first = random.integers(4)
        cables = [edges[first]] + ([edges[first ^ 1]] if i % 4 == 3 else [])
        ends, cables = (tuple((a * cell, b * cell) for a, b in points) for points in (ends, cables))
        ohms, farads = float(random.choice([10, 25, 50, 100])), float(random.choice([5, 10, 20, 50]))
        # Where a cable radiates best hardly depends on where it leaves the board.
        if not band and size not in known:
            known[size] = resonances(size, cell, cables[:1])
        hertz = 1e6 * random.uniform(*band) if band else random.choice(known[size])
        # Each cable alone hangs down, two lead away from each other.
        ways = [([c], length) for c in cables for length in (np.arange(1.0, 1.41, 0.1) if band else [1.0])]
        if len(cables) == 2:
            ways += [(cables, length) for length in np.arange(0.6, 1.41, 0.05)]
        field = max(signal(size, cell, hertz, ends, way, ohms, farads * 1e-12, length) for way, length in ways)
        points = [*size, *ends[0], *ends[1], *cables[0], *(cables[1] if len(cables) > 1 else (-1e-3, -1e-3))]
        mm = [f"{v * 1e3:.0f}" for v in points]
        print(*mm[:2], f"{hertz / 1e6:.1f}", *mm[2:], f"{ohms:.0f} {farads:.0f} {field * 1e3:.3g}", flush=True)


def slot_table(cell):
    size, cable = BOARDS[0], [(0.0, 0.020)]
    ends, slot = ((0.012, 0.020), (0.052, 0.020)), (0.033, 0.011, 0.029)
    for hertz in resonances(size, 0.01, cable):
        with_slot, without = (signal(size, cell, hertz, ends, cable, 25.0, 10e-12, slot=s) for s in (slot, None))
        print(f"({hertz / 1e6:.0f}.0, {with_slot * 1e3:.2f}, {without * 1e3:.2f}),", flush=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["cables"]:
        cable_table()
    elif sys.argv[1:2] == ["tracks"] and len(sys.argv) in (3, 5):
        track_table(int(sys.argv[2]), [float(mhz) for mhz in sys.argv[3:]])
    elif sys.argv[1:2] == ["slots"]:
        slot_table(float(sys.argv[2]) * 1e-3 if len(sys.argv) > 2 else 2e-3)
    else:
        sys.exit(__doc__)
