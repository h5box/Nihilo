Datasheet SLLSFS8A covers both TCAN3413 (pin 5 VIO) and TCAN3414 (pin 5 SHDN). Only TCAN3413DR and TCAN3414DR share SOIC-8 (D); .A variants, DDF (SOT-23-THIN), and DRB (VSON) are omitted per rules.
IEC 61000-4-2 ESD on CANH/CANL (p4, sec 5.3) lists ±10000 V without specifying contact vs air. HBM (p4, sec 5.2) is ±4000 V for all pins and ±10000 V for CANH/CANL to GND; esd-hbm records the lowest (4000 V).
Recommended RXD output current (p4, sec 5.4) is ±1.5 mA specifically for TCAN3413 (vs ±2 mA for TCAN3414); abs max IO(RXD) is ±8 mA. Section 5.7 gives typical PD (50/60 mW), not a max power rating.
VDIFF abs max is ±58 V (recorded as over-supply CANH=58V counted from CANL, symmetric negative -58 V omitted per form rule).
EMC-certified CAN/CAN FD rate is up to 5 Mbps; up to 8 Mbps in simpler networks (p1, p16; tBIT(TXD)=125 ns characterized on p10).
VO(DOM) CANH MAX is printed as VCC (omitted per rule 5). VOD(DOM) is 1.5..3 V for 50..65 ohm (1.4..3 V for 45..70 ohm).
Propagation/loop delays listed are for VCC=VIO=3..3.6 V (first row); slower at VIO=2.25..2.75 V and 1.71..1.89 V (p8-p10). tPROP(LOOP2) dom-to-rec is 120/180 ns at 3..3.6 V.
Standby ICC max is 2 uA (<=85C), 3 uA (<=125C), 4 uA (<=150C); typical values in sec 5.6-5.9 are at 27C ambient. UVCC rising is 2.75 typ / 2.9 max V; UVIO is 1.4/1.5 V falling, 1.6/1.65 V rising.
TXD/STB logic levels are 0.7/0.3 x VIO (written xVCC); internal pull-ups have no ohm value printed. TXD IIL is -200..-20 uA (typ -100 uA), IIH -2.5..1 uA; STB IIL -20..-2 uA, IIH -2..2 uA.
D0008A (p42-43) controlling dimensions are inches; millimeters are in brackets. RthetaJC(bot) is N/A for SOIC-8 (no thermal pad). Package Option Addendum date: 5-Dec-2026.
