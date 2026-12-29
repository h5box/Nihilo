Primary doc is Molex 55690002-SD Rev A (2018/02/22, farnell mirror); Note 3 directs to PS-5556-001 Rev H (2022/02/21, RS mirror) for electrical, wire, current, temperature, and durability specs.
`amps`: PS-5556-001 Table 3 (p. B8, brass) spans 9A (16-18 AWG) to 2A (28 AWG) for 2 ckts and 8A to 1A for 4 ckts; forms.md takes the smallest (2A / 1A).
`volts`: PS-5556-001 Table 2 (p. B5) lists UL 600V, CSA 600V, IEC 250V; smallest (250V) recorded. No per-standard current rating is printed, so `ratings` is `-`.
`ambient`: 5569 right-angle headers use solid brass terminals (PS-5556-001 p. B9 illustration and §7.2.9), so §4.4 gives -40C to +105C (incl. 30C terminal rise at max rated current).
`mates` (5557) and `crimp` (5556) are series numbers; neither document lists circuit-specific mating housing or crimp terminal order numbers.
Gold plating-only variants (G, GS, GS2, GS3) are omitted from `source.csv` per forms.md; bulk/tray packing quantities (PK-5569-002 / PK-5569-003) are not printed on 55690002-SD.
`height` is 10.0 mm = 9.6 mm housing + 0.40 mm standoff (p. 1); top latch protrusion above the housing is not dimensioned. Peg reaches 2.9 mm below seating plane (max PCB 1.78 mm).
Hole layout (component side, p. 1): 4.20+/-0.10 x 5.50+/-0.10 mm, plated pin holes 1.80+/-0.05 mm, unplated plastic peg hole 3.00+/-0.05 mm (`hole` in `lands.csv`, 7.30+/-0.08 mm below CKT #1 row). Copper pad sizes are not printed.
