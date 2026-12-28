BQ298012RUGR specs from Device Comparison Table (p.3); .A plating variants excluded from source.csv.
Internal OT is Disabled on BQ298012 (other variants offer 75 or 85 C, +/-10 C acc, 15 C hys, 4.5 s delay); BQ298218 enables 5 Mohm PTC pullup on CTR.
Abs max/rec op tables list no TJ max; only Tstg (-55 to 150 C) and TA (-40 to 85 C). RthetaJC(top)=75 C/W; no bottom exposed pad.
Recommended operating CHG/DSG limits are formulas: VSS to VDD + VDD*AFETON (AFETON=1.75 typ UVP<VDD<3.9V, 1.55 typ VDD>4.0V).
Supply current has two rows on p.6: VDD>4.0V (5 typ, 8 max uA, recorded) and UVP<VDD<3.9V (4 typ, 6 max uA); FETs off IFETOFF=2 typ, 4 max uA.
Threshold tolerances are separate rows, not combined: OVP +/-10/15/25 mV, UVP +/-20/30/50 mV; release hyst VOVP_HYS and VUVP_HYS = 200 mV typ (150-250 mV).
Misprint on p.7 in VOC_ACC: row prints "20 to approximately 5 mV" with MIN=-3, TYP=2, MAX=3 mV (likely meant 20 to 55 mV, +/-3 mV). OCC/OCD <20 mV is +/-1 mV.
ZVCHG (0 V charging) enabled on BQ2980xx (V0CHGR=2 V min, V0INH=1 V max); below V0INH CHG becomes high-Z. CDM ESD is +/-250 V.
RUG (X2QFN-8) pads are asymmetric: 4 corner leads 0.20-0.30 x 0.30-0.40 mm, 2 center leads (2,6) 0.15-0.25 x 0.30-0.40 mm, 2 end leads (4,8) 0.25-0.35 x 0.35-0.45 mm.
Land pattern (p.34) uses 1.85 mm outer height with 0.58 mm pads (0.69 mm gap, labeled 0.70 mm); oriented to match p.33 Top View (pins 1-3 bottom L-to-R).
