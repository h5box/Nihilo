source.csv: SLLSF32C (Mar 2019) includes addendum dated 6-Feb-2026 (p23); all 4 orderables are SOIC (D) 8, -40 to 125 C. THVD1419* sets differs=data_rate=250kbit/s.
limits.csv: Sec 7.1 (p5) gives no voltage abs max for R (only IO +-24 mA), left `-`, and omits TJ (only Tstg -65..150 C). junction uses Sec 7.4 (-40..150 C, p6); junction_most left `-` because Sec 7.1 omits TJ.
limits.csv: esd-hbm is 8kV (lowest pin group; bus+GND +-16kV, CDM +-1.5kV, p5). esd-bus is 8kV (IEC 61000-4-2 contact, p5); Sec 7.3 also rates bus+GND +-30kV air-gap, +-4kV EFT, +-2.5kV surge (1.2/50 us).
limits.csv: watts is `-` because Sec 7.6 (p6) gives operating power dissipation at TA=125 C (230-470 mW THVD1419; 290-350 mW THVD1429), not a 25 C max rating.
values.csv: driver_common TYP is printed as VCC/2 (left `-` per formula rule; min 1 V, max 3 V, p7). driver_difference uses RL=54 ohm row (1.5/3.5/- V, p7).
values.csv: driver_enable uses nRE = 0 V (receiver on) rows on p8 (16/40 ns THVD1429; 60/250 ns THVD1419); nRE = VCC wake times are 2.8/11 us and 3/11 us. ICC driver-on/receiver-off is 2/2.6 mA (p7).
values.csv: input_ohms is 2 Mohm for DE and nRE (p4); D has an internal pull-up to VCC (p16) with no resistance printed. IIN (6.2 uA max, p7) is specified for 4.5 V <= VCC <= 5.5 V.
case.csv: D0008A outline (p26) lists 3.81-3.98 x 4.81-5.00 mm (p1 nominal 4.90 x 3.91 mm); controlling units are inches, mm in brackets copied.
