Rev. M fetched from Farnell (analog.com blocked); no ADI document number printed; Revision History dates Rev. M 10/2022 (p2), Ordering Guide says Updated: September 20, 2022 (p20).
AD8628ARTZ-REEL7 (SOT-23-5/RJ-5, single) and AD8629ARZ-REEL7 (SOIC-8/R-8, dual) share this form; extra source.csv rows list all other RJ-5 and R-8 orders (W = automotive, TRZ-EP = -55C..125C).
General Description (p1) says 2.7 V to 5 V single supply, while Tables 1 & 2 PSRR (p3-4) specify VS = 2.7 V to 5.5 V; operating uses 2.7V..5.5V per rule 3.
Electrical values come from Table 1 (VS = 5.0 V, p3) as first printed; Table 2 (VS = 2.7 V, p4) also exists.
gain takes least 120 dB (-40C..125C) and typical 145 dB (25C) per rule 6c (25C min is 125 dB); bias_current is 25C (max 1.5 nA over -40C..125C).
swing_high is computed as 5.0 V minus Table 1 VOH; short_source/short_sink take least 25 mA from 25C line (hot line has no min, only typ ±40 mA).
amps is - (AMR only gives Output Short-Circuit Duration: Indefinite; Table 1 typ IO is ±30 mA at 25C, ±15 mA hot); junction uses AMR -65C..150C.
esd-hbm is - for AD8628 SOT-23-5 (Table 3 HBM ±7000 V is 8-lead SOIC only); theta_jc_bottom is - (no exposed pad; Table 4 θJC: 146 C/W RJ-5, 43 C/W R-8).
Differential input voltage AMR is ±5.0 V or supply, whichever is less (p5); p16 advises series resistor to limit ESD diode current < 5 mA on overvoltage.
output_ohms and load_capacitance are - (curves only: Figs. 19-20 p8, Figs. 25-26 p9); no land patterns; counts_from uses +IN/-IN (+INA/-INA, +INB/-INB) because facts.py:290 strip('-') breaks lone -IN.
