Primary doc is Molex SD-5566-002 Rev M4 (2021/10/18, farnell mirror); Note 3 refers to PS-5556-001 Rev H (2022/02/21, RS mirror) for electrical, wire, current, temperature, and durability specs.
`amps`: PS-5556-001 Table 3 (p. B8, brass) spans 9A (16-18 AWG) to 2A (28 AWG) for 2 ckts and 8A to 1A for 4 ckts; forms.md takes the smallest (2A / 1A).
`volts`: PS-5556-001 Table 2 (p. B5) lists UL 600V, CSA 600V, IEC 250V; smallest (250V) recorded. No per-standard current rating is printed, so `ratings` is `-`.
Contradiction on operating temperature: PS-5556-001 §4.4 (p. B9) specifies -40C to +80C (incl. 30C rise) for formed-brass terminals (5566 per p. B9 image and §7.2.10); the older 0039281023 part sheet (2021-11-12) prints -40C to +105C.
`mates` (5557) and `crimp` (5556) are series numbers; neither document lists circuit-specific mating housing or crimp terminal order numbers.
Plating-only variants (NAS, NAGS, NAGS2, NBGS, NBGS2) are omitted from `source.csv` per forms.md; bulk/tray packing quantities are not stated in SD-5566-002.
`body_across` (9.6+/-0.2 mm) excludes the latch (1.4+/-0.2 mm protrusion); mating interface is 4.2x4.2 mm while PCB row-to-row span is 5.5 mm (hole layout 4.200+/-0.10 x 5.50+/-0.10 mm, drill 1.40+/-0.05 mm, max PCB 1.78 mm).
`lead_width` and copper pad sizes (`width`, `height` in `lands.csv`) are not printed. SD-5566-002 Note 1 legend lists both A and B as without drain holes; drain-hole parts are marked pending obsolete on p. 3.
