Source is Infineon TLE5501 datasheet Rev. 1.0 (2018-07-24) served by LCSC (C539967); no document reference number or reel quantity is printed (p17 says tape & reel only).
Pinout in pins.csv is Table 3 (p5) for de-coupled version TLE5501 E0002 (SP001621828), not E0001 (SP001621824, Table 2).
Absolute maximum VDD (-6.5..6.5 V, p8) is limited to 40 h over lifetime; signal pins have no abs max rating in Table 4 (p10 text notes short-to-GND/VDD/neighbor survival).
Thermal resistance RthJA (p9 Table 10) gives typ 300 K/W and max 350 K/W on JESD51-7 board; theta-ja uses typical 300 K/W.
Output is ratiometric passive TMR bridge (4..8 kOhm, p10): Aout,diff = 270/320/370 mV/V and Aout,se = 135/160/185 mV/V around VDD/2 (output_low/output_high left -).
Angle error (Table 12, p12, differential, B=25..80 mT): 0.8 deg (0h/25C), 1.0 deg (0h/temp), 1.2 deg (Grade 1, 125C), 1.5 deg (Grade 0, 150C); +0.2 deg for 20..25 or 80..100 mT.
Single-ended angle error (Table 13, p13) is 0.1 deg higher (up to 1.6 deg); hysteresis and noise are included in angle error (hysteresis alone is 0.4 deg max).
Extended magnetic field range is 20..130 mT (p9 Table 9). Power-on delay (startup_time) is 1 ms max for CL < 30 nF and 4 us max for CL < 100 pF (p11).
