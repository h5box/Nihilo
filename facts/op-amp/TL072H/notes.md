Combined TI datasheet SLOS080W (Rev. W, Jul 2025; Addendum 22-Dec-2026); TL072H uses the new die only (Sec. 5.7, 5.10) and "All other devices" rows in Tables 5.1 and 5.3.
Other TL072xx SOIC-8 (D) parts in the same addendum (TL072ACDR, TL072BCD, TL072BCDR, TL072CDR, TL072IDR) may use legacy die specs (Sec. 5.8) and differ in temp range/reel qty; omitted here to match TL072H.
ESD contradiction: p.1 prose states "High ESD (1.5kV, HBM)", whereas Table 5.2 (p.10) and Sec. 7.1 (p.29) state +/-2000 V HBM (table wins; CDM +/-1000 V).
Input limits (Table 5.1, p.10): common-mode abs max is (VCC-)-0.5V to (VCC+)+0.5V (over-supply 0.5V above VCC+), differential VS+0.2V, input current +/-10mA; output short-circuit is continuous (no amps rating).
Input operating range discrepancy: Table 5.3 (p.11) lists (VCC-)+4V to (VCC+)+0.1V, while Table 5.7 EC (p.13) lists VCM = (VCC-)+1.5V to VCC+ (used for common_low/common_high).
gain takes first AOL line (118/125 dB at RL=10kohm, -40..125C); second line at RL=2kohm is 115/120 dB (p.13).
supply_current (p.14, per amp) takes 937.5uA typ (25C, general; 1125uA max at 25C) and 1143uA max (-40..125C, specifically labeled TL072H; general row gives 1130uA max).
bias_current takes +/-1pA typ, +/-120pA max at 25C (SOIC-8; DCK/DBV are +/-300pA max, full temp +/-5nA max).
Thermal data (Table 5.5, p.11, TL072xx D-8): RthetaJA=147.8C/W, RthetaJB=91.4C/W, RthetaJC(top)=88.2C/W, RthetaJC(bot)=N/A.
D0008A drawing (p.76-77) states controlling dimensions are inches, with metric values in brackets; case.csv uses the printed millimetre values.
