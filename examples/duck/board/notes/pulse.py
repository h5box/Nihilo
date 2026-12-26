#!/usr/bin/env python3
"""What the small transistor behind the breaker of a leg gets when a supply wire touches ground, until the breaker has noticed it, and how far the socket
swings below ground afterwards. My own calculation, for whoever wants to check it: `python3 pulse.py`, a few seconds, nothing else is needed.

From the makers' papers
  TPS259474 (TI): 28.3 mohm; it lets go above twice its limit, 8.14 A here, and the current has ended 500 ns later (t_SC, a usual number; there is no
  largest one, so the second half of the table takes twice as long).
  AO3407A (AOS): 26 to 34 mohm at 10 V, 30 V at most, 25 A in pulses, "limited by junction temperature" of 150 degrees (note C); 125 K/W at most, of which a
  single pulse of 10 us feels 0.0025 (figure 11), a shorter one less, with the root of its time.
My assumptions
  6 to 12 mohm and 15 nH in front of the breaker, 0.1 uF behind it; 10 uF at the socket, half of it gone at 9 V, in the worst case only 0.6 of that; the
  transistor closes while its source falls from 4 V to 2 V; nothing but the wire stops the current. Servos on the same socket make everything smaller.
"""
import math

BATTERY = 12.6
STEP = 0.1e-9


def short_circuit(henry, ohm, late, transistor=0.034, source=0.012, share=1.0):
    """A wire touches ground. Returns: the highest current, us above 25 A, uJ, K, lowest volts at the socket and behind the breaker, most volts over the transistor."""
    behind, socket = BATTERY, BATTERY  # volts behind the breaker and at the socket, which is behind the transistor
    breaker, wire = 0.0, 0.0  # amperes
    t, tripped = 0.0, None
    peak = above = joules = across = 0.0
    lowest, lowest_behind, heat = BATTERY, BATTERY, []
    while t < 25e-6:
        gone = t - tripped - late if tripped is not None else -1.0
        inside = 0.0283 + (10 ** min(5, gone / 50e-9 * 5) * 1e-3 if gone > 0 else 0.0)
        breaker += STEP * (BATTERY - breaker * (source + inside) - behind) / 15e-9
        if inside > 1:
            breaker = max(0.0, breaker)
        open_by = max(0.0, min(1.0, (behind - 2.0) / 2.0))
        through = (behind - socket) / (transistor / max(open_by, 1e-6)) if behind > socket or open_by > 0 else 0.0
        through = max(-60.0, min(through, 200.0))
        behind += STEP * (breaker - through) / 0.1e-6
        wire += STEP * (socket - wire * (ohm + 0.005)) / henry
        socket += STEP * (through - wire - max(0.0, socket - BATTERY - 0.3) / 0.05) / (share * 10e-6 / (1 + (socket / 9.0) ** 2))
        if breaker > 8.14 and tripped is None:
            tripped = t
        watts = max(0.0, through * (behind - socket))
        if int(t / STEP) % 100 == 0:
            heat.append(watts)
        peak, across = max(peak, through), max(across, behind - socket)
        above += STEP * (through > 25)
        joules += STEP * watts
        lowest, lowest_behind = min(lowest, socket), min(lowest_behind, behind)
        t += STEP
    every, warmer = 100 * STEP, 0.0  # the heat of each step of 10 ns, added up with the maker's curve
    for n in range(0, len(heat), 5):
        steps = ((heat[k] - (heat[k - 1] if k else 0.0)) * 125 * 0.0025 * math.sqrt((n - k + 1) * every / 10e-6) for k in range(n + 1))
        warmer = max(warmer, sum(steps))
    return peak, above * 1e6, joules * 1e6, warmer, lowest, lowest_behind, across


print("breaker   wire      parts    highest   above 25 A   heat    silicon   lowest at   behind the   most over the   over the diode   over the capacitor")
print("late by   uH                 current   for                  warmer    the socket  breaker      transistor      to the battery   at the socket")
for late in (500e-9, 1000e-9):
    for henry, ohm in ((0.02e-6, 0.003), (0.05e-6, 0.006), (0.1e-6, 0.012), (0.4e-6, 0.048), (0.8e-6, 0.096)):
        for parts, more in (("usual", {}), ("strong", {"transistor": 0.026, "source": 0.006}), ("weak", {"share": 0.6})):
            a, us, uj, k, low, out, v = short_circuit(henry, ohm, late, **more)
            print(f"{late * 1e9:4.0f} ns   {henry * 1e6:4.2f}      {parts:7s}{a:7.1f} A{us:9.2f} us{uj:8.0f} uJ{k:7.1f} K{low:9.1f} V{out:9.1f} V{v:13.1f} V{BATTERY - low:14.1f} V{-low:17.1f} V", flush=True)
