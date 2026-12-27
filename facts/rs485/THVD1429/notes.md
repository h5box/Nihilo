TI SLLSF32C (Nov 2018, rev Mar 2019; p23 addendum 6-Feb-2026) covers both THVD1429 (20 Mbit/s) and THVD1419 (250 kbit/s); values.csv uses a part column for speed-dependent items.
source.csv also lists THVD1419DT and THVD1429DT (same SOIC-8 case, small reel 250).
esd-hbm records 8kV (lowest rating, all other pins, §7.2 p5); bus terminals are ±16kV HBM. §7.3 (p5) also gives ±30kV air-gap ESD, ±4kV EFT, and ±2.5kV IEC 61000-4-5 surge.
R has no voltage rating in §7.1/§7.4 (abs max IO is ±24mA, p5). operating high for nRE/DE/D is - because §7.4 (p6) prints VIH max as VCC.
§7.6 (p6) gives self-consumption PD (230-470 mW at 125C), not package max dissipation, so watts is -. §7.1 (p5) omits TJ max (TSTG max is 150C; §7.4 operating TJ is -40..150C), so junction_most is -.
driver_common typ is printed as VCC/2 (left -); receiver_rise min and receiver_fall max say See (1) (left -, VTH+ >= VTH- + VHYS).
bus_current at vbus=-7V (MIN -100, TYP -65 uA) and vbus=-12V (MIN -150, TYP -100 uA) drop signs so larger magnitudes sit in most (p7).
driver_enable uses the nRE=0V (receiver on) row: 16/40 ns (THVD1429DR) and 60/250 ns (THVD1419DR); nRE=VCC rows are 2.8/11 us and 3/11 us (p8).
nRE has 2Mohm internal pull-up and DE has 2Mohm internal pull-down (p4); D has an internal pull-up (p16) with no ohms printed. input_current (±6.2uA, p7) is specified at 4.5V<=VCC<=5.5V.
p26 note 1 states inches control, mm taken per forms.md; D&E exclude mold/interlead flash.
