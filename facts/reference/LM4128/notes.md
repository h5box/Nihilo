Official TI datasheet SNVS475E (Nov 2006, rev Apr 2013); Package Option Addendum dated 1-Nov-2025 (pp. 17-23); DBV0005A drawing 4214839/K 08/2024 (pp. 32-33).
source.csv lists all 95 active DBV-5 /NOPB orderable numbers (omitting .A/.B lead-finish variants per forms.md 2); LM4128DMFX-2.5/NOPB is absent on p.22, and LM4128DMF-2.5/NOPB prints 1000 | LARGE T&R (p.21).
Q1 orderable numbers (LM4128AQ1..DQ1) are AEC-Q100 Grade 1 qualified (automotive flow); differs omits qualification since the reference family has no such item.
absolute for VREF is -: p.2 prints -0.3 to 6V specifically for "Maximum Voltage on any input" (VIN, EN).
operating VIN low end (VREF + 400 mV) and EN high end (VIN) depend on another voltage, so written - per forms.md 4; p.12 warns the part will not operate correctly for VEN > VIN.
output_capacitor has no minimum required (-, stable without Cout per p.1/p.12) and max 10 uF; startup_time 33.2 us is for 1 uF load (78.8 us for 10 uF, up to 10 ms under brownout/-40C, p.12).
enable_high/enable_low are printed as 65 %V/35 %V (0.65/0.35 xVCC); enable_current (2 uA) is the internal pull-up current source IPULL_UP (p.12).
ambient (-40C..125C) comes from the Op temp column of the order-number table on pp. 17-23.
differs adds drift=100ppm/C for Grades C and D (47 rows; A and B grades are 75ppm/C max per pp. 3-8 EC tables).
