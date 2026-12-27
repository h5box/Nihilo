Covers `TLV1701` (single, `DBV` = `SOT-23-5`) and `TLV1702` (dual, `DGK` = `VSSOP-8`); `TLV1702` rows carry `comparators=2` in `source.csv` `differs`.
Plating variants (`.B`, `G4`) and other packages (`DCK`, `DRL`, `RUG`, `PW`) are omitted from `source.csv` per forms.md s2.
Input `absolute` low is `(VS-) - 0.5V` (relative to `V-`, left `-`) and input current abs max is `±10mA` (p6 s7.1); open-collector pull-up is rated to `36V` above `V-` on p1 (not in s7.1).
`max` output current (`4mA`) uses the `IO ≤ 4mA` test condition of `VO` (p7 s7.6); s7.1 short-circuit is `Continuous` with no numeric max (`amps` left `-`).
`offset` uses the first printed 25C line (`VS=2.2V`: 0.5mV typ, 3.5mV max); `VS=36V` is 0.3mV typ, 2.5mV max (p7 s7.6).
`output_low` uses the first `VO` line (`IO ≤ 4mA, VS=36V`: 900mV max); `IO=0mA, VS=36V` is 600mV max (p7 s7.6).
`RθJC(bot)` is `N/A` on both packages; `SBOS589D` is revised June 2015 with Packaging Addendum dated `29-Nov-2026`.
`counts_from` orders `pin=IN-/IN+` and `pin=1IN-/1IN+/2IN-/2IN+` because `facts.py:290` `.strip("-")` strips trailing `-`.
