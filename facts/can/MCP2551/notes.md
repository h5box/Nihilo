Official Microchip DS21667F (July 2010) fetched from LCSC mirror (microchip.com skipped; newer DS20001667G exists on Microchip/Mouser).
source.csv adds MCP2551T-E/SN and MCP2551-E/SN (SOIC-8, -40..125 C); packing counts are not printed in DS21667F, and PDIP (P) parts are omitted.
Industrial -I/SN (-40..85 C) rows win where split by grade: ambient=-40..85 C, current_standby=365 uA (465 uA for E), delay_recessive=125 ns (170 ns for E).
esd-bus is - because p8 6 kV on CANH/CANL is HBM (not IEC 61000-4-2); esd-hbm=4 kV is the lowest pin rating (p8). ISO-7637 transients are ±250 V (p8).
p9/p10 print W/kW instead of ohm/kohm (missing Symbol font) in D2 (47 kW), D13 (40W..60W), D20 (5..50 kW), D22 (20..100 kW); recorded in kohm.
VREF (pin 5, VDD/2, ±50 uA load, p10) is typed power-out (reference output per forms.md §3). p8 names Rs as Vs.
receiver_threshold=0.5..0.9 V uses the first printed range (-2..7 V, matching Fig 2-3 p11); -12..12 V gives 0.4..1.0 V. bus_short=200 mA from D14 (VCANH=-5 V); D15 is 100 mA typ (±40 V), D16 CANL is 200 mA.
data_rate=1 Mbit/s (p1; p12 fBIT=16..1000 kHz). loop_delay=130 ns (TtxL2rx(d), VRS=0 V, p12; Rs=47 kohm is 250 ns; TtxH2rx(r) is 175 ns I / 235 ns E). Standby TbusD2rx(s)=550 ns (p12); normal rx-only delays unprinted.
TXD pull-up 25 kohm is from p5 text; Rs input_high=0.75 xVCC (D34 p10), input_low=0.3 xVCC (Table 1-1 p4), input_current=200 uA (D35 p10; Table 1-1 high-speed <610 uA).
lockout=3.4..4.0 V (VPORL, p9; VPORH=3.8..4.3 V, hysteresis 0.3..0.8 V). shutdown_temperature=155..180 C (D37 p10; p3 text cites 165 C nominal). No watts/theta-ja printed.
