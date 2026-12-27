Pages 12 and 13 carry footer Rev. 1.0 and header "1A", whereas all other pages carry Rev. 1.1 and "3.5A, Switching Current Limit".
Page 1 states 4.5V to 100V input range, while p. 3 Recommended Operating Conditions limits VIN to 4.5V to 95V (100V is Abs Max). No operating ambient range is printed (only TJ = -40C to +125C).
Page 3 Abs Max prints VSW with duplicated text ("-0.5V" then "-0.5V(-7V for 10ns) to VIN + 0.5V" then "to VIN + 0.5V"); the 10ns pulse rating is omitted from limits.csv. BST to SW is -0.3V to +6V (low end omitted from over-supply).
Page 3 theta-ja and theta_jc_bottom use the JEDEC JESD51-7 4-layer board row (50C/W, 10C/W); watts (3.6W) carries footnote (4) for the EV9486-N-00A 2-layer board (34C/W, 4C/W; note EVB name omits A).
Page 4 TFBDL is mislabeled "to output high" though its condition is VSW falling edge. VFBH is 209/215/221 mV and VFBL is 179/185/191 mV; feedback_voltage uses the 200 mV average from p. 10 (also p. 11-12, 0.2V p. 13).
Page 4 lists EN input current IENI (0.01 uA typ, 1 uA max at VEN=5V) and EN pull-up current IENS (2 uA typ, 3 uA max at VEN=2V); enable_current takes IENI (first printed).
Page 5 curves show ~195 uA quiescent and ~3.2 uA shutdown current at VIN=60V, above p. 4 table typicals (170 uA, 2 uA).
Page 12 heading says "Hysteresis Current Control", while body text and p. 1 state hysteretic voltage-mode control. Variable frequency (no RT/clock, max 1 MHz p. 3); light_load=skip reflects hysteretic operation (p. 12) and p. 7 IOUT=0A waveform.
Figure 4 (p. 16, VOUT=5V) sums parallel C1A+C1B (2x2.2 uF=4.4 uF) and C2A+C2B (4.7 uF+100 uF=104.7 uF; p. 6-9 headers say COUT=100uF); C4 (0.1 uF) is a feedforward cap across R1.
Page 17 Note 1 states inches are the control dimension and mm are in brackets; mm values are copied per forms.md.
