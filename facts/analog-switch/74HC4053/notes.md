# 74HC4053 notes

- Sourced Nexperia Rev. 12 (9 Feb 2023) from download.mikroe.com mirror (nexperia.com skipped per README). Ordering table (p.2) lists 74HC4053D (SO16/SOT109-1) and 74HC4053PW (TSSOP16/SOT403-1) without packing suffixes (,653 / ,118) or quantities. All values are for 74HC4053 only (not 74HCT4053).
- Table 4 (p.6) gives VCC -0.5V..11.0V, ISW ±25mA, IEE ±20mA, ICC 50mA, IGND -50mA, P=100mW/switch, and Ptot=500mW for both SOT109-1 (derates 12.4mW/K above 110°C) and SOT403-1 (derates 8.5mW/K above 91°C). It gives clamp currents IIK/ISK ±20mA at <-0.5V or >VCC+0.5V rather than separate pin voltage limit rows.
- Table 5 (p.6) specifies VCC-GND = 2.0..10.0V, VCC-VEE = 2.0..10.0V, VI = GND..VCC, and VSW = VEE..VCC (so signal_low/signal_high are 0V relative to VEE/VCC).
- Table 6 RON(peak) (p.7-8): 25°C typ values on p.7, widest -40..125°C max on p.8 (-40..85°C max are 225/200/165Ω); 2.0V/0V is omitted by Nexperia as extremely non-linear. ΔRON between channels (not flatness) is 9/8/6Ω typ at 4.5/0, 6.0/0, 4.5/-4.5V (p.7).
- Table 7 Csw (p.10) gives 5pF typ (nYn) and 8pF typ (nZ) without specifying ON vs OFF state, so off_capacitance/on_capacitance are `-`; digital CI = 3.5pF typ (p.9). Table 12 (p.18) gives f(-3dB) = 160MHz typ at ±2.25V (first row) and 170MHz typ at ±4.5V; isolation -50dB and crosstalk -60dB at 1MHz.
- Table 9 (p.13-14): ton/toff at highest total supply (VCC=4.5V, VEE=-4.5V) are identical for nE and Sn (typ 15/15ns on p.13, max 47/44ns at -40..125°C on p.14). At VCC=6.0V/VEE=0V, -40..125°C max are 56/54ns. Break-before-make is listed as typical built-in with no numeric time.
- ESD (p.1): HBM exceeds 2000V, MM exceeds 200V, CDM exceeds 1000V. No recommended solder land patterns are included in this datasheet (SOT109-1 p.21, SOT403-1 p.22).
