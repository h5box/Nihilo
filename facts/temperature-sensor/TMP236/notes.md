Datasheet SBOS857E (Rev E, May 2019) covers both TMP235 and TMP236; the appended Package Option Addendum (pp. 14-16) is dated 29-Nov-2026 and DBZ0003A drawings (pp. 19-20) are 4214838/F 08/2024.
Section 6.4 Thermal Information (p. 4) is headed TMP235 only with no separate TMP236 column; RthetaJA=167 C/W and RthetaJB=146 C/W are taken from the shared DBZ (SOT-23) column.
Section 6.3 Recommended Operating Conditions (p. 4, updated in Rev E from -50..150 C) gives TA=-40 C to +150 C for both devices, contradicting Section 6.5 (p. 5), Table 4 (p. 10), and the addendum (p. 14), which give -10 C to +125 C for TMP236.
Table 2 TMP236 Piecewise Linear Function Summary (p. 9) prints the first range as -40 to +100 C (19.5 mV/C) despite TMP236 being specified down to -10 C elsewhere; copied verbatim.
Table 4 TMP236 Transfer Table (p. 10) lists ideal and piecewise linear columns; piecewise linear values are entered because Section 7.3 (p. 8) says they are used for accuracy specs (2842.4 mV at 125 C vs 2838 mV ideal).
TACY at 25 C (error_room, p. 5) prints +/-0.5 C (A2) and +/-1 C (A4) only in TYP (no min/max), entered as -0.5..0.5 and -1..1; error over -10 C to +125 C prints MIN/TYP/MAX (-2/+/-0.5/+2 and -4/+/-1/+4 C), entered with typical 0.5 and 1 (without +/- per rule 4).
Page 1 states 9 uA typical quiescent current, which is the TMP235 (2.3 V) value; TMP236 IDD in Section 6.5 (p. 5) is 10 uA typ (25 C, VDD=3.1 V) and 15 uA max (-10 C to +125 C).
CLOAD (p. 5) is named "Typical load capacitance" but 1000 pF is in the MAX column (described as maximum capacitive load on pp. 1 and 11).
Thermal response tRES=1.3 s (p. 5) is specified only for SC70, not SOT-23 (DBZ), so time_constant is `-`; Figure 11 (p. 7) also appears to mislabel the x-axis as Time (ms).
source.csv includes only SOT-23 (DBZ) rows (omitting .A/G4/G4.A plating duplicates and SC70/DCK rows), including obsolete DBZT and co-documented TMP235 DBZ order numbers printed in full on p. 14.
