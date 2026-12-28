LMT85DCKR, LMT86DCKR, and LMT87DCKR are not orderable in SNIS167E (lmt84.pdf, which only lists LMT84 parts; Table 2 p3 cites LMT85/86/87 as separate devices), so their source.csv rows have - behind them; TO-92/TO-92S (LP, LPG, LPGM, LPM) and .A/.B rows are omitted.
values.csv and limits.csv describe LMT84DCKR (SC70-5) from SNIS167E; case.csv has - placeholder rows for the unlisted case=- order numbers so facts.py check passes.
Table 7.5 (p6) has no standalone 25 C accuracy row (error_room is -); error combines MIN/MAX -2.7..2.7 C from the widest sub-range (70..150 C; also 0..70 C and -50..0 C at VDD >= 1.6 V) with TYP 0.4 C (±0.4 C over -50..150 C, VDD = 2.3..5.5 V).
load_regulation is printed in mV, not V/A or ohm (p6): source <= 50 uA gives -1..-0.22 mV, sink <= 50 uA gives 0.26..1 mV (VDD-VOUT or VOUT >= 200 mV), so load_regulation is -.
amps uses Output drive ±50 uA typ (p6); abs max output current is -7..7 mA (p5), and input current at any pin beyond supplies is limited to ±5 mA (p5 note 3).
supply_current uses the widest temperature row -50..150 C (5.4 uA typ, 9 uA max, p6); 30..150 C has 8.1 uA max.
load_capacitance is 1100 pF typ (p6, CL <= 1100 pF without resistor, p12); Table 4 (p12) specifies min series resistor 3 kohm (1.1..99 nF), 1.5 kohm (100..999 nF), or 800 ohm (1 uF).
time_constant is - for SC70-5 (DCK); the 10 s typ (1.2 m/s airflow) figure on p1/p8 is for LMT84LPG (TO-92S) only.
junction high is 150 C from 7.1 TJMAX (p5); 7.6 header (p6) states MIN/MAX apply for TA = TJ = TMIN to TMAX (-50..150 C).
Table 3 (p9-10) follows Eq. 1 (p10); VDD - VOUT = 1 V causes a small output voltage shift (sec 8.4.4, p12) already included in Table 7.5 accuracy.
