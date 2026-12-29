Source is clean 19-page ADI Rev. H (D00337-0-5/15(H), 5/15) from LCSC mirror; analog.com drops HTTP/2 streams. Only TMP37 in RJ-5 (SOT-23-5) is TMP37GRTZ-REEL7 (G grade; TO-92 TMP37FT9Z is excluded).
Ordering Guide (p.19) gives no reel qty for -REEL7, so packing is `-`. TMP37 linear operating range is 5C..100C (p.1, p.3, p.19); Table 1 header states -40C..125C for combined TMP35/36/37, and p.1 notes extended operation to 150C at 5V with reduced accuracy.
G-grade accuracy (Table 1, p.3): +/-3C max (+/-1C typ) at 25C, +/-4C max (+/-2C typ) over rated temperature (5C..100C).
at_zero=0V comes from Table 4 (p.8) Offset Voltage = 0V (linear intercept for VOUT = 0V + 20mV/C * T; rated range begins at 5C).
Misprint on Table 1 (p.3) Load Regulation second row prints "-105C <= TA <= +125C" (likely +105C); first row (-40C..+105C, 6 typ / 20 max mC/uA = 6/20 C/mA at 0..50uA load) covers all of TMP37's rated range.
line_regulation (PSRR, p.3): 30 typ / 100 max mC/V at 25C (second row 50 mC/V typ over 3.0..5.5V, no max).
load_capacitance in Table 1 (p.3) prints Min 1000 pF, Typ 10000 pF (p.17 prose says "up to 10,000 pF without oscillation").
Table 1 also lists ISC=250uA max (amps uses IL=50uA max), ISY(OFF)=0.01 typ / 0.5 max uA, and VIH=1.8V min (VS=2.7V) / VIL=400mV max (VS=5.5V) for nSHUTDOWN (internal pull-up current source to +VS, p.9).
Table 3 (p.4) lists SOT-23 (RJ-5) thetaJA=300C/W and thetaJC=180C/W (no side specified and no exposed pad, so theta_jc_bottom is `-`); time_constant is `-` because p.9 (<50s air, <3s oil) and p.7 curves are only for TMP35/36 SOIC/TO-92.
No ESD HBM rating, watts, theta_jb, output_ohms, VOUT vs T table, or SOT-23-5 land pattern are printed in the datasheet.
