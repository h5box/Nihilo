Edition verified: Omron Cat. No. B032-E1-15, date 0322 (0207) (8 pages); no separate revision letter/number beyond -15 in Cat. No.
`source.csv` `differs`: `SS-5GL` (hinge lever, FP max 13.6 mm, OP 8.8±0.8 mm) and `SS-5GL2` (hinge roller lever, FP max 19.3 mm, OP 14.5±0.8 mm) share all electrical and force specs; actuator shape/height differs.
`pins.csv`: no numeric pin labels appear anywhere in the datasheet; Contact Form (p.3) labels them `COM`, `NO`, `NC` (housing photo and p.5 long-lever drawing show `C`, `NO`, `NC`).
`closes`: `COM-NC/COM-NO` per p.3 SPDT Contact Form (normal/drawn position connects COM to NC; actuated connects COM to NO).
`limits.csv`: `amps` and `volts` are `-` because no DC rating is listed for `SS-5` models (only AC: 125 VAC 5 A, 250 VAC 3 A; UL/cUL 30 VDC is `-`; VDE 250 VAC 5 A; inrush NO 10 A max, NC 20 A max).
`contact_ohms`: 30 mohm max (p.4 `OF 1.47 N models`, the standard spring grade per p.1 legend; `-F` is the `OF 0.49 N` grade with 50 mohm max; SS-10 lacks `-F` and shows `-` there).
`load_least`: 160 mA at v=5V (p.3 `Minimum applicable load (reference value)*` for SS-5 models); p.7 chart shows operating range down to 5 V 160 mA / 30 V 26 mA.
`travel` / `bounce`: PT is not printed for hinge lever models (only OT min 1.2 mm, MD max 0.8 mm); p.4 note *2 1 ms max is vibration/shock malfunction duration, not switch bounce.
Mechanical durability 30,000,000 ops min (60 ops/min); electrical 200,000 ops min (30 ops/min). Insulation resistance 100 Mohm min at 500 VDC.
Solder terminals (0.5×3.2 mm lugs, 1.6 mm side solder holes); mounting holes 2×2.4 mm or M2.3 at 9.5±0.1 mm. p.5/p.6 Note 1 general tol ±0.4 mm applied to body/pitch.
