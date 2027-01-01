"""The command that puts a program into the RAM of an STM32G431 is run by the real OpenOCD: probe.py COMMAND IMAGE. What stands at the wires of its debugger is played here, over JTAG (`remote_bitbang`,
for the probe of ST cannot be played): the debug port of ADIv5 (Arm IHI 0031), and of the chip its RAM, the debug registers of a Cortex-M4 (Armv7-M, chapter C1) and DBGMCU (RM0440, 47). It computes
nothing: the first address at which the core is let go has to be that of the program, with the program whole in the RAM. A write to anything else, above all the flash and its registers, is a mistake."""

import socket
import subprocess
import sys
from pathlib import Path

_, command, image = sys.argv
image = Path(image).read_bytes()
RAM, SIZE = 0x2000_0000, 32 << 10
word = lambda at: int.from_bytes(image[at : at + 4], "little")

DHCSR, DCRSR, DCRDR, DEMCR = 0xE000_EDF0, 0xE000_EDF4, 0xE000_EDF8, 0xE000_EDFC
VTOR, AIRCR = 0xE000_ED08, 0xE000_ED0C
PC, XPSR, MSP = 15, 16, 17
# CPUID, MVFR0 and 1 of the Cortex-M4 (TRM r0p1), six breakpoints, four watchpoints; category 2 of the STM32G4.
READS = {0xE000_ED00: 0x410F_C241, 0xE000_EF40: 0x1011_0021, 0xE000_EF44: 0x1100_0011, 0xE000_2000: 0x260, 0xE000_1000: 0x4000_0000, 0xE004_2000: 0x2003_6468}
# What a debugger may write: that of the core from 0xe0000000 on, and DBGMCU, which is there for it.
OWN = [range(0xE000_0000, 0xE000_F000), range(0xE004_2000, 0xE004_2014)]


class Chip:
    def __init__(self):
        self.ram, self.words, self.regs = bytearray(b"\xa5" * SIZE), {}, [0] * 128
        self.halted = self.debugs = self.was_reset = False
        self.started = None

    def read(self, at):
        if RAM <= at < RAM + SIZE:
            return int.from_bytes(self.ram[at - RAM : at - RAM + 4], "little")
        if at == DHCSR:
            said = self.debugs | self.halted << 1 | 1 << 16 | self.halted << 17 | self.was_reset << 25
            self.was_reset = False
            return said
        return self.words.get(at, READS.get(at, 0))

    def write(self, at, value, lanes):
        if RAM <= at < RAM + SIZE:
            for i in lanes:
                self.ram[at - RAM + i] = value >> 8 * i & 0xFF
            return
        assert any(at in own for own in OWN) and len(lanes) == 4, f"{value:#x} is written to {at:#010x}"
        if at == DHCSR:
            assert value >> 16 == 0xA05F
            self.debugs = bool(value & 1)
            halts = bool(value & 2) and self.debugs
            if self.halted and not halts and not value & 4:
                self.goes()
            self.halted = halts or bool(value & 4)
        elif at == DCRSR:
            if value & 1 << 16:
                self.regs[value & 0x7F] = self.words.get(DCRDR, 0)
            else:
                self.words[DCRDR] = self.regs[value & 0x7F]
        elif at == AIRCR:
            assert value >> 16 == 0x05FA
            if value & 4:
                self.halted, self.was_reset, self.words[VTOR] = bool(self.words.get(DEMCR, 0) & 1), True, 0
                self.regs = [0] * 128
                self.regs[XPSR] = 1 << 24
        else:
            self.words[at] = value

    def goes(self):
        if self.started is None:
            wrong = [f"{RAM + i:#010x}" for i, (a, b) in enumerate(zip(self.ram, image)) if a != b]
            assert not wrong, f"the core is let go at {self.regs[PC]:#010x}, and the RAM has {len(wrong)} bytes that are not of the program, from {wrong[0]} on"
            # Of an address to go on at the last bit should be zero (C1.6.3).
            assert self.regs[PC] == word(4) & ~1 and self.regs[MSP] == word(0) and self.words[VTOR] == RAM, (self.regs[:18], self.words)
            assert self.regs[XPSR] & 1 << 24, "in Thumb state"
            assert set(self.ram[len(image) + 3 :]) == {0xA5}, "something else is in the RAM"
        else:
            raise AssertionError("it is let go twice")
        self.started = self.regs[PC]


