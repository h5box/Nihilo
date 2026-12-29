Official Omron datasheet `en-g5v_2.pdf` (Cat. No. K046-E1-06, printed 0316(0207)(O), 4 pp.); S3 robots.txt returned 403 but PDF downloaded 200.
`G5V-2-H1` is high-sensitivity (150mW for 5/12VDC, -25..70C); standard `G5V-2` (500mW, 2A 30VDC, 50mohm, -25..65C) shares the case.
`G5V-2-H1` rated carry current is 2A, max switching current is 1A (DC load 1A 24VDC, AC load 0.5A 125VAC); UL/CSA table p4 lists 2A 24VDC at 40C (6000 ops).
`Max. voltage` 180% at 23C is a varying-range max, not continuous (p2 curve note); `coil_most` is `-`.
`coil_ohms` is measured at 23C with +-10% tolerance (Note 1, p2); `contact_ohms` initial max is at 10mA 1VDC (Note *1, p1).
Electrical durability for `G5V-2-H1` is 100000 min (AC) and 300000 min (DC) at 1800 ops/hr (p1); `cycles_loaded` records 100000 min.
`PCB Mounting Holes` and `Internal Connections` on p4 are Bottom View; `pins.csv`/`lands.csv` are mirrored to Top View (DIP-16 CCW, pin 1 bottom-left, no coil polarity).
`lands.csv` origin is pad 1; only drill holes (`Eight, 1 dia. holes`) are drawn so `width`/`height` are `-`; `case_x`/`case_y` from pad 1 use printed `(1.3)`/`(1.2)` margins.
`case.csv` body/height use `* Average value` (`typical`) and `max.` (`most`), `span`/`leads_down` use `+-0.3mm` outline note, `pitch` uses `+-0.1mm` PCB note (PCB hole row spacing also prints `7.62 +-0.1mm`).
Leads are `0.4mm` sq and `0.3x0.5mm` with 0.5mm standoff (p4); dielectric strength 1000VAC coil-contacts, 500VAC open contacts (H1), insulation 1000Mohm (500VDC).
