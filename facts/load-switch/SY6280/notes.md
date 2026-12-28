Used Silergy SY6280/A Rev1.0E (© 2018, 11 Silergy pages + 1 Oneyac trailing banner = 12 PDF pages), newer than Rev1.0C (adds IQ max 50 uA, changes ESD MM 200 V to CDM 500 V).
SY6280AAC has auto output discharge (RDIS = 120 ohm typ); SY6280AAAC has no output discharge function.
limits.csv amps uses 2 A ("2A Load Current Capability" on p. 1; p. 7 says current limit beyond 2 A is not recommended); no continuous/pulsed current appears in AMR or ROC.
Current limit is programmable by RSET: ILIM(A) = 6800 / RSET(ohm); table gives ILIM(min) = 0.4 A (minimum programmable limit, not a fixed built-in limit).
p. 4 names EN thresholds "EN Rising Threshold" (MIN 2 V) and "EN Falling Threshold" (MAX 0.8 V); per forms.md §9 they are placed in enable_high/enable_low because only MIN/MAX are printed.
p. 4 prints single Turn-on Time TON (130 us) and Turn-off Time TOFF (20 us) at RL=10 ohm, COUT=1 uF, VIN=5 V, recorded in on_delay/off_delay with rise_time left -.
p. 2/4 θJC = 130 C/W is measured at Pin 2 (SOT23-5 has no exposed pad), so theta_jc_bottom is left -. ESD CDM is 500 V; lead soldering 260 C (10 s); storage -65..150 C.
p. 9 SOT23-5 drawing prints body thickness 1.0–1.3 mm (A2) and standoff 0.01–0.1 mm (A1) separately without total seated height A, so case.csv height is left - (not summed).
p. 7 stresses VIN must not exceed 5.5 V (even transient overshoot >5.5 V risks EOS failure); 10 uF ceramic CIN and COUT strongly recommended.
