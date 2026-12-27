PDF names `SSM6N7002KFU` without the `,LF` suffix and has no orderable-number table, packing quantity, or operating ambient range; `ambient` and `packing` are left `-`. Toshiba's product page lists `SSM6N7002KFU,LF` (general use, MOQ 3000) and `SSM6N7002KFU,LXH` (automotive AEC-Q101, MOQ 3000).
Page 1 schematic shows back-to-back Zener ESD protection diodes and series gate resistors (value not stated) between G1-S1 and G2-S2 (`gate_diode=yes`, `gate_ohms=-`).
Page 2 `ID=300mA` is rated at `Tsp=25C` (Note 2, solder point), not ambient `Ta`, so `limits.csv` `amps` is `-` and `300mA` is recorded in `case_amps`; `IDP=1200mA` is pulse width <= 10 us, duty 1% (Note 3).
Page 2 `PD=285mW` (Note 4 total rating for package, Note 5 on 25.4x25.4x1.6 mm FR-4 with 645 mm2 Cu pad) is used for `watts`; `PD=500mW` is at `Tsp=25C` (Note 2).
Page 2 `Tch` max is 150 C and `Tstg` is -55 to 150 C; `junction` spans -55C to 150C. `Rth(ch-a)` is not tabulated (Fig. 7.11 plots single-pulse transient `rth-tw` only).
Page 3 `IGSS` is tested at `VGS=+-16V` (10 uA max) while max rating `VGSS` is `+-20V`.
Page 7 package drawing (JEDEC `SOT-363`, nickname `US6`) omits lead foot length (`0.15+-0.05 mm` is lead thickness) and omits a recommended land pattern (`US6_paddim.gif` is separate on Toshiba's web page, not referenced by the PDF).
