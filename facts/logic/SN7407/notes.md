Datasheet `SDLS032H` (Rev. H, Sep 2016) downloaded from `ti.com`; Package Option Addendum (p.13-14) is dated 22-Dec-2026 and Tape & Reel (p.16) is 10-Aug-2026.
`source.csv` lists all SOIC (D) 14-pin orderable numbers excluding plating variants (`.A`, `E4`, `G4`): `SN7407DR` (Active, reel 2500), `SN7407D` (Obsolete), `SN7417D` (Obsolete), `SN7417DR` (Active, reel 2500); `SN7417` differs in 15V max output vs 30V for `SN7407`.
`pins.csv` marks `1Y`-`6Y` as `open-drain` (open collector per `forms.md`).
Section 9 (p.9) states `30 mA` drive current, contradicting `40 mA` in Sections 3, 6.3, 6.5, and 8.3; `max` uses `40mA` from Section 6.3 (`IOL`, p.4).
Revision History (p.2) prints `SN7404` for the `RthetaJA` change (`86` to `86.8 C/W`), referring to `SN7407` D (SOIC) in Table 6.4 (p.5).
`delay` records the first printed row (`tPLH`, `RL=110ohm CL=15pF`: typ 6 ns, max 10 ns) per `forms.md` rule 6d; `tPHL` is typ 20 ns / max 30 ns at `110ohm/15pF`, and at `150ohm/50pF` max `tPLH` is 15 ns / `tPHL` is 26 ns (p.1 states average 14 ns).
`supply_current` records `ICCH` (first printed and larger: typ 29 mA, max 41 mA); `ICCL` is typ 21 mA / max 30 mA.
`above_supply` is `yes`: `VI` max is fixed at 5.5 V (6.1, p.4) with `VCC` 4.75-5.25 V, and Fig. 3 (p.8) has no input clamp diode to `VCC` (only to GND).
`input_current` takes the largest magnitude in Table 6.5 (`IIL` = -1.6 mA -> 1.6 mA); `II` (`VI=5.5V`) is 1 mA max and `IIH` (`VIH=2.4V`) is 40 uA max. Fig. 3 shows a nominal 6 kOhm internal base resistor, not a datasheet-specified pin pull-up.
`esd-hbm` is `2000V` (+/-2000 V; CDM is +/-1000 V, p.4). No max `watts` rating is given (p.1 cites typical power 145 mW). `theta_jc_bottom` is `-` (p.5 prints `RthetaJC(top)` = 47.1 C/W).
