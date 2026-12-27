Analog Devices/LTC LT3045 Rev. B (10/19, p31) fetched from ChipDip mirror (analog.com blocked); no document number printed.
source.csv lists all 14 DD (DFN-10) and MSE (MSOP-12) orders (p2); packing qty not printed; #TRMPBF 500-unit reel footnote omitted.
operating IN is 2V..20V (p3 table, beats 1.8V..20V on p1); ambient uses Order Info -40C..125C (p2); no esd-hbm or watts rating printed.
AMR differentials (p2): IN-to-OUT, IN-to-OUTS, IN-to-EN/UV ±22V; OUT-to-OUTS ±1.2V; SET/OUTS current ±20mA (clamped via 25Ω resistors, p4 Note 7).
Current-reference LDO (ISET=100µA at SET, VOS=VOUT-VSET=±1/±2mV): adjust_current takes ISET; output_voltage/output_tolerance/reference_voltage are -.
line_regulation and load_regulation use ΔVOS rows (p3); ΔISET rows are ±2 nA/V max (line) and 3 nA typ (load).
dropout Note 5 (p4) says DFN max dropout at high current is not production-guaranteed due to Kelvin-sense limits; table values are listed for all.
current_limit uses VIN=2V (570/710/850mA); short_current uses VIN=20V foldback (230/330/430mA); ILIM programmable scale is 150 mA·kΩ (p4).
quiescent_current/loaded_current use GND Pin Current (excludes SET/ILIM per Note 6); shutdown_current uses E-grade max 10µA (1µA max at 25C).
enable_open is - (p12: do not float EN/UV); enable_fall is - (hysteresis 130mV typ, p3); enable_current at VEN/UV=20V, VIN=0V is 8/15µA; junction_most is 150C (E-grade continuous max 125C).
