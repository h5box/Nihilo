amps=73.5A (IDSM) and watts=8.3W (PDSM) at TA=25C are the only ambient-referenced rows printed; Note A states PDSM uses RthetaJA t<=10s (max 15 C/W) with TJ(MAX)=150C (note (150-25)/15 = 8.33W).
theta-ja uses steady-state typ 35 C/W per rules (steady-state max is 45 C/W, also used in Fig. 16; t<=10s is 10 typ / 15 max C/W).
case_amps=400A at TC=25C (and 400A at TC=100C); Note G states the maximum current rating is package limited, but only one current value is printed so case_amps_package is -.
Ciss/Coss/Crss are measured at f=200kHz (not 1MHz); Rg is measured at f=1MHz.
diode_current (IS=350A) appears in the Max column of the Electrical Characteristics table with no typ value.
Used TOLLA.pdf (PO-00272 Version F, linked from the AOTL66608 product page) as document B rather than TOLL.pdf (PO-00251), because the datasheet and ordering table name the package TOLLA and the two drawings differ slightly in land-pattern slot positions.
TOLLA has 8 leads along one edge (pin 1 G, pins 2-8 bridged internally as S) plus the large back/bottom drain pad EP (D): 9 pads total.
In case.csv, body_along uses the wider bottom datum-A width 9.80..10.00 (top view body is 9.70..9.90 due to draft angle); lead_length uses the underside terminal length 1.71..1.91 (lead protrusion outside body is 0.50..0.70); below_along uses the (8.50) ref width (inner notch width is 7.40..7.60); below_across uses 6.55..6.75 (to non-exposed dashed line is (7.15) ref).
The top drain flange is notched across the full width with 0.60..0.80 protrusion (entered under tab_length; tab_width left - because of the notched shape).
In the land pattern, pins 2-8 share a comb-shaped pad with 0.20mm slots; land_pitch and land_width are not printed as single values so left -.
