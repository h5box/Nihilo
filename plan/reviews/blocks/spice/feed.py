# numbers of the briefs that are only arithmetic
from math import *
print('current-both-ways: zero with common mode, 120 dB at least = 1 uV/V: 24 V %.0f uV, 60 V %.0f uV on top of 50 uV' % (24,60))
for r,tcr,amps in ((1e-3,250e-6,40),(2e-3,50e-6,20),(10e-3,50e-6,4)):
    p=amps*amps*r; dT=80
    print(f'  {r*1e3:.0f} mohm {amps} A: {p:.2f} W, {amps*r*1e3:.0f} mV; error at {dT} K above room: 1 % + 0.3 % + chip {50e-6*60*100:.1f} % + shunt {tcr*dT*100:.1f} % = {1.3+.3+tcr*dT*100:.1f} %')
print('  largest current: 40.96 mV / 1 mohm = 41 A, / 2 mohm = 20.5 A, / 10 mohm = 4.1 A')
print('  copper of 35 um: one square %.2f mohm; the tap one square away from the pad of 1 mohm reads %.0f %% too much' % (0.0172e-6/35e-6*1e3*1, 0.0172e-6/35e-6/1e-3*100))
print('load-cell: short of excite: 3.3 V %.2f W, 5 V %.2f W, 5.5 V %.2f W in 0.1 W' % (3.3**2/22,25/22,5.5**2/22))
print('  350 ohm at 5.5 V: %.1f mA, r_feed %.1f mW' % (5.5/372*1e3,(5.5/372)**2*22*1e3))
print('valve: 1.36 A at 0.57 ohm %.2f W (brief 1.1 W, 43 K at 41.1 K/W); at 125 C typical %.2f W, largest %.2f W' % (1.36**2*.57,1.36**2*.565*1.55,1.36**2*.68*1.55))
print('valve: largest and smallest limit with 47k 1 %%: %.2f to %.2f A; 100k %.2f to %.2f A' % (59/47.47,69/46.53,59/101,69/99))
print('rs485 end: 24 V on A while it talks, B held low with 250 mA: across 60 ohm %.0f V, each resistor %.2f W, half the time %.2f W' % (15,.125**2*120,.125**2*60))
print('rs485 end: chip then %.1f W in the low side' % (.25*(24-15)))
print('can end: 24 V on H while dominant: each of 62 ohm:', '%.2f W' % ((24-1)/ (62+62+45) ) )
print('rail: (125-50)/184/(5.25-3.3) = %.0f mA; at 5.5 V %.0f mA; into a short 5.25 V x 73 mA x 184 = %.0f K' % (75/184/1.95*1e3,75/184/2.2*1e3,5.25*.073*184))
