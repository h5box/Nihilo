Datasheet SCHS097F (Rev. F, revised March 2017; 35 PDF pages) with addendum dated 18-Sep-2026 and pack materials dated 10-Aug-2026.
source.csv: omitted `.A`, `E4`, and `G4` plating variants; kept obsolete `CD40106BMT` (SOIC-14, packing `-`).
pins.csv: p.3 lists inverted outputs as `G = A_bar` through `L = F_bar`; recorded as `G`, `H`, `I`, `J`, `K`, `L`.
limits.csv: no abs-max output voltage is given (sec. 9.2.1.2 warns against pulling outputs above VCC); DC input current limit is 10 mA; PD is 200 mW at 100C..125C (footnote typo "linearity" for 12 mW/C derating) and 100 mW per output transistor; CDM ESD is 1000 V.
limits.csv: `max` is 2.4 mA from `IOLmin` (p.7) at VDD=15 V, VO=1.5 V, TA=125 C (worst case over -55C..125C; 3.4 mA at 25 C, 4.2 mA at -55 C); no IOL/IOH in recommended operating conditions or on `VOLmax`.
values.csv: `supply_current` uses VDD=20 V (highest row in `IDDmax`, above the 18 V recommended max); at VDD=15 V it is 0.02 uA typ (25 C) and 120 uA max (85 C/125 C).
values.csv: `input_rise` combines `VPmin` (p.5) and `VPmax` (p.6); `input_fall` combines `VNmin`/`VNmax` (p.6). Note printed typical `VH` (0.9/2.3/3.5 V on p.7) differs from `VP typ - VN typ` (1.0/2.0/3.0 V).
values.csv: `above_supply=no` from abs max VDD+0.5 V (p.4), clamp diodes to VDD (p.1), and sec. 9.2.1.2 (p.14) noting inputs are not overvoltage tolerant; `VOLmax`/`VOHmin` (p.8) list no load current.
case.csv: D0014A (p.24) `body_along` excludes mold flash (0.15 mm/side max), `body_across` excludes interlead flash (0.43 mm/side max); `land_outer`/`land_inner` not printed on p.25.
