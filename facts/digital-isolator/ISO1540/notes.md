Edition SLLSEB6F (July 2012 - revised December 2022); appended TI addendum (p29) is dated 6-Feb-2026. `.A`, `G4`, and `G4.A` variants omitted per §2.
ISO1540 has 2 bidirectional channels (SDA, SCL); ISO1541 has bidirectional SDA and unidirectional SCL (side 1 -> side 2, open-drain output per Fig. 7-2).
working_voltage: §6.6 prints no VIOWM (only VIORM=566 VPK, peak not rms); §6.7 prints CSA/IEC 62368-1 300 VRMS (first printed, chosen) and CQC 250 VRMS max.
input_high/input_low are VIH/VIL from §6.3 (p6): side 1 VIL1=0.5 V max, VIH1=0.7xVCC1 min; side 2 VIL2=0.3xVCC2 max, VIH2=0.7xVCC2 min.
input_rise/input_fall are VIHT/VILT thresholds from §6.9 (p10): side 1 520..700 mV / 480..660 mV; side 2 0.4..0.5xVCC2 / 0.3..0.4xVCC2 (side 1 VIL1 vs VILT1 reflects offset low buffer).
delay and distortion are first printed lines at 4.5V..5.5V (tPLH1-2=31/62 ns, PWD1-2=38/80 ns); also tPHL1-2=70/139 ns, tPLH2-1=55/80 ns, tPHL2-1=47/85 ns, PWD2-1=8/34 ns, tLOOP1=110/180 ns.
output_low is side 1 VOL1=570..800 mV (first printed, offset to prevent latch-up); side 2 VOL2=0.4 V max at 0.5..35 mA (p10).
current_1/current_2 are first printed static lines (inputs low, open load) at 4.5V..5.5V; no switching rate is given in §6.10 (p11).
rest_level: Table 7-2 (p21) lists Z (open-drain released, externally pulled high) when VCC1 or VCC2 < 2.1 V. watts: - because §6.5 PD=105 mW (37/68 mW) is at TJ=150 C, 5.5 V, 1 MHz, not TA=25 C.
esd-hbm: 4000 V all pins (lowest printed; bus pins are 8000 V, p6). data_rate: 1 Mbps from §8.1.1 (p22; fMAX=1 MHz, p6).
