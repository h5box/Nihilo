Package Option Addendum (p25, dated 10-Nov-2025) lists `THVD1500D` (tube 75) and `THVD1500DR` (reel 2500); `.A`, `.B`, `G4`, `G4.A`, `G4.B` variants omitted per forms.md.
Revision A (Nov 2018) raised signaling rate from 300 kbps to 500 kbps (p2, p5), though Section 6.5 Power Dissipation (p5: 50/110/170 mW at TJ=150°C, VCC=5.5 V) and p15/p19 still show 300 kbps; `watts` is `-` because no 25°C ambient dissipation limit is given.
Bus pin abs max transient pulse through 100 Ω is -100..100 V (p4); receiver output R abs max current is -24..24 mA (no voltage rating listed for R in 6.1).
ESD ratings (p4): bus pins HBM ±16 kV, IEC 61000-4-2 air gap ±10 kV, IEC 61000-4-4 EFT ±2 kV; non-bus pins HBM ±4 kV (lowest used for `esd-hbm`); CDM ±1.5 kV, MM ±400 V.
`driver_common` TYP is printed as formula `VCC/2` (left as `-`); `driver_enable` is 220/400 ns for `nRE=0V` (receiver on; `nRE=VCC` is 1.5/3 µs, p7).
`D` pin has an internal pull-up to VCC with no resistance value printed (p13); `nRE` has 2 MΩ pull-up and `DE` has 2 MΩ pull-down (p3).
`junction` is -40..150°C from Recommended Operating Conditions (p5); `junction_most` and `shutdown_temperature` are both 170°C (p4, p5). `theta_jc_bottom` is printed NA (RθJC(top)=72.8 C/W, p5).
Land pattern on p23 (D0008B) shows two options: left `IPC-7351 NOMINAL` (used in `case.csv`: centres 5.4, length 1.55, width 0.6, clearance/creepage 3.85 mm) and right `HV / ISOLATION OPTION` (centres 5.5, length 1.4, width 0.6, clearance/creepage 4.1 mm).
Section 6.3 (p5) lists `D DE nRE` via `VIL` (0..0.8 V) and `VIH` (2 V..`VCC`), so `operating` for `D DE nRE` is `0V` to `-` (`VCC` depends on another pin).
