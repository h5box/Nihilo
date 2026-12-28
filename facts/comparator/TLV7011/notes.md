Document SLVSDM5 rev F (September 2017, revised March 2020); addendum dated 29-Nov-2026 (pp. 26-28), materials 11-Dec-2026 (pp. 29-33); drawings DCK0005A 4214834/G (11/2024, pp. 34-35) and DBV0005A 4214839/K (08/2024, pp. 44-45).
Front page (p. 1) advertises supply range 1.6 V to 6.5 V, which applies only to dual parts (TLV7012/TLV7022, p. 6); single TLV7011 recommended supply is 1.6 V to 5.5 V (p. 5, abs max 6 V).
Section 6.5 (Dual, p. 6) misprints input voltage range as VCC - 0.1 to VEE + 0.2 (swapped rails); Section 6.4 (Single, p. 5) prints VEE - 0.1 to VCC + 0.2.
Absolute max input pins (IN+, IN-, p. 5) are VEE - 0.3 V to 6 V (diode-clamped to VEE, ±10 mA max); OUT (row TLV7011/7012) is VEE - 0.3 V to VCC + 0.3 V or 6 V whichever is less (Section 6.2 says 7 V for TLV7012).
Output short-circuit duration is 10 s to ground for one comparator per package (p. 5), so amps is not a continuous rating (-).
Section 6.8 (p. 7) puts VIO typ ±0.5 mV at 25 C (offset) and max ±8 mV over -40 C to +125 C (offset_hot); common_low uses the first VCM line (VS = 2.5 V to 5 V: VEE), while VS = 1.8 V to 2.5 V narrows to VEE + 0.1 V.
output_high is subtracted from VS = 5 V (p. 7 prints VOH = 4.7 V min, 4.8 V typ at IO = 3 mA -> 0.2 V typ, 0.3 V max below VCC).
theta-ja and theta_jb differ by package (p. 6): DBV (SOT-23-5) 306.3 / 166.5 C/W, DCK (SC-70-5) 278.8 / 113.2 C/W; both have RthetaJC(bot) N/A.
source.csv includes TLV7011DBVR, TLV7011DCKR, and TLV7011DCKT; omits .A/.B/G4 rows, X2SON-5 (TLV7011DPWR), open-drain TLV7021*, and dual TLV7012*/TLV7022*.
DCK0005A Note 5 (p. 34) states lead width (0.15-0.33 mm) does not comply with JEDEC.
