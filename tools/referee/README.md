# Referee

Programs that judge finished packages of `examples/sentinel` and of a second device,
`devices/lampe`, and share no code with the compiler, except that the solids are read with
`crates/nihilo-mech/tests/bodies.py`. They were written for one review, quickly; they are kept
so that a later version can be judged in the same way. Nothing builds or tests them.

    nihilo -C examples/sentinel fab
    nihilo -C tools/referee/devices/lampe fab
    NIHILO_PYTHON=.venv/bin/python python3 tools/referee/judge.py \
        examples/sentinel/build/fab tools/referee/devices/lampe/build/fab OUT

It takes about four minutes. It needs what CI installs for its referees, the footprint library
of KiCad (`kicad-footprints`) for `lands.py`, and the Python of the system for `pcbnew`.
`ok` and `LOOK` are verdicts; `read` means that there are numbers to compare by hand.

| script | question |
|---|---|
| `nets.py`, `*_ref.py` | is the circuit in the Gerber and drill files the one in the netlist written by hand? |
| `masks.py`, `gap.py`, `plots.py` | openings, paste, silkscreen; gaps between nets; the same picture as KiCad draws? |
| `drc.py`, `drcfault.py` | KiCad's rules with the limits of the factory, and with a planted fault |
| `lands.py`, `cpl.py` | land patterns against KiCad's library; does every row of the placement list hit its pads? |
| `m1.py`, `m2.py`, `screw.py`, `print.py` | solids, collisions, screws, walls and bridges |
| `jig.py`, `probes.py`, `pp.py` | the jig: holes, pads under the contacts, wrong ways to lay the board in |
| `drop.py`, `caps.py`, `spice/` | loss in VBUS, capacitance of tracks, power-up, plugging in, sounder |
| `stack.py`, `stub.c` | stack of the firmware; arithmetic of the image in QEMU |

## When a device changes

- `*_ref.py`, the positions of screws and of the display in `m2.py` and `screw.py`, and the
  circuits in `spice/` are written by hand from the source. Change them with it, from the source
  and not from the package: otherwise they agree with everything.
- `m2.py` takes parts at their largest: the sounder 0.15 mm and the display 0.2 mm wider on each
  side. At commit 7f78f04 it finds BZ1 and U3 of the sample in each other's way (nominal gap
  0.10 mm). With a gap of 0.3 mm it still does, by 0.05 mm; then look at the numbers.
- What only a new scenario shows, such as heat while the alarm sounds, no script here looks for.
- `cpl.py` compares 0603 capacitors with the lands of resistors and says 0.03 mm about each. More
  than that would be a fault, and `judge.py` leaves the capacitors to you.
