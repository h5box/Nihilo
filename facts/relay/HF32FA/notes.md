Two official Hongfa PDFs: HF32FA (p1-4, printed 83-86, 2026 Rev. 2.00) and HF32FA-G (B1-B3, printed 89-91, 2026 Rev. 2.00); no doc number printed.
`-G` in `HF32FA-G/012-HSL1` denotes the 10A AgSnO2 series (HF32FA is AgNi), not gold plating (trailing `G`); HF32FA-G lists no DC contact rating.
Table Max. Voltage (20.4V) for both 12V sensitive coils is short-time endure voltage (Note 2), not lasting voltage; `coil_most` is `-`.
Coil resistance is printed at 23C as `720 x (1+-10%)` (HF32FA) and `620 x (1+-10%)` (HF32FA-G); contact resistance is initial max at 1A 6VDC.
Electrical endurance differs: HF32FA is 1e5 ops (5A 250VAC res, room temp, 1.5s/1.5s); HF32FA-G is 1.5e4 ops (10A 250VAC res, 85C, 1s/9s).
No pin numbers are printed and wiring/PCB views are Bottom view; `pins.csv` and `lands.csv` are mirrored to Top view, CCW from upper-left (`COIL1`).
`lands.csv` origin is pad 1 (`COIL1`); drill holes only are drawn (no copper pad dimensions), so width/height are `-`.
`case.csv` tolerances apply Remark 1 (`>5mm: +-0.4`, `>1..5mm: +-0.3`) and Remark 2 (PCB `+-0.1`) from p3/B2; leads are 2x0.5mm round (coil) and 2x0.3x0.8mm flat (contact), 0.4mm standoff.
Dielectric strength: 5000VAC 1min coil-contacts, 1000VAC 1min open contacts; creepage/clearance >8mm; insulation 1000Mohm (500VDC); coil row pitch 7.6mm, contact row pitch 6.35mm.
Tube packing length is 535mm (Note 5), paper box also available; no pack quantity printed.
