Shared datasheet covers SN65HVD230/231/232; read SN65HVD230 only (RθJA 76.8 C/W, RθJB 15.3 C/W, standby 370/600 uA; 231/232 differ).
SN65HVD230D (Obsolete, packing -) is included beside SN65HVD230DR (Active, reel 2500); .A and G4 plating suffixes omitted (p36).
Pin 5 Vref is typed analog (VCC/2 ±50 uA common-mode bias tap, not a supply rail); pin 8 printed R_S in pin table, written RS.
Abs max ±25 V transient pulse (CANH/CANL via 100 ohm, 15 us, 1% duty) omitted from absolute; no max TJ or IEC 61000-4-2 rating is printed (HBM ±16 kV CANH/CANL/GND, ±4 kV all pins).
operating CANH/CANL uses VI (-2.5..7.5 V separately), common_range uses VIC (-2..7 V); max CANH/CANL is 40 mA (smaller of -40/+48 mA); p6 8.3 lists "D, R" on VIH/VIL though R is an output.
dominant_h MAX is printed as VCC, left -; recessive 2.3 V is from VOL with Fig 18 (60 ohm); current_dominant 10/17 mA is specified No load (not 60 ohm, which adds ~VOD/60 ohm).
receiver_threshold records guaranteed window 500..900 mV (VIT- typ 650 mV, VIT+ typ 750 mV); bus_leakage uses VIH=7 V, VCC=0 V (100..350 uA; VIH=-2 V, VCC=0 V is -100..-20 uA).
delay_dominant/delay_recessive/loop_delay use high-speed V(Rs)=0 V row (Fig 21/23 confirm tPLH=dom on driver, tPLH=rec on receiver); D input_ohms 100 kohm is from Fig 27 (p18) while p1 shows current sources on D and RS (both pull up).
RS input_low 1.2 V comes from Table 2 (p23) and text (p20/p22); p4 comparison table misprints TA as "40°C to 85°C" (missing minus sign; p6/p36 give -40..85 C).
D0008A outline (p40, 4214825/C 02/2019) controlling units are inches; bracketed mm values copied verbatim (5.80-6.19, 4.81-5.00, 3.81-3.98).
