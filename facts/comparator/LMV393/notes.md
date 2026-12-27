Datasheet covers LMV331/LMV393/LMV339 (SLCS136V, May 2025; addendum 5-Dec-2026); only LMV393IDR is listed in source.csv (other SOIC-8 LMV393 rows are .A/.B/G4 plating variants; LMV339IDR is SOIC-14).
p1 calls the output "Open-collector" while p9 Sec 6.3 says "open drain NPN"; mapped to open-drain.
No abs max rating for continuous output current (amps -), VOUT (absolute -), or power dissipation (watts -); short-to-ground is unlimited at TA<=25 C, VCC<=5.5 V (p4).
Sec 5.3 Recommended Operating Conditions (p4) lists VOUT max VCC+ + 0.3 V, so operating on 1OUT/2OUT is -,-.
max on 1OUT/2OUT is 4 mA from VSAT test current at VCC+=5V (p6); IO sinking min is 10 mA at VCC+=5V (p6) and 5 mA at VCC+=2.7V (p5), VO<=1.5V.
Tables cover VCC+=2.7V (p5, first printed) and VCC+=5V (p6). Per Rule 6d, common_high (-0.7V) and delay_falling/delay_rising come from 2.7V (p5); p5 VSAT (IO<=1.5mA, 25C) is 150mV typ with no max.
Per Rule 6c, output_low uses p6 VCC+=5V VSAT (IO<=4mA): 150mV typ (25C) and 700mV max (-40..125C; 25C max is 400mV). At VCC+=5V (p6): common_high is -0.8V, tPHL is 600ns (10mV OD) / 200ns (100mV OD), tPLH is 450ns (10mV) / 300ns (100mV).
supply_current uses 50uA typ (25 C, p5/p6) and 250uA max (-40..125 C at VCC+=5V, p6); 25 C max is 140uA (2.7V, p5) and 200uA (5V, p6).
CDM ESD is +/-1000 V (Sec 5.2, p4). Sec 5.4 (p4) omits RθJB and RθJC(bot) for LMV393 D. On D0008A (p34), (.041) [1.04] is lead projection to body; lead_length uses gauge-plane foot [0.41-1.27].
