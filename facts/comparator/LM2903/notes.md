Title/date: `SLCS005AH` revised April 2025 (header omits `LM2903AV`, covered in Table 5.10 p10 and Addendum p23); Package Option Addendum dated `22-Dec-2026`.
Orders: `source.csv` lists all `SOIC (D) | 8` numbers printed in full (including obsolete `D` tube-less entries with packing `-`), omitting lead-finish suffixes `.A`, `.B`, `G3`, `G4` and other packages.
Grades: `LM2903DR` is non-V/non-B (`VCC` 2..30 V op, `VIO` 2/7 mV at 25 C, 15 mV full range); `LM2903AVQDR` is A+V/non-B (`VCC` 2..32 V op, `VIO` 1/2 mV, 4 mV full range).
Abs max (non-B, p4): `VID` is -36..36 V, input current `IIK` is -50 mA (note 5: parasitic diode if input < -0.3 V), output short to GND is Unlimited (`VCC` short can destroy).
Operating input (p4): `VIVR` max is `(V+) - 2.0 V` (left `-` in `limits.csv`). No `watts` rating is printed.
Output current: `max` uses `VOL` test current `4mA` (Table 5.10 p10); `IOL` min is `6 mA` at `VOL=1.5 V` and abs max `IO` is `20 mA` (`amps`).
EC notes (p10): `bias_current` rises to 500 nA max full range (Table 5.10 prints negative signs for PNP input); `common_high` is -1.5 V at 25 C and -2 V full range; `output_low` max is 400 mV at 25 C and 700 mV full range.
Supply current (p10): `ICC` typ 0.8 mA (1 mA max) at 5 V/25 C, 2.5 mA max at `VCC=MAX` full range; `supply_current_of` is `all` ("Total Supply Current", p1).
Switching (Table 5.11, p10): single response time for both edges (`1.3 us` for 100 mV step with `5 mV` overdrive, `0.3 us` for TTL step; `RP=5.1 kΩ`, `CL=15 pF`, 5 V, 25 C).
Case: `SOIC-8` (D0008A, 4214825/C, p43-44) uses mm in brackets (`0.41-1.27` foot `L`, `1.04` REF omitted).
