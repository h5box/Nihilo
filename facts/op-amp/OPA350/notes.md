Datasheet SBOS099D covers OPA350 (single), OPA2350 (dual), and OPA4350 (quad). `source.csv` lists SOIC-8 (D) orderable numbers without `.B`/`G4` duplicates: OPA350UA/2K5, OPA350UA, plus duals OPA2350UA and OPA2350UA/2K5 (`amplifiers=2`, different SOIC-8 pinout; `pins.csv` is for single OPA350). VSSOP (DGK), SSOP (DBQ), and SOIC-14 (D) packages are omitted.
Package Option Addendum (pp.26–28) is dated 29-Nov-2026; OPA350UA is Last Time Buy while OPA350UA/2K5 is Active.
Table 6.3 (p.4) and Table 6.6 (p.7) list both Specified temperature (−40..85 °C, used for `ambient` and matching Addendum Op temp) and wider Operating temperature (−55..150 °C).
Table 6.1 (p.4) lists short-circuit current to ground as Continuous (one amplifier per package) with no numeric limit (`amps=-`); Table 6.6 (p.6) prints IOUT = ±40 mA (see Fig. 17) and ISC = ±80 mA typ.
Noise table misprint (p.6): row "Input current noise density, f = 100 kHz" gives 5 nV/√Hz (voltage noise unit, matching p.1 headline 5 nV/√Hz); the 10 kHz voltage noise row is 7 nV/√Hz.
`output_ohms` (~1 kΩ low-frequency open-loop output impedance) is from Section 7.3.6 (p.16), not Table 6.6.
`load_capacitance` is `-` per forms.md (Table 6.6 says "See Typical Characteristics"; Section 7.3.4 p.15 cites curve Fig. 21).
D0008A drawing (pp.32–33) gives controlling dimensions in inches with millimetres in brackets; millimetres are entered.
`counts_from` uses `pin=+In/-In` because `facts.py` strips leading `-` from standalone `pin=-In`.
Table 6.1 (p.4) gives input voltage abs max as `(V-)-0.3` to `(V+)+0.3` V; since `V-` is a `power-in` pin (dual supply allowed), `absolute` for `-In`/`+In` is `-` while `over-supply` holds `0.3V`.
