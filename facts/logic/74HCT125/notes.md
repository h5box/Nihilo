Datasheet `74HC_HCT125` Rev. 8 (22 Feb 2024) fetched from distributor HEStore (`hestore.hu`; `nexperia.com` is on the skip list); PDF page 1 is a HEStore cover sheet, so viewer page numbers are Nexperia page + 1.
Table 1 (p.2) omits packing suffixes `,653` and `,118` (`packing` is `-`); `74HC125D` and `74HC125PW` (CMOS inputs, 2.0-6.0V) share the same datasheet and packages.
Table 4 (p.4) has no `VI`/`VO` voltage rows, only clamping-current conditions (`VI < -0.5 V or VI > VCC + 0.5 V` for `IIK`, `VO < -0.5 V or VO > VCC + 0.5 V` for `IOK`, +/-20 mA) and `IO = +/-35 mA` at `VO = -0.5 V to (VCC + 0.5 V)`; footnote [1] says voltage ratings may be exceeded if current ratings are observed, so input/output `absolute` rows are `-,-`.
`above_supply` is `no`: inputs have clamp diodes to VCC and Table 5 caps `VI` at `VCC`; interfacing above `VCC` requires external current-limiting resistors (Section 1, p.2).
`max` output current (`6.0mA`) is from the `VOL` test current at `VCC = 4.5 V` (Table 6, p.6) per `forms.md`, since Table 5 omits `IOH`/`IOL`; Table 4 absolute max `IO` is `+/-35 mA`.
Per `forms.md`, `input_high`/`input_low` omit `TYP` values (`1.6 V` for `VIH`, `1.2 V` for `VIL`) that lie beyond `MIN`/`MAX` (`2.0 V` / `0.8 V`).
`delay` includes both `vcc=4.5V` (`CL=50pF`, max `38 ns` over `-40..125C`) and `vcc=5V` (`CL=15pF`, typ `12 ns` at 25C) from Table 7 (p.7).
`watts` is `500mW` at 25C for both cases; Table 4 footnote [2] gives derating (`10.1 mW/K` above 100C for SO14, `7.3 mW/K` above 81C for TSSOP14) with no `theta-ja` or `Tj` max.
`esd-hbm` is `2000V` (Features p.2 states "exceeds 2000 V" per JS-001 class 2; CDM exceeds 1000 V).
Neither package outline (`SOT108-1` p.10, `SOT402-1` p.11) includes a recommended land pattern (`land_*` are `-`); `lead_length` uses `L_p` (foot length).
