Order numbers: only TMUX1108PWR is listed; TMUX1108PWR.A is omitted (TI plating suffix .A), and TMUX1108RSVR / RSVR.A / RSVRG4.A are excluded (UQFN-16 RSV package, not in the list).
amps: Abs Max IS/ID(CONT) (p.4) prints the formula IDC +/- 10% referencing Rec Op IDC (p.4, NOM: 150/120/60/50 mA at Tj=25/85/125/130 C), so amps is - (not computed); Sec 8.2.2 (p.25, non-normative) still mentions 30 mA.
absolute on S1..S8, D (p.4): MIN is printed as -0.5V (not VSS-0.5V) and MAX as VDD+0.5V, even though dual-supply Rec Op allows VSS down to -2.75V; VDD-VSS abs max is -0.5V to 6V.
junction (p.4): Rec Op specifies TA (-40C..125C) only, though IDC/Ipeak rows go up to Tj=130C; junction uses Abs Max TJ max 150C.
off_leakage (p.5): follows first-printed rule (IS(OFF) at VDD=5V: 0.005nA typ 25C, 0.9nA max -40C..125C); common drain ID(OFF) is higher (0.01nA typ 25C, 5.5nA max -40C..125C).
on_ohms (p.8): dual-supply table (VDD=2.5V +/- 10%, VSS=-2.5V +/- 10%) uses vcc=2.25V..2.75V with vss noted after semicolon; values match Sec 6.5 (2.5ohm typ, 4.9ohm max).
charge (p.6): printed in pC (-1pC at VDD=5V, VS=1V); kept in pC with sign as printed (p.1 headline omits sign).
input_high / input_low (p.6-11): VIH MAX is 5.5V on single supplies (fail-safe logic) and 2.75V on dual +/-2.5V (p.8); VIL MIN is 0V. Sec 8.2.2 (p.25) suggests an external weak pull-down on EN if disabled power-up is wanted (no internal pull).
watts (p.4): Ptot is 500mW for TSSOP-16 (PW), derating linearly above TA=90C by 8.41mW/C.
