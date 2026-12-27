Authentic Murata 16-page product specification JGC42-8830C (April 22, 2019), obtained via SparkFun; pim.murata.com/robots.txt returned HTTP 403, so not queried further. No separate revision label is printed, so revision is `-`.
Matches Murata's 2-page summary datasheet (Farnell, 11/28/2022; mass 12.56 mg, wash not available) on all shared specs; summary omits the land pattern, bulk PN CSTNE16M0V530000B0 (500 pcs box, p.4), and C1/C2 tolerance.
Datasheet labels terminals (1) Input, (2) GND, (3) Output; mapped per forms.md to X1, GND, X2. Terminals (1) and (3) are interchangeable, but swapping degrades initial tolerance from ±0.50% to ±0.60% max (p.2 note *1).
Built-in load capacitors C1, C2 are 15pF ±20% max (ref.) each at 1 MHz (p.2 item 5-6), recorded in capacitors (nominal 15pF only, bounds not computed); load is `-` since no external load capacitor is required.
tolerance, stability, and aging are printed in % and copied verbatim. aging (±0.20% max) is after 1000 h at +85±2°C (p.2 note *3), not a 1-year specification.
Ratings not covered by the crystal form (p.1): storage -55 to +85°C, DC voltage 6V max, AC voltage 15Vp-p max, withstanding voltage 100V DC max for 5s max; insulation resistance 500MΩ min at 10V DC (p.2 item 5-7).
Drive level in watts and shunt capacitance C0 are not printed (impedance analyzer measurement uses 0.175Vrms, p.6 item 9-2).
Side view (p.3) marks terminal width 0.50(ref.), while bottom view marks 0.4±0.1 mm (used for lead_width). Pads form one row spanning full L=1.30±0.15 mm (body_along=W=3.20±0.15, body_across=span=lead_length=L, land_outer=land_length=1.9 mm; land_centres and land_inner are `-`).
Reflow soldering only; not hermetically sealed, so washing and conformal coating are not acceptable (p.12 item 13-4, p.14 item 13-5).
