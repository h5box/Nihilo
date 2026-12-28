Official Chinese REV_3.0 (2023.02.01) downloaded from https://www.toppwr.com/uploadfile/file/20240125/65b1c302ad4b1.pdf (byte-identical to tpasic.com copy). No document number or packing quantity printed.
`charge_voltage`, `slow_threshold`, and `again_threshold` record the first printed mode (4.2 V Li-ion, CS=VIN); for 3.6 V LiFePO4 (CS floating) page 5 prints VFLOAL=3.564/3.6/3.636 V and VTRIKL=2.4/2.5/2.6 V, and page 9 gives recharge 3.5 V (vs 4.1 V Li-ion).
`amps` uses Table 1's highest tested constant current (1530 mA typ, 1760 mA max at Rs=0.062 ohm); pages 1/2/7 and Table 2 (page 8) state up to 2 A at Rs=0.047 ohm (Table 2 also lists 1 ohm->100 mA, 0.2 ohm->500 mA, 0.05 ohm->1900 mA, 0.047 ohm->2000 mA).
`current_constant` is 0.1 V (page 8 text "100mV" and formula for I<=500 mA); for I>500 mA page 8 prints Rs=0.095V/IBAT.
`slow_current` is programmable from 10% to 100% of IBAT via RTRICK (page 8 Table 3: 0 ohm->10%, 50 kohm->20%, 114 kohm->30%, 320 kohm->50%, floating->100%); end current stays fixed at 10%.
CS (pin 13) is 3-state (VIN=4.2 V Li-ion, floating=3.6 V LiFePO4, GND=shutdown) with an internal 200 kohm/200 kohm divider between VIN and GND shown in Figs. 3-5; no VIH/VIL levels are printed.
BAT (pin 9) is a voltage/current-sense input (power flows LX->inductor->VS->Rs->BAT+), so it is `analog`; exposed pad `EP` must be tied to GND (page 3).
Quirks: Table 1 prints `VFLOAL` (for VFLOAT), `TEMP` (for TS), `>80` and `<45` in Typ for VTEMP-H/VTEMP-L (pages 6/9 state 80%/45% of VIN); page 10 writes "90% capacity" for recharge vs Table 1's 60/100/150 mV and page 9's 4.1 V/3.5 V.
Other specs: peak input current limit 3.5 A and short-circuit ~350 mA at VBAT<1.2 V (page 10); VADPT 4.1/4.3/4.5 V, VASD 60/100/140 mV rising / 5/30/50 mV falling, F=650/800/950 kHz, DMAX=100%, tss=20 us, tRECHARGE/tTERM=0.8/1.8/4 ms (page 5).
No land pattern or thermal resistances (theta-ja/theta-jb/theta-jc) are printed; Table 1 gives no power dissipation rating.
