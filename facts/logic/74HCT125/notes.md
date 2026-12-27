Combined Nexperia `74HC125; 74HCT125` datasheet (`74HC_HCT125` Rev. 8) from LCSC; only `74HCT125` sections were read.
Table 1 prints `74HCT125D` and `74HCT125PW` without `,653`/`,118` packing suffixes; `packing` is `-` (not stated in datasheet).
Table 2 prints `1OE`..`4OE` with overbar over `OE`, written `1nOE`..`4nOE`.
Table 4 has no standalone `VI`/`VO` rows; `-0.5 V` and `VCC + 0.5 V` come from `IIK`/`IOK` clamping-current conditions (and `IO` for outputs). Footnote [1] allows exceeding voltage ratings if `IIK`/`IOK` (`±20 mA`) are observed; `IO` max `±35 mA`, `ICC` max `+70 mA`, `IGND` max `-70 mA`, `Tstg` `-65..+150 °C`.
`above_supply` is `no`: Table 5 caps `VI` at `VCC`, and inputs have clamp diodes (p. 1 permits exceeding `VCC` only with current-limiting resistors).
`max` output current uses Table 6 `VOL` test current `6.0 mA` (Table 5 lists no `IOH`/`IOL`); `VOH` prints `-6 mA`. No `Ioff` is given (`IOZ` is `±10 uA` max at `VCC=5.5 V`, `nOE` high, `-40..+125 °C`).
`esd-hbm` is stated as "exceeds 2000 V" (JS-001 class 2); CDM exceeds 1000 V (JS-002 class C3).
`Ptot` is `500 mW` at 25 °C for both cases, derating `10.1 mW/K` above 100 °C (`SO14`) and `7.3 mW/K` above 81 °C (`TSSOP14`). No `theta-ja`, `theta-jb`, `theta-jc`, or `junction` limits are printed.
`SOT108-1` and `SOT402-1` omit land patterns (`land_*=-`) and exclude protrusions (`0.15 mm` on `SO14` `D`/`E` and `TSSOP14` `D`; `0.25 mm` on `TSSOP14` `E`); `lead_length` uses `Lp` (foot length), not `L`.
`VIH` typ `1.6 V` (< min `2.0 V`) and `VIL` typ `1.2 V` (> max `0.8 V`) omitted per `forms.md` §9.
