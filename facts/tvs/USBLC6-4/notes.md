Source: authentic STMicroelectronics DocID11068 Rev 7 (Nov 2015, 13 pp.) from pccomponents.com (`st.com` skipped; `tme.eu` returned 403 challenge; `static.chipdip.ru` returned 404).
Standoff/ambient (p.2): no VRM row in Table 1, so `standoff=5.25V` comes from Table 2's `IRM` test condition (`VRM = 5.25 V`). No ambient operating range is printed (`source.csv` `ambient` is `-`); Table 1 gives `Tj = -40 to +125 C` (`junction`) and `Tstg = -55 to +150 C`.
ESD ratings (p.1, p.2): Table 1 rates IEC 61000-4-2 contact discharge at `15 kV` (recorded per forms.md s.1 rule 3), vs. p.1 compliance text `8 kV` (level 4); Table 1 `MIL STD883C-Method 3015-6` (`25 kV`) is recorded as `esd-hbm`.
Power/thermal: no steady-state dissipation (`watts`) or `theta-ja` is printed; p.1 Features gives `130 W typ.` peak pulse power (`8/20 us`), recorded as `pulse_power`.
Surge current: Table 2 lists `IPP = 1 A` and `5 A` (`8/20 us`); `peak-amps` is `5A` (`Ip = 24 A` on p.4 is only an ESD calculation example).
Dynamic resistance (p.4): `0.5 ohm` typ. comes from Section 2.1's calculation text ("We assume ... typically: Rd = 0.5 ohm"); Fig. 17 SPICE `RS` values (p.9) differ.
Capacitance (p.2): Table 2 prints `Ci/o-GND` (`3` typ / `4` max pF at `VR = 1.65 V`, recorded) and `Ci/o-i/o` (`1.85` typ / `2.7` max pF), plus matching deltas `0.015` / `0.04` pF typ.
Package drawing (p.11, Table 3 & Fig. 20): drawing labels `c` and `q` correspond to table rows `C` and `θ`. `A2` is body height (0.90-1.30 mm); `A` is overall height (0.90-1.45 mm).
