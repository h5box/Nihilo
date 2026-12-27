Datasheet BZX384_SER Rev. 4 (1 January 2023, 14 pp.) from static.chipdip.ru; footer shows copyright Nexperia B.V. 2022 and Arrow.com watermark.
Table 4 (p. 3) lists 111 type numbers (A/B/C, 2V4 to 75) without the `,115` packing suffix; packing method/quantity is not printed in this datasheet.
A (±1%), B (±2%), and C (approx. ±5%) share SOD323; `differs` uses nominal `zener` voltage for C types and min..max `VZ` range for A/B types.
`source.csv` `ambient` (-65C..150C) is from Table 5 Limiting values (`Tamb`), as no operating-conditions table is given; `junction` has only Max 150C.
No continuous Zener current (`IZM`) or ESD-HBM rating is printed; Table 5 lists `IF` max 250 mA, `PZSM` max 40 W (tp = 100 us), and Table 8 lists surge `IZSM` (tp = 100 us) of 6.0 A (3V3, 5V1) and 2.5 A (12).
Table 6 also prints `Rth(j-sp)` max 110 K/W (cathode tab solder point); `Ptot` and `Rth(j-a)` are on FR4 single-sided copper PCB, tin-plated, standard footprint.
Table 7 also prints a second `VF` line: IF = 100 mA max 1.1 V (pulse test tp <= 100 us, delta <= 0.02); `values.csv` `forward` takes the first line (10 mA).
Tables 8-9 have no Typ/Nom column for `VZ`; `zener` `typical` is the nominal voltage from the type number (3V3, 5V1, 12).
Fig. 11 (p. 10) gives 0.15..0.45 mm from lead tip to outer bend tangent/body parting line (`lead_length`) and 0.10..0.25 mm lead thickness; Fig. 12 (p. 11) gives reflow solder lands (0.6 x 0.6 mm, centres 2.2 mm), paste (0.5 x 0.5 mm), and occupied area (3.05 x 1.65 mm); Fig. 13 shows an alternative wave footprint.
