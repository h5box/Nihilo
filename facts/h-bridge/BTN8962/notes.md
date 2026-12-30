Order suffix: sheet prints BTN8962TA (p3) without AUMA1 packing suffix; no packing qty or ambient range given.
limits.csv absolute OUT: 4.1.3 V_DS(LS) (= V_OUT per Fig. 2, p4) is 40V max at Tj>=25C and 38V max at Tj<25C (40V by rule 1.6c/d; -40C designs need 38V); 4.1.2 V_DS(HS) is -40V/-38V min vs VS.
limits.csv amps/peak-amps: 4.1.8 is 27A (TC<125C, rule 1.6c) vs 30A (TC<85C); 4.1.9 10ms pulse is 63A (TC<125C) vs 70A (TC<85C); note 2: current limit may reduce reachable current.
limits.csv: 4.2.2 extended VS is 5.5..40V (deviations possible) vs 4.2.1 normal 8..18V; 4.1.13 ESD HBM is 2kV (IN/INH/SR/IS) and 6kV (OUT/GND/VS).
IS pin is an analog current source (active-high fault I_IS(lim) 4..6.5mA); 4.1.6 gives VS-VIS >= -0.3V (over-supply 0.3V from VS). dk_ILIS=dIL/dIIS is 7.2/10/12.8 x10^3 (p20, not inverted to mirror_ratio), plus offset typ 200uA max 440uA.
high_ohms/low_ohms: table 5.2.1 gives 25C typ only; at Tj=150C max is 13.4mohm (HS) and 16.9mohm (LS). Overview p3 prints path typ 14.2mohm (25C) / max 30.3mohm (150C).
off_time is t_CLS (70/115/210us, p16) switched-mode current-limit shut-off time; fault resets after 2*t_CLS. Overtemperature latches (t_reset >= 4us low on INH); 25kHz on p23 is an example, not a max.
input_delay takes 5.2.14 t_df(LS) at RSR=0ohm (longest way, first RSR; up to 31us max at 51kohm). sleep_current takes 5.1.2 typ 7uA (Tj<85C) and max 65uA (full range; max 13uA at Tj<85C).
theta_jc_bottom is - because HS (0.6/0.9 K/W) and LS (1.7/2.4 K/W) are separate chips (p8). diode_voltage max at Tj=150C is 0.8V (HS) / 0.9V (LS).
case.csv: 10.8x9.4mm footprint pad is in land_tab_*; 1+/-0.3mm tab protrusion in tab_length; 0.8+0.47mm lead pad pitch is not printed directly (land_pitch=-).
