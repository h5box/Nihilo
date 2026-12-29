# SN74HC08 notes

- Temperature inconsistency in SCLS081J (Rev. J, Feb 2025): p.1 Features still says -40°C to +85°C and the Package Option Addendum (p.16) lists SN74HC08DR/D/DT as -40 to 85°C (while SN74HC08DR.A, DRG4, DRG4.A are -40 to 125°C, omitted per forms.md §2 plating-suffix rule). Rev. J Revision History (p.14) says SN74HC08 operating temperature was updated to 125°C; §5.3 (p.4) gives -55°C to 125°C, so limits.csv ambient uses -55C..125C and electrical/switching limits use the widest (-55°C to 125°C) column.
- Key -40°C to 85°C limits omitted in values.csv in favor of -55°C to 125°C: VOL max 0.33V (vs 0.4V) at 4.5V/4mA and 6V/5.2mA; VOH min 3.84V/5.34V (vs 3.7V/5.2V); tpd max 125/25/24ns (vs 150/30/25ns); ICC max 20uA (vs 40uA; 2uA at 25°C).
- §5.1 Absolute Maximum Ratings (p.4) omits VI and VO voltage limits; it lists IIK ±20mA (VI<0 or VI>VCC), IOK ±20mA (VO<0 only; Fig. 7-1 on p.10 shows both positive and negative clamp diodes), IO ±25mA continuous, and ±50mA through VCC/GND.
- Output `max` uses 5.2mA (largest test current at highest supply 6V in §5.5, p.5) since §5.3 lists no IOH/IOL.
- §5.2 ESD CDM is ±1000V (p.4). §5.4 gives RθJC(top)=89°C/W and ψJB=89.1°C/W; RθJC(bot) is N/A (p.5).
- §5.9 Operating Characteristics gives Cpd=20pF typ per gate (p.7); §5.7 transition time tt at 2/4.5/6V is 38/8/6ns typ (p.6).
- D0014A SOIC-14 outline (p.22) and land pattern (p.23) are embedded; SN74HC08D and SN74HC08DT are marked Obsolete with no carrier qty (p.16).
