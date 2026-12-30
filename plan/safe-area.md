# Volts and amperes that a transistor bears at once

What for: a transistor that opens slowly dies while each of its limits is kept. Row 318 of the blind reviews, and line 6 of [LIMITS.md](../docs/LIMITS.md): one in a
SOT-23 that turns up to 75 W into heat for 2 ms passes today. It is judged by its highest current, by the heat of its worst second and by its volts, each for
itself. The diagram "safe operating area" of its datasheet says how many amperes it bears at so many volts for so long, and nobody asks it. Steps 1 and 2 below
are built: the report of a run says volts and amperes, and nothing judges them yet.

## What has to be known

**From the datasheet**, read twice like every other number: for each line of the diagram (0.1 ms, 1 ms, 10 ms, 100 ms, for good) three to five points of volts and amperes, among them
both ends and the place where the line bends. A line that falls faster than 1 / V is the hot spot (the field "thermal instability"), which no `theta` tells: that is why the points
are needed and a formula is not enough. Read from a figure with two logarithmic axes they are good to some 10 %, and stand there as read from a figure. In the package:

    area 1ms { 1V 60A; 10V 12A; 24V 2.5A }

The diagram begins with a case or a pad at 25 °C. At T it counts for (Tj max - T) / (Tj max - 25 °C) of its amperes.

**From the run**, for each transistor with such points: the heat of the worst window of 0.1, 0.2, 0.4 ... 102.4 ms, and the volts in that window, averaged by the heat. That is one sum
that grows, and its value at the edges of 64 slices for each width: some 11 kB and a few additions in a step. The circuit has both numbers in each of its steps already.

## How it is judged

For each width: amperes = heat / width / volts, held against the line for that width, between two lines on a straight line of the logarithms. The worst of the widths counts.

A pulse that lies between two widths is judged too mildly by this. Where the heat goes into the silicon as the root of the time, windows that double find at least 84 % of
what a rectangular pulse does to the chip (2^(-1/4)); windows that grow four times as long would find 71 %. So the limit is 84 % of the line, and the text says why.

Told as a mistake where the package has points and they are exceeded, with the moment, the volts, the amperes and how long; the hint names what helps: a slower or a faster gate, a smaller
capacitor behind it, a limit of the current, a larger transistor. Where a package has none, **nothing may look judged**: a note names the transistor, its heat and the volts, once that heat in
20 ms is more than ten times what it may turn into heat for good. The numbers for this note are there today (`burst_joules` looks at worst windows of 20 ms, so far for rectifiers only).

## What it is held against

1. A formula: a rectangular pulse, a triangle and a capacitor that is charged with a constant current, whose heat and volts can be written down.
2. ngspice: the same load switch into 470 uF, volts and amperes over time, summed by a script of the test and not by us.
3. Published numbers: the single points that some datasheets print in their tables beside the diagram, and application notes that work one hot swap through to the end.

A scenario in which it must stay silent belongs to each: the transistors of a bridge that switch fast.

## What it will not say

- In a run by the mean of the pulses the edges of a bridge are not there. Only transistors that conduct partly for longer than a period are judged; edges need `--exact`.
- Pulses that come again start with a warm chip. The mean temperature from `theta-ja` or the board is the start; what the pulse before left in the chip is not added.
- An avalanche is another limit with another number (`EAS`), and stays unjudged until it has a row of its own.
- The small form sums the same way, but its steps may be coarse there. Until it was compared, it leaves the word to the full run.

## In which order

1. Done: the note for transistors without points (S051). It takes away the green light that means nothing.
2. Done on 29 December: the windows in the run and in the report (`strains` in `nihilo sim --json`), with tests 1 and 2: `volts_and_amperes_at_once`, and
   `a_load_switch_bears_what_the_referee_says`, where ngspice has the same heat within 0.2 % and the same volts within 0.04 V in all eleven widths. A bridge that stands for
   the mean of its pulses has no windows.
3. `area` in the language, the judgement, and the points of the transistors that switch supplies slowly: those behind LM74502, LM5069, TPS2663 and in the blocks
   `stop-two-channels` and `higher-of-two`. The other packages one by one; the tables that write packages get a column.
4. `redteam`: the pulse that is worst for a load switch is a start into a short circuit, with the lowest and the highest gate threshold.

Who: 1, 2 and the judgement are of the crates for power; `area` is a word of the language; the points belong to those who own the packages.
