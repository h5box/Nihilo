Datasheet is Linear Technology 3652fd (Rev D, 12/12; acquired by Analog Devices), from Farnell (analog.com blocked per README; mouser.com returned HTML).
Order table (p2) gives -40C..125C for all parts; Note 2 (p4) names only LT3652EDD/IDD (omits EMSE/IMSE), E-grade guaranteed 0C..125C TJ and assured -40C..125C by design; #TRPBF reel count not printed.
charge_voltage is - because float voltage is resistor-programmable up to 14.4V from VFB(FLT) = 3.26/3.3/3.34V (p3; 3.282/3.3/3.318V at 25C).
slow_threshold is 70% (p10; VFB(PRE) = 2.3V typ, 70mV hyst on p3); end_current is 10% (p10; VSENSE(C/10) = 7.5/10/12.5mV on p3); again_threshold is 97.5% (p19; delta VRECHARGE = 82.5mV / 2.5% below float on p1, p3).
Pin 13 (EP) is named SGND on p8 and GND exposed pad on p2; BOOST operating range is 0V..8.5V above SW (p8, p12); BAT-SENSE abs max is -0.5V..0.5V (p2).
VSW(ON) = 350mV at ISW = 2A (p3), VIN - VBAT(FLT) min headroom is 0.75V (p4 Note 4); dropout is - because pass_ohms = 0.175ohm is printed (p8).
Thermal foldback reduces charge current near 125C TJ (p4 Note 7, p20), not thermal shutdown; no ESD-HBM or package watts rating printed.
output_capacitor = 10uF ceramic required (p13); add 100uF bulk if operating a system load with battery disconnected.
enable_fall not printed (nSHDN hysteresis 120mV on p3); lockout_fall not printed (VIN(UVLO) hysteresis 0.2V on p3).
