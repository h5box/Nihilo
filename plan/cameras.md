# How a package says what a camera sees

Decided on 27 December; `lens`, the three rules of `check` and the two packages were built on that evening, the rest is under way. It is tried on the Raspberry Pi Camera Module 3, whose
product brief of June 2024 (pages 3 to 5) is public.

One new statement in a part, `lens`. All the rest is there already: `body`, `mount`, `rating`, `source`, `off-board`.

```
part Camera3 {
    class sensor
    brief "Raspberry Pi Camera Module 3, 12 megapixels, on a flat cable of 200 mm"
    lens {
        at 0mm 2.47mm 6.98mm            // of the glass, from the middle of the module and its upper face: page 4
        looks z up back y               // out of that face. Which edge of the picture is up the brief does not say: upright with the cable leaving downwards is an estimate
        view 66deg x 41deg              // the whole picture, page 5; the diagonal of 75deg is a check
        pixels 4608 x 2592              // page 3
        mode 1920 x 1080 at 50Hz        // page 3; the first one is what a brain gets that does not ask
        mode 1280 x 720 at 100Hz
        sharp 100mm..                   // page 5
    }
    body 25mm x 23.86mm x 6.98mm
    rating { ambient 0C..50C }
}
part Camera3Wide { .. lens { at 0mm 2.47mm 8.3mm; view 102deg x 67deg; sharp 50mm..; .. } .. }
```

**Where it sits** says the device or the machine, as for all others. On a board: `place eye at ..`, and it looks out of the board. In a machine, where it hangs on a cable, it needs
what a unit has: a link, `at 30mm 0mm 45mm turn y 90deg`, so that it moves along. `turn` is all that is needed to say which way it looks, `check` prints it in words
("looks along +x of `head`, up is +z"), and `view` draws the pyramid, for a picture that is upside down is the mistake that everybody makes.

**What follows from it**

- `check`: an `opening window` that the pyramid does not fit through; a solid of its own link in the picture; `mode` with another shape than `view`, of which nobody says what is cut off.
- the scene: a picture for each `1 / Hz` of simulated time, with the time at which it was taken, to the brain by the wire of [view.md](view.md). Straight lines stay straight: a pinhole.
- the scenario: `expect eye sees cup by 2s`, that is, its middle is in the picture and nothing in front of it. That needs no picture and gives the same answer on every machine.

**Noise and exposure**, since 1 January: `light 16lxs noise 0.98% gain ..16` in `lens`, by what Raspberry Pi has measured on the sensor, and `light 300lx` in a `scene` (crates/nihilo/src/exposed.rs). Both are there unless somebody asks for pictures without them.

**What nobody claims.** Blur, the bending of a wide lens and the shutter that goes line by line are left out, and the page says so. The brief does not tell what the two
smaller modes cut off, what the module draws, how long a picture takes to the brain, or the names of its 15 contacts: a package would leave these out by name (`assumes`), and the time to the
brain is a number of the machine, not of the part: `late 60ms` of the unit, since 1 January. The two wires that set the camera up and the fast pairs of its picture are not simulated.

**Decided** (coordinator, 27 December)

1. `lens` is a statement of the part: nothing electrical depends on it, and the page has to know it before anything runs.
2. A camera is a device of its own with one part, which is what a bought module is. It hangs on a link as every other unit does, so there is no word `see`: `expect eye sees cup by 2s`
   names the unit.
3. The angle that the maker names, not the focal length: 4.74 mm and 4608 pixels of 1.4 um come to 68 degrees by the pinhole, the maker says 66.

Work, for 31 December: the statement with its tests, the package and `check` as above (parts); the picture out of the scene (boards); its way to the brain over the wire (chips); `expect .. sees ..` (robots, done 27 December, with the `scene` that stands still).
