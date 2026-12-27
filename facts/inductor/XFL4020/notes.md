Source is Coilcraft Document 745-1..745-3 (Revised 03/10/26) from coilcraft.com; the table uses `_` packaging placeholders, so only the two listed MEC numbers are in source.csv.
limits.csv ambient is -40C..165C per forms.md ("with its own heating if two are printed"): p1 gives ambient -40C..+125C (40C rise Irms) and max part temp +165C (ambient + temp rise); source.csv holds -40C..125C.
Irms prints 20C and 40C rise columns; 40C rise is used (8.0A for 222, 5.0A for 472) to match the -40C..+125C ambient rating (20C rise: 6.0A and 3.6A).
Isat prints 10%, 20%, and 30% drop columns with no sheet preference; 10% drop (first printed) is used (3.1A for 222, 2.0A for 472); 20%/30% drop: 3.5A/3.7A (222) and 2.5A/2.7A (472).
volts is 20V (Operating voltage 20 V, footnote 7: capability varies by part and may be higher).
Test conditions (25C): inductance at 1 MHz, 0.1 Vrms, 0 Adc; DCR by micro-ohmmeter; SRF by Agilent/HP 4395A or equivalent.
Irms footnote 6 states it is for reference only (not absolute maximum) and depends on PCB layout and airflow.
Marking bar on p3 indicates terminal direction and start (short) lead; connect high dv/dt side there for lowest EMI.
Height 2.10 mm max footnote `*`: optional T/S terminations may be 0.13 mm taller before mounting; E is tin-silver over copper. Note p3 plot labels the lowest curve 0.13 uH vs 0.12 uH on p1.
