Datasheet is XySemi XB5353A REV0.4 (no document number or date printed), from LCSC (C80628).
Pin 1 (VT) is described as vendor test pin not used by application (p2), but tied to GND in Fig 1 (p1) and Fig 6 (p10); entered as ground.
Pins 4 and 5 are both VM (internal FET ends connecting battery pack negative to GND), entered as passive.
No continuous current limit (amps) or VDD operating range printed; IOV1 = 3A typ is overdischarge current detection trip (RSS(ON) tested at IVM = 1.0A).
charge_trip is VCHA (0.07/0.12/0.2V without sign, p3); charge_delay uses tCU = 130ms per p6 text and p4 table.
ESD = 2000V (p3) does not specify a test model (HBM/CDM/MM/IEC), so esd-hbm is left -; theta_jc = 130 C/W (p3) omitted from theta_jc_bottom (no exposed pad).
TSHD+ = 120 (p3) omits the unit symbol (C shown on TSHD- = 100 C on p4); RVMD = 320kohm and RVMS = 100kohm (p3) are on VM, not gate outputs.
p5 text mentions VDU and 1.5V/1.3V thresholds not listed in the p3 table; p4 block diagram shows Overdischarge current 2 Comp with no p3 spec.
SOT-23-5 drawing (p11) labels foot length as L1 (0.300..0.600mm) and body-to-tip lead extension as L (0.700 REF); no recommended land pattern shown.
