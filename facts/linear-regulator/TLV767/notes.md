Source is TI SLVSE84D (December 2017, revised July 2021); the Package Option Addendum is dated 25-Jul-2026 and the DRV0006A drawing is 09/2026.
TI `.A` and `G4` plating variants in the addendum (pages 26-27) are omitted per forms.md; only WSON-6 (DRV) numbers are listed.
Recommended max IOUT is 0.8 A for 2.5 V <= VIN < 3 V and 1 A for VIN >= 3 V (page 5); current_limit is 0.81..1.6 A for 2.5 V <= VIN < 3 V and 1.1..1.6 A for VIN >= 3 V (page 6).
Dropout at 800 mA (2.5 V <= VIN < 3.0 V) is entered only for TLV76701DRVR because TLV76733DRVR (3.3 V) exceeds 3.0 V; Note 2 (page 7) also says VDO is not measured for fixed devices with VOUT < 2.5 V.
output_tolerance uses -1..1% (also true for adjustable VREF over temperature, page 6); fixed VOUT options span 0.8..6.6 V while Recommended Operating Conditions lists VOUT 0.8..14.6 V (adjustable).
loaded_current is - because IQ (page 6) only lists IOUT = 0 mA; the separate IGND row gives 1.5 mA typ at IOUT = 1 A, VIN >= 3.0 V.
enable_current is - because IEN = 400 nA typ (page 6) is the internal pullup current measured at VEN = 0 V (disabled); output pulldown is given as IPULLDOWN = 1.2 mA typ, not ohms (pages 6, 16).
COUT min 1 uF requires at least 0.5 uF effective capacitance (page 5, Note 1); CFF >= 10 pF is required if feedback divider current < 5 uA.
Thermal pad (EP) is marked ground because Table 5-1 recommends tying it to a ground plane (also allows floating), and Note 3 (page 41) requires soldering it to the PCB.
Absolute maximum ratings (page 5) list TJ as -50C to 150C (recommended -40C to 125C), and OUT/SNS max is VIN + 0.3 V or 18 V, whichever is smaller.
