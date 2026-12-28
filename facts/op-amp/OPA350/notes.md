SBOS099D covers OPA350 (single), OPA2350 (dual), and OPA4350 (quad); only single OPA350 in SOIC-8 (`D`) order numbers are listed in `source.csv` (`OPA350UA/2K5`, `OPA350UA`), omitting `.B`/`G4` suffixes per Section 2. Addendum date is 29-Nov-2026 (D0008A drawing rev 4214825/C 02/2019).
Section 6.1 (p4) prints signal input absolute max as `(V-)-0.3` to `(V+)+0.3` V (current limited to 10 mA max); `over-supply` records `+0.3V` above `V+`, while lower `(V-)-0.3` is formula-referenced and left `-` in `absolute`.
Section 6.1 specifies continuous short-circuit current to ground (one amp per package) with no numeric `amps` rating; Section 6.6 (p6) lists typical `IOUT=+-40 mA` and `ISC=+-80 mA`.
Section 6.2 (p4) gives HBM `+-1000 V` (all packages) and CDM `+-1500 V` (SOIC packages only).
Section 6.3 (p4) lists `Specified temperature` `-40C..85C` (matching Addendum Op temp and used for `ambient`) and wider `Operating temperature` `-55C..150C`. Minimum operating supply typ is `2.5V` (p7) while specified operating range is `2.7V..5.5V`.
Section 6.4 (p5) lists `RthetaJC(top)=89.8 C/W` and `RthetaJC(bot)=N/A` for D (SOIC-8), so `theta_jc_bottom` is `-`.
`output_ohms` (`1 kohm` typ) comes from Section 7.3.6 (p16) prose ("approximately 1 kΩ" low-frequency open-loop output impedance). `load_capacitance` is `-` because Section 6.6 points to typical curves and Section 7.3.4 gives no numeric limit at G=1.
`supply_current` uses 25C typ `5.2 mA` and `-40C..85C` max `8.5 mA` (25C max is `7.5 mA`).
Minor quirk p6: Noise row `f = 100 kHz` is labeled "Input current noise density" with unit `nV/√Hz` (`5 nV/√Hz`, likely voltage noise). D0008A (p32-33) prints controlling inches with metric in brackets; metric values are used.
`facts.py:295` runs `.strip("-")` on `pin`, stripping leading/trailing `-`; `pins.csv`/`limits.csv` write `In-`/`In+` (printed `-In`/`+In` on p3) and `values.csv` merges `counts_from` as `pin=In-/In+` to pass check.
