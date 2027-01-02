limits.csv: Table 6.3 lists `VOUT` 1.8V..4.2V (family fixed-voltage option range, not an input rating for fixed 3.3V TPS78233), so `operating` covers `IN` (2.2V..5.5V) and `EN` (0V..VIN, high `-`).
limits.csv: `ambient` (-40C..125C) comes from Package Option Addendum Op temp (p.19); Table 6.3 only specifies `TJ`.
values.csv: `output_tolerance` prints MIN -3%, TYP ±2%, MAX 3% over line/load/temp; `typical` is left `-` so ±2% is not misread as +2%. `line_regulation` (±1% typ) and `load_regulation` (±2% typ) drop `±` per rule 1.4.
values.csv: `enable_high` (1.2V) and `enable_low` (0.4V) are from Pin Functions (p.3; not tabulated as separate rows in Table 6.5, though referenced in Table 6.5 ISHDN and footnotes). `EN` has no stated open-pin state (p.11 says tie to IN if unused).
values.csv: `input_capacitor` (0.1uF min, 1.0uF typ) is from Pin Functions (p.3); Section 8.2.2.1 (p.12) notes an input cap is not strictly required if source impedance is sufficiently low, while 0.1-1.0uF is good practice.
values.csv: `discharge_ohms` (10kohm active pulldown, active only for VIN > 2.2V) is from Block Diagram (p.10) and Eq. 1 (p.11).
