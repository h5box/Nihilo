Datasheet SLVSH75A (August 2023 - revised January 2024, 16 pp.) from ti.com/lit/gpn/TSM24CA (canonical `tsm24ca.pdf`). Addendum dated 9-Nov-2025; DBZ0003A drawings dated 08/2024.
`source.csv` `ambient` (-55C..150C) follows p. 9 Op temp per forms.md s.2, contradicting p. 4 Sections 5.1 and 5.4 (`TA` = -40 to 125 C); `Tstg` is -65 to 155 C.
`TSM24CADBZR.B` (p. 9, identical specs and marking `35P8`) is omitted per forms.md s.2 (TI `.B` variant suffix).
Table 4-1 (p. 3) names both pads 1 and 2 `IO` (symmetric bidirectional; connect either to IO and the other to GND) and pad 3 `NC` (leave floating).
`limits.csv` `standoff` is 24V (`high`); `VRWM` is symmetric -24 V to 24 V (p. 5). Steady `watts`, `junction` max, `forward`, and numeric `dynamic_ohms` (`RDYN` mentioned qualitatively on p. 7) are not printed.
Also on p. 4 (not asked): IEC 61000-4-2 Air Discharge ±30000 V, JEDEC CDM ±1000 V, `RthJB` = 39.4 C/W, `RthJC(top)` = 104.1 C/W.
Typo on p. 5 Section 5.6: `VCLAMP` cites footnote `(3)`, but only footnotes `(1)` and `(2)` exist (where `(2)` describes the 8/20 us IEC 61000-4-5 waveform).
Fig. 5-2 (p. 6) plots typical capacitance ~11.45 pF at 0 V down to ~10.45 pF at 24 V (slightly below Table 5.6's 12 pF typ at 0 V); `capacitance_curve` is `-` since the table line exists.
p. 13 DBZ0003A body dims exclude mold flash/protrusions/gate burrs (max 0.25 mm/side); `lead_length` (0.2..0.6 mm) differs in min foot length from JEDEC TO-236 (Note 3). p. 14 shows NSMD preferred (0.07 mm max mask expansion).
