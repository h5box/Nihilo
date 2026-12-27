Neither 8-pin SOIC variant (MIC4605-1YM-TR, MIC4605-2YM-TR) has an EN pin; EN is only on the 10-pin TDFN (p. 2, 9, 14).
Abs max (p. 3) and Table 1-1 TTL input rows (p. 3) list LI, HI, EN and omit PWM; PWM ratings/thresholds are read from those rows since Fig. 5-1 (p. 13) and §6.3 (p. 14) show PWM shares the TTL input stage.
Abs max HO low is VHS-0.3 V and VHB-VHS low is -0.3 V (p. 3); over-supply only holds the high side, and HO absolute is `-,-` as both ends reference HS/HB.
Operating VDD prints [Decreasing VDD] +5.25 V to +16 V first and [Increasing VDD] +5.5 V to +16 V second (p. 3); p. 1 headline gives 5.5 V to 16 V. HS transient <5 us is -2 V to +90 V; HS slew rate 50 V/ns; bootstrap diode avg current 100 mA (p. 3).
Table 1-1 (p. 3) header sets VDD=VHB=12 V while §6.3 (p. 14) says TTL thresholds are independent of VDD, so inputs use vcc=-; VHYS is 0.1 V typ (p. 3).
Dead time is adaptive with no fixed spec (tSWTO 100/250/500 ns, Fig. 7-3 shows <20 ns); MIC4605-2 has no single PWM-to-HO delay_on (tLOOFF and tHOON are each 35 typ / 75 max ns, p. 5).
p. 14 calls MIC4605 noninverting, but Table 7-1 (p. 16) shows MIC4605-2 drives LO=1 when PWM=0, so inverted is `low` for -2YM-TR and `none` for -1YM-TR.
p. 1 headline quiescent current is 135 uA (IDD 100 uA + IHB 35 uA); Table 1-1 (p. 3) governs supply_current (100/250 uA) and boot_current (35/75 uA), and IDD row omits PWM=0 V.
Peak source/sink current rows (p. 4) print VLO=VHO=12 V for source and 0 V for sink (possible label swap); pullup/pulldown ohms omitted (VOH 0.5/1.0 V, VOL 0.3/0.6 V at 50 mA). Rising UVLO thresholds appear only in Fig. 2-11 (~4.6 V, p. 7).
p. 31 lists Y=-40 C to +125 C without calling it ambient (p. 1, 5 give junction -40 C to +125 C; storage -60 C to +150 C, no abs-max TJ max). p. 31 omits MIC4605-2YM-TR (formed by key) and MIC4605-2YM (p. 2 heading only). Drawing p. 27 prints `0.1.94` in inches for body length (`[4.93]` mm clean) and `1.63 +0.10/-0.254` mm height.
