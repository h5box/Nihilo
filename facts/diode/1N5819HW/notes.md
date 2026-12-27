Official Diodes Incorporated DS30217 Rev. 20 - 2 (December 2020), 5 pages, from Future Electronics; p.1 notes separate automotive datasheet 1N5819HWQ.
Ordering table (p.1) has no ambient temp column; p.2 gives TJ, TSTG = -65 to +125 C (so ambient in source.csv is -).
p.2 Maximum Ratings: single phase, half wave, 60 Hz resistive or inductive load; derate current by 20% for capacitive load.
IFRM (repetitive peak forward current, tp <= 1 ms, duty <= 0.5) is 1.5 A on p.2, distinct from IFSM = 25 A.
Note 5 (p.2) for PD and RthetaJA: FR-4 2"x2", 2 oz copper, single sided, cathode pad 0.75"x1.0", anode pad 0.25"x1.0".
Contradiction: p.2 table gives RthetaJA = 222 C/W (Note 5), while Fig. 5 (p.3) prints RthetaJA = 300 C/W (Note 5); table value used.
reverse (p.2) prints TA = +25 C and +100 C in Test Condition; entered as tj= per forms.md.
forward_curve (Fig. 1, p.3) read from TA = 25 C curve (0.20 V at 0.01 A, 0.26 V at 0.1 A; traced through 0.1-0.56 A to ~0.46 V at 1 A inside the 0.42-0.47 V overlap, slightly above p.2 max 0.450 V).
reverse_curve (Fig. 2, p.3) read at VR = 8 V: ~15 uA (25 C) and ~750 uA (100 C); note p.2 table typ at 100 C is higher (1 mA at 4 V, 1.5 mA at 6 V).
amps_temperature (Fig. 4, p.3) knee at 90 C (linear fit to derating slope gives 89.7 C); Fig. 4 slope meets 0 A slightly past 125 C (~126 C).
