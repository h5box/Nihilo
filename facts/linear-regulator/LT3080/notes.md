Source is Analog Devices LT3080 Rev. E (10/23) mirror on static.chipdip.ru; analog.com dropped HTTP/2 streams.
Floating regulator with no GND pin: all abs max (p.2) and EC (p.4) voltages are relative to VOUT, not GND; SET-OUT is clamped +/-0.3V (+/-10mA max, Note 7), and IN/VCONTROL abs max are -0.3V to 40V vs OUT.
LT3080E is 100% tested at 25C and guaranteed 0C..125C (-40C..125C assured by design/char/SPC); LT3080I is guaranteed -40C..125C (Note 2).
Note 9 allows IN and VCONTROL up to 36V, but for DFN/MSOP current limit may drop to zero if (VIN-VOUT) > 25V; EC line-reg uses 1V..25V (IN) and 2V..25V (VCONTROL); p.1 shows 1.2V..36V.
Uses 10uA current-source reference (ISET 9.80/10/10.20uA full temp; 9.90/10/10.10uA at 25C); reference_voltage records VOUT-VSET offset Vos for DFN (-2/2mV at 25C, -3.5/3.5mV full temp, no TYP printed).
Two dropout specs on p.4: dropout lists VCONTROL (first printed; limits 3-terminal mode: 1.2V typ @100mA, 1.35/1.6V @1.1A); VIN dropout is 100/200mV @100mA and 350/500mV @1.1A (dual supply).
quiescent_current records Minimum Load Current at 10V (Note 3: equals Iq; 1mA max at 25V for DFN); VCONTROL drive current is 4/6mA @100mA and 17/30mA @1.1A (about 1:60 of IOUT, Note 5).
line_regulation records delta VOS 0.003mV/V typ (delta ISET 0.1/0.5nA/V); load_regulation records delta VOS 0.6/1.3mV (delta ISET -0.1nA typ).
theta-ja uses 64C/W (p.2, first printed); p.14 Table 3 lists 60/62/65/68C/W for 2500/1000/225/100mm2 topside copper (2500mm2 backside and board, 1oz FR-4); EP is OUT and must be soldered.
Datasheet omits ESD HBM, thermal shutdown temperature (Note 10 only), reverse-current behavior, package watts, theta_jb, and standard packing quantities (only #TRMPBF 500-unit reel is mentioned on p.3).
