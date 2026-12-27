Ordering addendum (p17, 9-Jan-2026) lists TPS3710DDCR (reel 3000) and TPS3710DDCT (reel 250) in SOT-23-THIN (DDC); .A and G4 plating/suffix variants and WSON (DSE) variants are excluded per forms.md section 2.
max on OUT is 5 mA from the VOL test current at the highest listed VDD (5 V, p5); absolute maximum OUT sink current is 40 mA (p4).
output_low takes the first VOL line (VDD=1.3V, isink=0.4mA, max 250 mV, p5) even though recommended VDD starts at 1.8 V; the 1.8V/3mA and 5V/5mA lines also specify max 250 mV.
delay (29 us) and glitch (18 us) are comparator propagation delays tpd(LH) and tpd(HL) NOM from p6 (VDD=5V, 10mV overdrive, RP=10k); there is no fixed reset timeout or CT delay pin. Startup delay td(start) is 150 us NOM after VDD > 1.8 V.
valid_from is V(POR) max 0.8 V (p5); UVLO falling is 1.3 V min to 1.7 V max (OUT is driven low when V(POR) < VDD < UVLO).
No logic input pins exist (SENSE is an analog comparator pin), so all inputs block items are -.
Thermal table (p4) gives Rtheta-JC(top) = 50.5 C/W and Rtheta-JC(bot) = N/A, so theta_jc_bottom is -. No watts rating is printed.
p13 Figure 7-4 labels R1 as 2.21m (likely a capitalization typo for 2.21M ohm alongside R2 = 83.5k for 10.99 V UV threshold).
p22 land pattern drawing notes "EXPLOSED METAL SHOWN" (typo for exposed).
