Source is Murata's 1-page DFE201612E series sheet (Farnell 2339714.pdf; Word metadata author TOKO, created 2016-06-06, no doc number/rev/date printed).
2339714.pdf covers all 8 parts (both listed numbers) and includes the recommended land pattern; it omits rated voltage and does not state whether -40..+125C includes self-heating.
For reference only (not entered in CSVs), Murata's per-part Product Search Data Sheets (Farnell 4520406.pdf for 2R2M, RS 0900766b815e9252.pdf for 1R0M) list 20V DC abs max voltage and state self-temperature rise is included in -40..125C.
2339714.pdf prints Max. (Typ.) for both currents; per forms.md ("typical before most"), limits.csv holds the Typ. values (2.1A/2.7A for 2R2M, 3.4A/4.4A for 1R0M).
Guaranteed Max. allowable currents (also the sole ratings on the per-part sheets) are 1.8A Itemp / 2.4A Isat (2R2M) and 2.9A Itemp / 4.0A Isat (1R0M), at 20C reference ambient.
Test conditions: inductance measured at 1 MHz (LCR meter 4284A); DCR at 20C reference ambient (34420A/3541).
lead_width is - because only body width 1.6±0.2 mm and terminal length 0.5±0.3 mm are dimensioned; electrodes wrap the full body width.
land_length is - because the recommended pattern prints only outer span (2.0 mm), inner gap (0.9 mm), and pad width (1.6 mm).
resonance (SRF) is not printed in a table or text and is left - (not read from curves).
