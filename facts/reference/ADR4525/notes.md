Downloaded official Analog Devices Rev. 0 datasheet (footer D10203-0-4/12(0), copyright 2012, 32 pp.) from RS Online because analog.com refuses automated fetches; newer revisions exist on analog.com.
Ordering Guide (p. 32) lists Ordering Quantity 98 for ADR4525BRZ/ARZ and 1,000 for ADR4525BRZ-R7/ARZ-R7 without printing carrier words (tube/reel), so packing is -.
B-grade specs (target ADR4525BRZ-R7, ADR4525BRZ) in Table 4 (p. 4): initial error is ±0.02% and 500 uV max at 25 C; A-grade (ADR4525ARZ, ADR4525ARZ-R7) is ±0.04% (1 mV) and 4 ppm/C max.
Page 1 headline quotes 300 mV max dropout at 2 mA for VOUT >= 3 V; for ADR4525 (2.5 V), Table 4 (p. 4) specifies 500 mV max at both no load and IL = 2 mA (-40 C to +125 C).
Table 4 (p. 4) also gives sinking load regulation 60 ppm/mA typ, 120 ppm/mA max (IL = 0 to -10 mA sink); load_regulation records the sourcing line (30/80 ppm/mA).
Table 9 (p. 9) gives only Supply Voltage (16 V) and temperature ranges (no VOUT abs max, no ESD HBM number, no continuous short-circuit current); Table 10 (p. 9) gives thetaJC = 42 C/W, left out of theta_jc_bottom because SOIC_N (R-8) has no exposed bottom pad.
Page 30 gives only the power dissipation formula PD = (TJ - TA) / thetaJA, so watts is -.
Table 12 (p. 31) confirms minimum required output capacitor is 1.0 uF for ADR4525 (Table 4 p. 4 gives 1 to 100 uF); Figure 2 (p. 10) marks pin 8 TP (Test Pin, do not connect).
No land pattern / recommended footprint drawing is included in this datasheet, so all land_* rows in case.csv are -.
source.csv omits other voltage models in the family datasheet (ADR4520, ADR4530, ADR4533, ADR4540, ADR4550).
