Primary document is Murata automotive catalog R03E.pdf (Mar.6,2020, 86 pages), which covers NCU18XH103F6SRB (p.12), standard land patterns (p.14), and the R-T table (p.15).
NCU18XH103F60RB is consumer grade and is absent from R03E.pdf; its separate Product Search Data Sheet (last updated 01/11/2022) lists -40C to 125C, 5V max, 0.1mA max operating current, and 1mW/C dissipation constant.
A newer Product Search Data Sheet for NCU18XH103F6SRB (last updated 01/31/2024) changes operating temperature from -40C..150C to -55C..150C while keeping 5V max and 0.1mA max operating current.
An older Product Search Data Sheet for NCU18XH103F6SRB (last updated 2017/09/26) lists Rated Electric Power (25C) = 100.0mW and Permissive Operating Current (25C) = 0.31mA, neither printed for NCU18 in R03E.pdf.
amps is - because R03E.pdf p.9 defines Maximum Operating Current (0.100mA) as the current keeping self-heating to max 0.1C, which forms.md excludes.
watts is - because R03E.pdf does not print rated power for NCU18; p.17 references Permissive Operating Current without giving a value.
ratio uses the NCU□□XH103 column (10kohm, 3380K) on p.15, not NCU□□XH103D (±0.5%).
case.csv land_length uses the Flow Soldering row (0.8-0.9mm), first printed on p.14 per rule 1.6d; Reflow Soldering gives 0.6-0.7mm (same a and c).
source.csv omits the six p.12 rows with □ placeholders since they are not printed in full; packing code RB is Paper Taping 4mm Pitch, 4000 pcs on a 180mm reel (pp.4, 37).
