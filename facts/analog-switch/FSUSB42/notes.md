FSUSB42UMX (UQFN10, CASE 523BC, p7-p8) is omitted from source.csv as it uses a different case from FSUSB42MUX (MSOP10, CASE 846AP).
p1 prints FSUCB42 in the marking key (FSUSB42 on p7), UMLP for UQFN10, and ICCT at VCC=4.4 V (p4 table: VCC=4.3 V); spaced typos appear on p1.
Active-low OE (overbar on p1-p6) is written nOE; tables and figures also refer to SEL as S.
Abs max VSW (-0.50 to 5.25 V, p3) states (VCC = 0 V); IIN condition (p3) prints VSW = 0 to VCC (evidently VCNTRL).
ESD HBM (p3): All Pins 7 kV (used), I/O GND 8 kV, Power to GND 16 kV, D+/D- 9 kV (p1 says 8 kV); IEC 61000-4-2 D+/D-: 8 kV contact, 15 kV air; CDM 2 kV.
No thermal ratings (theta-ja/theta_jb/theta_jc_bottom), watts, junction, or junction_most are given; TSTG is -65 to +150 C (p3).
on_ohms_flat is -: p3 delta RON (0.65 ohm typ at VCC=3.0 V, VSW=0.4 V) is matching, not flatness. IOFF (VCC=0 V) is also -2 to 2 uA; ICCT is 10/15 uA max (p4).
tBBM (p4) has two rows (VCC=2.4 V: 2.0..10 ns; 3.0..3.6 V: 2.0..6.5 ns); first row taken per 1.6(d). AC typ is at VCC=3.3 V, 25 C; BW at CL=5 pF is 550 MHz typ (p1 says >720 MHz).
signal_high is -: p3 Recommended Operating Conditions give a fixed VSW max of 4.5 V (not relative to VCC, 2.4 to 4.4 V), so no VCC-referenced offset is printed (avoiding computed 4.5-4.4=0.1 V). signal_low = -0.5 V vs GND.
CASE 846AP (p9) also gives body-to-tip (0.95) mm REF, standoff 0.00..0.15 mm, body thickness 0.85±0.10 mm, and Note E IPC7351#SOP50P490X110-10AN.
