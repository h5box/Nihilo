Source is TI SCAS281T (Rev. T, Revised November 2016; Package Option Addendum 10-Jun-2022, Tape & Reel 9-Aug-2022) via LCSC mirror.
Lead-finish-only variants SN74LVC04ADRG3 (SN) and SN74LVC04ADRG4 (NIPDAU) are omitted from source.csv; SN74LVC04AD (tube 50) and SN74LVC04ADT (reel 250) share case D (SOIC-14).
Section 8.1 (p.11) states the devices are specified for partial-power-down using Ioff, but Section 6.7 Electrical Characteristics has no numeric Ioff specification, so off_current is left as -.
Section 6.1 Ptot=500 mW applies to TA=-40 to 125 C; footnote (4) states for the D package it derates at 8 mW/K above 70 C.
Page 27 shows both copper pad geometry (Example Board Layout: 1.55 x 0.60 mm, centres 5.40 mm, pitch 1.27 mm) and stencil openings (1.50 x 0.55 mm); case.csv uses the copper pad values.
Page 26 package outline uses inches as controlling units with mm in brackets; mm values are copied per rule.
Section 6.8 delay typicals are from TA=25 C and min/max from TA=-40 to 125 C (SN74LVC04A rows only, excluding SN54LVC04A -55 to 125 C rows).
