revision is * (first TI edition SLVSGT8, December 2022).
overvoltage_rise uses fixed input OVP threshold VOVP(R) 5.55/5.98/6.5 V (OVLO=GND, TJ=25C, p.6, first printed); overvoltage_fall 5.87 V is printed in s.7.2 block diagram (p.14; p.6 prints VOVPhvs 85/111/135 mV). OVLO pin comparator thresholds are 1.2/1.24/1.27 V rising and 1.1/1.13/1.161 V falling (p.6).
slope_open is 5.17 V/ms (SRON at VIN=12 V, p.7, matching p.1); p.7 also lists 4.43 V/ms (3.3 V) and 5.19 V/ms (18 V). TPS25961 has NO dVdt pin despite a stray mention in s.6.7 text (p.7); s.7.3.3.1 (p.16) states SRON is fixed internally.
on_ohms uses 106/177 mOhm (4.5..19 V, IOUT=1 A, RILIM=34.48 kohm, p.6, matching p.1 title & VIN=12 V header); 2.7..4.5 V is 132/240 mOhm, and RON scales upward in discrete steps at higher RILIM (avoid ranges in Table 7-1, p.18).
limit_constant 50000 V is from Eq. 5 (ILIM>=200 mA, p.17); Eq. 4 for <200 mA is RILIM=50000/(ILIM-0.000002).
after_fault is retry: s.7.3.5 (p.19) states 3 auto-retry attempts (tTSD,RST=110 ms, p.7) then latch-off until power cycle or EN/UVLO < VSD(F) (0.6 V, p.6).
reverse current blocking is not mentioned anywhere in SLVSGT8; left -. TJ abs max is "Internally limited" (p.4), so junction_most is -.
ambient -40..125 C is from p.30 addendum Op temp (only TJ given in s.6.3/s.6.5). TPS25961DRVR.A plating variant (p.30, 9-Nov-2025) omitted per forms.md s.2.
Package outline DRV0006A rev D (p.34-35) is dated 09/2026.
