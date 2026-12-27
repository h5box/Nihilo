Page 1 uses non-embedded Identity-H Arial/Arial,Bold CID fonts (PDFium/Poppler garble glyphs); rendered via Ghostscript mapping those to LiberationSans GIDs (ASCII 0x20-0x7E widths verified exact) and inspected at 250-450 dpi.
URL filename specifies (5Omil) with letter O; PDF pages print MB10S without -50MIL and give no document number, date, or packing quantity (identical SHA256 to LCSC C2488).
Header mismatch: page 1 states Voltage Range 100 to 1000 V olts, while pages 2-3 state 50 to 1000 V olts; table lists MB1S through MB10S only.
ambient in source.csv is - because the table prints TJ (-55 to +150 C), not ambient temperature.
IF(AV) = 1.0 A is rated at Tc=115 C (case temperature, matching Fig. 1); for capacitive load current derate by 20%.
IR (5.0 uA at TA=25 C, 40 uA at TA=125 C) omits "per leg" unlike VF, CJ, and thermal resistance; RthetaJA (85 C/W) and RthetaJC (25 C/W) are per leg on glass epoxy PCB with 4x1.5"x1.5" (3.81x3.81 cm) copper pad.
I2t = 5.08 A2s (t<8.3ms) and RthetaJC = 25 C/W are on page 1 but absent from the bridge form; no watts or recovery time (trr) is given.
Page 1 drawing prints .053(1.53) (0.053 in = 1.35 mm, likely transposed); height uses overall 3.0 mm MAX (.106(2.70)/.090(2.30) omits .008(0.20) MAX standoff).
Page 3 Suggested Pad Layout table labels its single column Min, so P1/P2/Q1/Q2 are entered in least.
Minor datasheet typos: unlss, capactiance, Surage (Fig. 5), Instaneous (Figs. 2-3).
