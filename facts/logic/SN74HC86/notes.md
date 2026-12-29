Source is TI's official bilingual datasheet ZHCSRN1F (Rev. F, April 2021, Package Option Addendum dated 31-Jan-2023, English counterpart SCLS100) served by LCSC; all technical tables, pinout, and mechanical drawings from page 3 onward are in English.
Package Option Addendum lists SN74HC86DR (reel 2500), SN74HC86D (tube 50), and SN74HC86DT (reel 250) in the SOIC-14 (D) package; SN74HC86DE4 is omitted per plating-suffix rule.
Mechanical drawing in this PDF is TI legacy drawing D (R-PDSO-G14) 4040047-5/M (06/11) and land pattern 4211283-3/E (08/12) rather than D0014A; dimensions are taken from the mm values in parentheses (and copper pad geometry, not stencil openings).
Section 6.1 prints no absolute maximum voltage ratings for VI or VO (only IIK/IOK clamp current +/-20 mA, IO +/-25 mA, VCC/GND +/-50 mA); inputs and outputs have clamping diodes to VCC and GND (Fig 8-1, p10), so above_supply is no.
Section 6.2 Recommended Operating Conditions lists VI and VO from 0 V to VCC (high left - as supply-relative) and specifies no IOH/IOL, so output max current 5.2 mA comes from the highest-VCC (6 V) VOL test condition in Section 6.4 (p5).
Table 6.3 lists RthetaJA = 133.6 C/W (updated from 86 C/W in Rev. E), RthetaJC(top) = 89.0 C/W, RthetaJB = 89.5 C/W, psiJB = 89.1 C/W, and RthetaJC(bot) = N/A.
No ESD HBM/CDM rating, power dissipation (watts), delta-ICC, or Ioff spec is given in the datasheet (only a generic ESD warning on p14).
Propagation delay tpd in Table 6.6 is measured with CL = 50 pF (Fig 7-1, p8); TYP values are at 25 C and MAX values are over -40 C to 85 C.