class Port:
    """The debug port and the one access port that is used, AHB-AP."""

    def __init__(self, chip):
        self.chip, self.select, self.control, self.csw, self.tar, self.last = chip, 0, 0, 0x2300_0040, 0, 0

    def debug(self, reads, at, value):
        if reads:
            # Their acknowledgements follow the two requests for power.
            self.last = {4: self.control | (self.control & 0x5000_0000) << 1, 8: self.select}.get(at, self.last if at == 12 else 0)
        elif at == 4:
            self.control = value & 0x5000_0F00
        elif at == 8:
            self.select = value

    def moves(self, count):
        # Every AP counts on through 1 KiB, and that of a Cortex-M4 through 4.
        self.tar = self.tar & ~0xFFF | self.tar + count & 0xFFF

    def access(self, reads, at, value):
        at |= self.select & 0xF0
        if self.select >> 24:
            self.last = 0
        elif at == 0x0C:
            size, steps = 1 << (self.csw & 7), self.csw >> 4 & 3
            if reads:
                self.last = 0
            # Packed: four bytes in one go.
            for _ in range(4 // size if steps == 2 else 1):
                base, lanes = self.tar & ~3, range(self.tar & 3, (self.tar & 3) + size)
                if reads:
                    got = self.chip.read(base)
                    self.last |= sum(got & 0xFF << 8 * i for i in lanes)
                else:
                    self.chip.write(base, value, lanes)
                if steps:
                    self.moves(size)
        elif 0x10 <= at < 0x20:
            base = self.tar & ~15 | at & 12
            if reads:
                self.last = self.chip.read(base)
            else:
                self.chip.write(base, value, range(4))
        elif reads:
            self.last = {0x00: self.csw, 0x04: self.tar, 0xF8: 0xE00F_F003, 0xFC: 0x2477_0011}.get(at, 0)
        elif at == 0x00:
            self.csw = value & 0x7F00_0F37 | 0x40
        elif at == 0x04:
            self.tar = value


# IEEE 1149.1, figure 6-1: where TMS leads to, for 0 and 1.
NEXT = {
    "reset": ("idle", "reset"), "idle": ("idle", "dr"), "dr": ("dr-capture", "ir"), "ir": ("ir-capture", "reset"),
    **{f"{x}-{a}": (f"{x}-{b}" if b != "idle" else b, f"{x}-{c}" if c != "dr" else c) for x in ("dr", "ir") for a, b, c in (
        ("capture", "shift", "exit1"), ("shift", "shift", "exit1"), ("exit1", "pause", "update"),
        ("pause", "pause", "exit2"), ("exit2", "shift", "update"), ("update", "idle", "dr"))},
}  # fmt: skip


class Taps:
    """Two in a chain: the core with 4 bits of instruction, which hears TDI last and speaks to TDO, and the one for the pins with 5."""

    def __init__(self, port):
        self.port, self.state, self.core, self.pins = port, "reset", 0xE, 0x1F
        self.bits, self.count = 0, 1

    def tdo(self):
        return self.bits & 1

    def clock(self, tms, tdi):
        at = self.state
        if at == "reset":
            self.core, self.pins = 0xE, 1
        elif at == "ir-capture":
            self.bits, self.count = 0b1 | 0b1 << 4, 9
        elif at == "dr-capture":
            core, n = {0xE: (0x4BA0_0477, 32), 0x8: (0b010, 35), 0xA: (self.port.last << 3 | 0b010, 35), 0xB: (self.port.last << 3 | 0b010, 35)}.get(self.core, (0, 1))
            pins, m = (0x0646_8041, 32) if self.pins == 1 else (0, 1)
            self.bits, self.count = core | pins << n, n + m
        elif at.endswith("shift"):
            self.bits = (self.bits | tdi << self.count) >> 1
        self.state = NEXT[at][tms]
        if self.state == "ir-update":
            self.core, self.pins = self.bits & 15, self.bits >> 4 & 31
        elif self.state == "dr-update" and self.core in (0x8, 0xA, 0xB):
            got = self.bits & (1 << 35) - 1
            reads, register, value = got & 1, (got >> 1 & 3) << 2, got >> 3
            if self.core == 0xA:
                self.port.debug(reads, register, value)
            elif self.core == 0xB:
                self.port.access(reads, register, value)


door = socket.create_server(("127.0.0.1", 0))
door.settimeout(60)
before = "openocd -f interface/stlink.cfg "
assert command.startswith(before)
played = f'exec openocd -c "adapter driver remote_bitbang; remote_bitbang host 127.0.0.1; remote_bitbang port {door.getsockname()[1]}" ' + command.removeprefix(before)
openocd = subprocess.Popen(["sh", "-c", played], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
chip = Chip()
taps, clock = Taps(Port(chip)), 0
try:
    wires, _ = door.accept()
    wires.settimeout(60)
    wires.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    while come := wires.recv(65536):
        said = b""
        for c in come:
            if 0x30 <= c < 0x38:
                tck, tms, tdi = c >> 2 & 1, c >> 1 & 1, c & 1
                if tck and not clock:
                    taps.clock(tms, tdi)
                clock = tck
            elif c == ord("R"):
                said += b"01"[taps.tdo() : taps.tdo() + 1]
        if said:
            wires.sendall(said)
except (AssertionError, TimeoutError):
    openocd.kill()
    print(openocd.communicate()[0], file=sys.stderr)
    raise
said = openocd.communicate(timeout=60)[0]
print(said)
assert openocd.returncode == 0 and chip.started is not None, "OpenOCD has not come to its end"
