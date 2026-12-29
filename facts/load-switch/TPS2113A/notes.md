SBVS045C covers TPS2112A (0.75 A, 120 mohm) and TPS2113A (1.25 A TSSOP-8, 2 A VSON-8, 84 mohm). Package Option Addendum (8-Jan-2026) omits .A/.B/G4 variants per rules.
MISPRINT on p2 Dissipation Ratings for SON-8 (DRB): prints "2.50 mW" (25C) and "1.38 mW" (70C) next to "1.0 W" (85C) and 25.0 mW/C derating; copied as printed (2.50mW) per Rule 11, clearly intended as 2.50 W / 1.38 W.
TPS2113APWR abs max IO is 1.5 A (rec op 1.25 A); TPS2113ADRBR abs max IO is 2.5 A at TJ<=105C (rec op 2 A at TJ<=105C). Operating junction temp range is -40..125C (p3); ambient is -40..85C (p2, p19).
IN1/IN2 operating uses the first printed row (1.5..5.5 V when the other supply is >=2.8 V, p3, Rule 1.6d); standalone (other supply <2.8 V) requires 2.8..5.5 V.
STAT max uses test current 2 mA from VOL spec (p4) per forms.md rule; abs max IO(STAT) is 5 mA (p2). STAT deglitch (150 us) is falling edge only.
Internal VDD UVLO (higher of IN1/IN2) is listed under lockout (2.4/2.53V fall, 2.58/2.8V rise, 30/50/75mV hyst). Per-pin IN1/IN2 UVLO is 1.15/1.25V fall, 1.30/1.35V rise, 30/57/65mV hyst.
nEN has an internal 1 uA pull-up (Table 1, p7); input current is 1 uA max sink (high) and 0.5/1.4/5 uA source (low). No pull-up ohm value printed.
Reverse leakage (OUT=5.5V, INx=0V, EN=high, 25C) is 0.3/5 uA. Switching table head (p5) states VI(IN1)=VI(IN2)=5.5 V, while test conditions list 5 V; condition written vin=5V.
No RthetaJA/RthetaJB/RthetaJC or discharge resistance printed. Abs max junction temp is "Internally Limited". Thermal shutdown 135C / recovery 125C printed in MIN column (p5).
DRB0008B (p28) exposed thermal pad is 1.65±0.05 x 2.4±0.05 mm (EP tied to GND on VSON-8 only; 9 pads total). PW0008A (p24) has 8 pads, no thermal pad.
