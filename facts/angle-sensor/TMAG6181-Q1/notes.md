TMAG6181EDGKRQ1.B on p38 is omitted per forms.md section 2 (.B plating/option suffix; same VSSOP-8, 2500 reel, -40C to 150C).
TURNS (pad 5) is I/O open-drain (Table 4-1, p3); max uses its VOL test current 2mA (p6) as Table 5.3 gives no IO limit (AMR IOUT is -10..10mA, p4). amps uses IL (-1..1mA, p4) on SIN/COS outputs.
linearity takes the first Table 5.6 row per Rule 6d: ANGERR_DYN_SE at 3.3V (0.1 typ, 0.35 max deg, p7); Table 5.6 lists 12 rows (SE/DE, 3.3V/5V, DYN/RTCAL/NOCAL up to 1.52 deg max).
output_low and output_high are - because Table 5.5 (p5) lists peak-to-peak Vout (57-67.5% VCC at 3.3V, 55-65% VCC at 5.5V) and VCM (48-52% VCC) rather than separate levels; diagnostic bands are <10% and >90% VCC (p13).
field min 20mT is from Table 5.3 (p4); max 1000mT (1T) appears only on p1 (Features/Description), not in Table 5.3.
resolution is - (analog sine/cosine; turns counter is 11-bit with 90 deg resolution, p22). update is - (continuous analog AMR, BW_3dB_amr=100kHz, tPD_HALL=10us p7, fPWM=2.5kHz p6).
nSLEEP internal 500kohm pulldown is stated in Section 6.4.1.4 (p28), not in Table 5.5. No input leakage current, watts, gap, theta_jc_bottom, or thermal shutdown are specified.
Decoupling cap mismatch: p1, p10, and Fig 7-9 (p36) specify 0.1uF (min), whereas Section 7.3 text (p36) recommends at least 0.01uF.
On p41 (DGK0008A), TYP is printed beside 5.05 / 4.75 for overall span; entered as least=4.75, most=5.05 mm (matches MO-187 VSSOP-8 and 4.90mm nominal on p1).
