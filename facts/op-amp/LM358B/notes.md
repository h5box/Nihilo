Combined datasheet SLOS068AB (Rev. AB, Oct 2024, 68 pages) covers LM158/258/358/2904 variants; source.csv lists only LM358BIDR and LM358BAIDR (SOIC-8 D, .A/.B/G4 plating variants excluded per forms.md s.2). Other families in SOIC-8 (LM358/LM358A, LM258/LM258A, LM2904/B/BA/V/AV) omitted as distinct grades.
Pin 4 is named V- ("Negative supply or ground for single-supply operation"), so kind is power-in per op-amp rules. VS=(V+)-(V-) ratings are placed on V+.
Table 5.1 abs max has differential input voltage VID = -32V..32V and unlimited output short-circuit duration to GND at TA<=25C, VS<=15V (no continuous output current limit, so amps is -).
Table 5.2 ESD (CDM) for LM358B/BA is +-1500V; HBM is +-2000V.
In Table 5.5 (p.6), LM358BA has no TYP cell for VOS at 25C (only MAX +-2.0mV; p.1 text states 300uV typical across B/BA).
Input bias current IB is -10nA typ / -35nA max at 25C (recorded unsigned per rule 1.9); over -40C..85C max is -50nA.
AOL min is 70V/mV at 25C and 35V/mV over -40C..85C; typical 140V/mV (25C). Converted V/mV to V/V (x1000).
swing_low uses the RL<=10kOhm (VS=5V, -40C..85C) row (5mV typ, 20mV max); IOUT=50uA is 100/150mV and IOUT=1mA is 0.75/1V. swing_high lists first IOUT row (50uA: 1.35/1.42V); 1mA is 1.4/1.48V and 5mA is 1.5/1.61V.
IO (p.6, VS=15V) is -20/-30mA source (-10mA over temp) and 10/20mA sink (5mA over temp); ISC (p.6) is +-40mA typ / +-60mA max. IQ (p.7) is 300/460uA per ch at VS=5V, 800uA max at VS=36V.
Package drawing D0008A (4214825/C 02/2019, p.54-55); mm values used (inches are controlling per note 1).
