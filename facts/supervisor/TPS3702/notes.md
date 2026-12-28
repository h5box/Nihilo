Both TPS3702CX33DDCR and TPS3702CX50DDCR are window (UV and OV) voltage detectors with two active-low open-drain outputs (UV, OV) and a SET input selecting two fixed threshold bands (C: +/-4% for SET>=VIH(SET), +/-9% for SET<=VIL(SET); A: +/-2% / +/-6%).
`threshold` gives the nominal UV falling trip point from Table 10-2 for SET<=VIL(SET) (first column); Table 10-2 also gives SET>=VIH(SET) UV (3.17V, 4.80V) and OV thresholds (3.60V/3.43V for CX33, 5.45V/5.20V for CX50). Section 5.5 specifies threshold accuracy as -0.9% min, +/-0.25% typ, +0.9% max over -40C to 125C.
Table 10-2 (p. 21) prints hysteresis as 0.5% (rounded), whereas Section 5.5 (p. 5) and Table 10-1 (p. 21) specify 0.55% typ (0.3% to 0.8%) for the X option.
`delay` uses tpd(LH) (35 us nom) and `glitch` uses tpd(HL) (19 us nom) at VDD=2V, 2.5% overdrive, RPU=10kohm (Section 5.6, p. 6); startup delay tSD is 300 us nom after VDD>=2V.
`output_low` lists the first line (VDD=1.3V, IOUT=0.4mA, VOL<=250mV); Section 5.5 also lists VDD=2V/3mA and VDD=5V/5mA (both VOL<=250mV).
`valid_from` uses V(POR) max 0.8V (outputs undetermined below V(POR)); UVLO (VDD falling) is 1.3V..1.7V (below UVLO, UV is low and OV is high-Z).
Absolute maximum IUV/IOV is +/-40 mA (p. 4), storage temp Tstg is -65C to 150C, CDM ESD is +/-750V, and recommended RPU is 2.2kohm to 10000kohm.
Section 5.4 gives RthetaJC(top)=47.8C/W, psiJT=0.7C/W, psiJB=50.8C/W, and RthetaJC(bot)=N/A (no exposed pad). Package option addendum (p. 23-25) also lists .A and G4 variants, omitted per forms.md.
