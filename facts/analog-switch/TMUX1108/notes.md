`source.csv`: omitted `TMUX1108PWR.A` (`.A` plating rule) and all `RSV` (`UQFN-16`) variants (`TMUX1108RSVR`, `TMUX1108RSVR.A`, `TMUX1108RSVRG4.A`). Addendum p. 29 is dated `9-Nov-2025`.
`amps`: §6.1 prints `IS or ID (CONT) = IDC ± 10%` referring to §6.3, so left `-` rather than computing; §6.3 lists `IDC` = `150 / 120 / 60 / 50 mA` (and `Ipeak` = `300 / 300 / 180 / 160 mA`) at `Tj = 25 / 85 / 125 / 130°C`.
`off_leakage`: `IS(OFF)` (first printed, p. 5) entered (`0.005` typ / `0.9` max nA); `ID(OFF)` on p. 5 is `0.01` typ / `5.5` max nA.
`off_capacitance`: `CSOFF = 7 pF` typ entered (p. 6); `CDOFF = 60 pF` typ.
`on_time`/`off_time`: entered `tON(EN)` (`12/20 ns`) and `tOFF(EN)` (`6/9 ns`) at `VDD = 5V ±10%` (p. 6); channel-to-channel `tTRAN` is `14` typ / `19` max ns.
Dual supply (§6.7, `VDD = +2.5V ±10%, VSS = -2.5V ±10%`): listed under `vcc=2.25V..2.75V; dual VSS=-2.5V` (`ISS` = `0.008` typ / `1` max uA, p. 9).
`over-supply`: `S*` and `D` max is `VDD + 0.5V` (p. 4), entered as `over-supply` `0.5V` with `counts_from = VDD`.
`watts`: `500 mW` (`Ptot`, p. 4) derates linearly above `TA = 90°C` by `8.41 mW/°C` for TSSOP.
p. 1 Features states `1pC` charge injection and `3pA` leakage; §6.5 (pp. 5–6) gives `QC = -1 pC` typ and `IS(OFF) = ±0.005 nA` typ (`5 pA`).
Pinout quirk (Table 5-1 p. 3, TSSOP column): `9=S8, 10=S7, 11=S6, 12=S5, 15=A2, 16=A1`.
