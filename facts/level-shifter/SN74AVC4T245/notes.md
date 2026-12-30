Edition SCES576I (February 2025). Title on p1 reads "Dual-Bit Bus Transceiver" although Description (p1) and Table 4-1 (p5) specify 4 bits (two 2-bit sections).
Pins 14 and 15 are printed "2 OE" and "1 OE" with the overbar only over OE (Fig 4-1 p4, Table 4-1 p5), written 2nOE and 1nOE per forms.md.
Table 5.1 (p6) rates A/B outputs to -0.5V..4.6V when Hi-Z or powered off, and -0.5V..VCCA/B+0.5V when driving (with note 3 allowing up to 4.6V if IO rating observed); modeled as absolute 4.6V plus over-supply 0.5V from VCCA/VCCB.
Table 5.3 (p7) gives VI = 0..3.6V for all inputs (applied to 1DIR, 2DIR, 1nOE, 2nOE, and A/B I/Os) and VOH/VOL drive currents IOH=-12mA/IOL=12mA at 3V..3.6V.
Table 5.3 prints VIH/VIL for Data inputs and DIR (referenced to VCCA); p1 states all control inputs (1DIR, 2DIR, 1OE, 2OE) are referenced to VCCA, so control thresholds cover all four. Footnotes (4)/(5) give 0.7x/0.3x for unlisted VCCI values.
supply_order is any: p1 and Section 7.3.1 (p16) state both VCCA and VCCB independently accept any voltage in 1.2V..3.6V with VCC isolation when either is GND; Table 5.5 (p9) and Table 5.11 (p12) test both VCCA>VCCB and either rail at 0V.
input_current uses II for control inputs (±0.025 uA typ at 25C, ±1 uA max over temp, p9) and IOZ for A/B ports (±0.5 uA typ at 25C, ±5 uA max over temp, p9); Ioff is also ±0.1 uA typ / ±5 uA max (p9).
Table 5.5 prints ICCA=-2 uA (VCCA=0V) and ICCB=-2 uA (VCCB=0V) during partial power-down; normal quiescent rows (both 1.2V..3.6V) give 8 uA max each.
data_rate is 380 Mbit/s max (1.8V to 3.3V translation, p1/p16/p17). delay uses Table 5.11 (p12) A to B at VCCA=VCCB=3.3V±0.3V (tPLH and tPHL both 0.1..2.9 ns).
Table 5.5 prints output_high at 100 uA as VCCO - 0.2 V (entered as -0.2 with ; below vcc). No Tj max is listed in Table 5.1 or 5.3.
