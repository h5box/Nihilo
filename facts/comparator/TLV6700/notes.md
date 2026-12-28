PDF SNVSAV2B (Rev. B, Nov 2019, 42 pages) bundles two addenda (Dec 2020 on p.21-31 and Nov 2025 on p.32-41); newer Nov 2025 addendum (p.32) and DDC0006A rev E (4214841/E 08/2024, p.36-37) are used.
TLV6700DDCT (reel 250, SOT-23-6) added per forms.md s.2; .A plating variants excluded; TLV6700DSER (WSON-6) omitted (different case).
No separate offset voltage spec is printed; internal 400mV reference / positive-going threshold VIT+ (p.5) is 398/400/402.5mV at 25C and 396..404mV over -40C..125C (recorded in reference using rule 1.6c). Note p.1 states "0.5% Max at 25C" whereas 402.5/400 is +0.625%.
VIT- is 391.6/394.5/397.5mV at 25C and 387..400mV over -40C..125C. ESD CDM (Table 7.2) is +-1000V.
bias_current uses INA+ first row (-25/1/25 nA at VI=6.5V, recorded unsigned per rule 1.9); INB- at VI=0.1V is -15/1/15 nA.
common_high is - because VI operating range (0..6.5V, Table 7.3) is fixed and independent of VDD (1.8..18V).
Table 7.6 footnote (1) and Figure 1 define tPHL (18us) and tPLH (29us) by INPUT transition: for non-inverting OUTA, falling=18us and rising=29us; for inverting OUTB they are reversed.
limits.csv max for OUTA/OUTB uses 5mA (highest-VDD VOL row, VDD=5V, p.5); values.csv output_low uses first VOL row (VDD=1.3V, IO=0.4mA, 250mV max). VOL at VDD=1.8V, IO=3mA is also 250mV max.
supply_current uses first ("no load") row: VDD=1.8V 5.5uA typ / 11uA max (at VDD=5/12/18V: 6/6/7uA typ, 13uA max). UVLO falling is 1.3..1.7V (p.5).
Note p.37 land pattern graphic contains a typo "EXPLOSED METAL SHOWN" (exposed pad does not exist on DDC).
