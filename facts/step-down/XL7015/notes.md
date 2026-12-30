limits.csv amps: p.1 rates 0.8A maximum output current (recommended max 0.6A at 5V/48V, 0.4A at 15V/48V; Figs. 5-7 show derating curves).
limits.csv watts / esd-hbm: p.4 prints Power Dissipation as "Internally limited" and ESD (HBM) as ">3000 V"; no ambient temperature range is printed (only operating TJ -40C..125C and max TJ -40C..150C).
values.csv high_ohms: p.3 block diagram shows a 150mOhm current-sense resistor (not switch RDS(on)); Table 2 (p.5) gives VCE=0.87V typ at VFB=0V, Iout=0.5A.
values.csv light_load: p.1 specifies "150KHz fixed frequency PWM" and "fixed-frequency oscillator"; no pulse-skipping/PFM mode is described.
values.csv overload: p.1 says output short protection reduces switching frequency from 150KHz to 45KHz (frequency foldback; word "foldback" itself is not printed); Table 2 (p.5) also gives switch current limit IL=1A typ at VFB=0V.
values.csv enable_rise / enable_fall: p.5 prints EN thresholds only in the Typ column (High/OFF 1.6V, Low/ON 0.8V), so placed in enable_rise/enable_fall per forms.md; floating defaults low (ON, p.2).
values.csv inductor / output_capacitor: taken from first circuit with values, Figure 4 (p.3, VOUT=15V/0~0.4A); CFF=33nF is a feedforward cap across R2.
case.csv: TO252-5L overall span and tab_length are not printed separately (only C=6.80..7.30 and D=2.40..3.20); S (0.50..0.80) is the wider shoulder width, G (0.40..0.63) is the lead foot width.
