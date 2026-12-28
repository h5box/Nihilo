Page 1 footer reads DS-HY2212-V04_EN while pages 2–14 footers still read DS-HY2212-V03_EN; Revision Record (p.14) lists V04 (only copyright year 2015 is printed, no revision date).
Charge balance IC with no overdischarge/overcurrent/short-circuit protection (external balancing MOSFET, switch=outside). Standby detection voltage VSB (2.3/2.7/3.1 V, p.7) reduces supply current to ISB (0.15/0.5 µA) without disconnecting the cell.
`full` (VCU) uses Table 5's wider temperature row (-5 °C..55 °C, ±0.035 V → 3.565–3.635 V, guaranteed by design / not production tested, footnote *1, p.7); at 25 °C Table 1 (p.6) and Table 5 give 3.600 ± 0.025 V (3.575–3.625 V).
Table 1 (p.6) prints HY2212-AB3B VCR = 3.600 ± 0.035 V (with VCU = 3.600 V), whereas Table 5 (p.7) specifies +0.025 V max tolerance when VCR = VCU.
HY2212-BB3A (code A) drives an N-MOSFET (OUT L→H effective); HY2212-AB3B (code B) drives a P-MOSFET (OUT H→L effective). Page 8's right-hand P-MOSFET schematic title erroneously prints `HY2212-xxxA`.
Example circuit (p.8) specifies series resistor R1–5 = 100 Ω (100–200 Ω) and VDD filter capacitor C1–5 = 0.1 µF (0.01–1.0 µF).
OUT levels (p.7): VOUT_H = VDD−0.1 V min / VDD−0.02 V typ; VOUT_L = 0.1 V typ / 0.5 V max. No output current rating, RθJA, TJ max, or ESD rating is printed.
SOT-23-6 drawing (p.11): `b` (pins 4–6) is 0.30–0.50 mm (no nom); `b2` (pins 1–3) is 0.30 / 0.40 nom / 0.50 mm. No recommended land pattern or reel quantity is given (p.12–13).
`flat_charging` is `no` per forms.md rule 5 (not mentioned; balancing only acts above VCU).
