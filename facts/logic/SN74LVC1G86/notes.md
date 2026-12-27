SCES222R (August 2026) bundles the Package Option Addendum (9-Mar-2026), Package Materials Information (15-Jul-2026), and DBV0005A drawing rev K (08/2024). Rev R raised DBV RθJA from 206 C/W to 357.1 C/W and tpd max at VCC=2.5V (CL=15pF) from 4.5ns to 4.9ns (p. 13).
Omitted DBV plating variants (.A, .B, E4, G4, G4.B) per forms.md and omitted other packages (DCK, DRL, YZP; YZP is rated -40C..85C).
limits.csv max for Y is 24mA from recommended IOH/IOL at VCC=3V (p. 4-5). At 4.5V recommended drive is 32mA (p. 10 warns <=32mA/output, <=50mA total); abs max IO is +-50mA, and VCC/GND current is +-100mA (p. 4).
Abs max VO is -0.5V to 6.5V in high-Z/power-off state and -0.5V to VCC+0.5V when high/low (p. 4); recorded as absolute -0.5V..6.5V plus over-supply 0.5V from VCC.
Other ratings not in limits.csv: IIK=-50mA (VI<0), IOK=-50mA (VO<0), Tstg=-65C..150C, ESD CDM 1000V (p. 4); data-retention VCC min 1.5V (p. 4); input edge rate max 20ns/V (1.8/2.5V), 10ns/V (3.3V), 5ns/V (5V) (p. 5).
supply_current (ICC) is 15uA max over -40C..125C (widest range, p. 5); the -40C..85C row (and p. 1 headline) is 10uA max.
delay uses Table 5.6 (CL=15pF, first table), which is specified only for -40C..85C; Table 5.7 (CL=30pF or 50pF, p. 6) covers -40C..125C with max 12ns/7ns/6ns/5ns at 1.8V/2.5V/3.3V/5V.
Page 1 Package Information lists 2.90mm x 1.60mm (body dimensions, though footnote 2 says includes pins where applicable); DBV0005A drawing (p. 21) shows 2.6..3.0mm across leads and 1.45..1.75mm x 2.75..3.05mm body.
