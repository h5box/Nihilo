isolation: p4 table gives 4470 V_RMS (UL1577, t=1 min) vs 5300 V_RMS (t=1 s); p1 headline lists 5300 V_RMS without duration. Table 1-min value 4470 taken.
working_voltage: 890 V_peak (DIN EN 60747-5-5 V_IORM, p4); creepage: p4 table lists >=7 mm for SMD-4 option 7 (vs >=8 mm option 6; p1 icon and p7 drawing show >8 / 8 min.).
pins.csv: p1 schematic labels both LED cathode (pin 2) and transistor collector (pin 4) as C; mapped to K and C per forms.md.
limits.csv: watts is - because p2 lists separate P_diss (70 mW LED, 150 mW output) with no total; p9 prints "ESD level: HBM class 2" with no voltage.
limits.csv: pulsed ratings omitted from max: I_FSM 2.5 A (tp<=10 us), I_CM 100 mA (tp/T=0.5, tp<=10 ms) on p2; typo "Ouput" on p2.
rise_time/fall_time: p3 non-saturated values taken first (2 us / 2 us, RL=75 ohm); saturated SFH617A-3 (IF=10 mA, RL=1 kohm per Fig. 2) is tr=3 us, tf=14 us.
Curves: transfer_over_current from Fig. 10 (p6, VCE=10 V NS, normalized to 10 mA, Tamb=25 C); transfer_over_temperature from Fig. 8 (p5, VCE=5 V NS, IF=10 mA); fall_time_weak is - because Fig. 14 plots t_on/t_off, not t_f.
case.csv/source.csv: no overall height printed (body 3.5+-0.3 mm, standoff 0.35+0.25/-0.3 mm, p7); DIP-4 drawing gives body dims and lead end width 0.5+-0.1 mm (shoulder 0.85+-0.1 mm); X017T adds VDE option 1; p8 shows 13" reel with no qty/reel.
