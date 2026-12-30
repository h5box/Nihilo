output_voltage is - because TLV61046A is an adjustable boost converter (3.3..28 V, VREF 0.795 V); tying FB to VIN selects an internal 12-V divider (VOUT_12V: 11.7/12.1/12.4 V, TJ=0..125C, p.5).
rectifier is diode (asynchronous, Eq. 3 p.13) even though the power diode is integrated on-die (no external diode needed); 850 mOhm on p.5 is the series isolation MOSFET, not a synchronous rectifier, so high_ohms is -.
ambient is -40..85 C from the EC header (p.5), while the p.21 addendum Op temp column prints -40 to 125 C (matching TJ in 6.3, p.4).
output_range is 3.3..28 V per 6.3 (p.4) and 6.5 (p.5); p.1 Simplified Schematic prints 4.5 V ~ 28 V.
enable uses enable_rise/enable_fall because 6.5 (p.5) puts VEN_H (1.2 V) under MAX and VEN_L (0.4 V) under MIN (forms.md enable rule).
softstart_time is 7 ms (p.1, p.8; p.9 splits it into ~2 ms pre-charge + ~5 ms switching). EC table tSTARTUP (p.5) is 2 min / 5 typ ms for VOUT rising from VIN to 12 V.
output_capacitor 0.22/1.0/10 uF is effective cap from 6.3 (p.4); Fig. 8-1 (p.11) uses 4.7 uF and p.14 recommends 0.47..10 uF. fSW is 850/1050/1250 kHz (p.5) vs 1.0 MHz text (p.1, p.8).
TI addendum (p.21, 16-Jul-2026) lists .A and G4 plating variants omitted per forms.md s.2. Package outline DBV0006A rev G (p.25-26) is dated 08/2024.
