Only the 5 SO8 (SOT96-1) orderables are listed in source.csv (4 HVSON8 SOT782-1 variants omitted); packing is not stated. TJA1057BT/CT have shorter loop delay (195 ns max vs 230 ns).
No ambient temperature range (Tamb) is printed; all specs use virtual junction temperature Tvj -40..150 C.
Table 5 (p. 8) V(CANH-CANL) is -27..+27 V (entered as over-supply on CANH from CANL). Other pins have max VIO+0.3 V (VCC+0.3 V on non-VIO variants), capped at 7 V.
ESD (p. 8): esd-bus is +-8 kV IEC 61000-4-2 (also SAE J2962-2 +-8 kV contact / +-15 kV air); esd-hbm takes lowest +-4 kV (bus pins +-8 kV); MM +-200 V; CDM +-750 V corner / +-500 V other.
max for RXD uses least magnitude of IOL (1..12 mA) and IOH (-9..-1 mA) at 0.4 V drop (p. 10). No watts rating is printed; Rth(j-a) is 94 K/W typical on JEDEC 2S2P (p. 9).
recessive typical is 0.5*VCC (left - as formula, p. 10). dominant_difference uses RL=50..65 ohm (45..70 ohm is 1.4..3.3 V; 2240 ohm is 1.5..5 V).
loop_delay uses td(TXDL-RXDL) full VCC 4.5..5.5 V (50..230 ns; VCC 4.75..5.25 V is 50..210 ns; B/C variants 50..195 ns, p. 12).
Vuvd(VIO) for TJA1057GT/3 is 2.1..2.8 V (p. 9). Input currents (magnitudes, p. 10): S uses IIL 1..15 uA (IIH -1..1 uA); TXD uses IIL 30..260 uA (IIH -5..5 uA). Table 7 p. 11 has typo "-12 V v VCANH".
Datasheet has no land pattern drawing for SOT96-1 (all land_* left -); page 16 gives body and lead dimensions only.
