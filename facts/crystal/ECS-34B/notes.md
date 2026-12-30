`parabola` ("Temperature Coefficient", p.1) is printed as MIN -0.028, TYP -0.034, MAX -0.040 ppm/°C²; written positive (0.028, 0.034, 0.040) with unit `ppm` to match forms.md ("by how much it falls for each degree squared"), datasheet MIN/TYP/MAX order, and `facts.py` least-to-most check.
`tolerance` ("Frequency Tolerance", p.1) prints `± 20 *` in the MAX column (@ +25°C), matching `Blank = ±20 ppm` in the part numbering guide; written `-20..20` per rule 1.4. Option `C` (±10 ppm) is marked "*Contact ECS for availability".
`aging` ("Aging (First Year)", p.1) prints `±3` in the MAX column (@ +25°C ±3°C); written `most=3` without `±` per rule 1.4.
No `stability` line is printed; tuning fork temperature drift is given by `turnover` and `parabola`.
Other datasheet specs: Insulation Resistance 500M ohm min (@ 100V DC), Storage Temperature Tstg -55..+125 °C, MSL 1, lead finish Au, reflow peak +260 °C max (10 s max, 2 cycles max).
Figure 1 bottom view (p.1) shows pad-to-pad center distance (2.4) mm and inner gap 1.8 mm, with 0.1 mm inset on all edges; pad 1 has a C0.3 chamfer. `pitch` is `-` (two end pads, no multi-lead row).
Figure 2 land pattern (p.1) prints 1.1, 1.4, 1.1, and 1.9 mm only; `land_outer` and `land_centres` are left `-` per section 6.
Only `ECS-.327-12.5-34B-TR` is printed in full (as the part numbering guide example); other load (9, 7, 6 pF), tolerance (C), and packing (TR9 = 9K/Reel) options appear only in the key.
Revision is printed as `Rev.2022` on p.1 with no separate date or document number.
