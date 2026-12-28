DCK (SC70-6) has no ENABLE pin (ENABLE is only on DDF and YFD packages), so all enable_* items are -.
The 130 us settling time on p17 is for turning on via ENABLE, not power-up; Figure 6-17 shows start-up as a curve only.
INA186A1IDCKR (gain 25 V/V, BW 45 kHz) and INA186A2IDCKR (gain 50 V/V, BW 37 kHz) share all other specs.
Input differential rating (VIN+)-(VIN-) is -42 V to +42 V (p4); input current on any pin must be limited to 5 mA to exceed voltage limits.
Operating VCM is -0.2 V to +40 V in common_low/common_high; VREF operating range is GND to VS (VS end left - in limits.csv).
VZL (zero-current output at VSENSE=0 mV, VREF=0 V, RL=10 kohm) is 2 mV typ / 10 mV max above GND; swing_low records VSN (VSENSE=-10 mV).
PSRR is given in uV/V (-1 typ, +-10 max RTI, p5), so rejection is - with details after `;`; noise is 75 nV/sqrt(Hz) RTI.
Differential input impedance RDIFF is shown only as a curve in Fig. 8-3 (~2 Mohm A1, ~4.3 Mohm A2-A5 at 25 C); limit RSENSE to <=1 kohm.
Thermal table (p4) lists RthetaJC(top) = 132.7 C/W and RthetaJC(bot) = N/A for DCK; no wattage rating is printed.
Package Option Addendum (5-Mar-2026, pp32-33) marks INA186A4IDCKT and INA186A5IDCKT Obsolete with no reel qty; .A and G4 plating variants omitted.
