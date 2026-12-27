Chinese datasheet V1.9 (2022.10) from LCSC (C879552), logo shows "MagnTek | Now Part of NOVOSENSE"; no document number is printed.
Document also covers dual-die TSSOP-16 MT6501GT-ADD (p.4, p.21), excluded from source.csv as another case.
MT6501CT-ADD packing on p.3 lists both tube (100 pcs/tube) and tape & reel (3000 pcs/reel) without separate order suffixes.
OUT (pin 5) is analog voltage by default (mode 0, p.9) or programmable 12-bit open-drain PWM (mode 1) and OWI; p.16 notes an internal ~20 kohm pull-up on OUT.
SDAT/T2 (pin 6) is described as digital I/O on p.3, but p.14 specifies it defaults to NMOS open-drain (needs external pull-up); GPIO_VOL/VOH on p.6 are rated push-pull at Iout=5 mA, while PWM_VOL is at 10 mA.
Absolute max output current is -30..30 mA (p.5), recommended analog output current is -15..15 mA (p.6), and short-circuit protection is 25 mA max (p.6).
Startup transient peak supply current IDD_PU reaches 60 mA max for SOP-8 (p.6); recommended power supply must support this peak.
output_low/output_high use VSAT_LO (2% typ, 4% max, RL>=1 kohm) and VSAT_HI (95% min, 97% typ, RL>=5 kohm) on p.6; programmable clamps are CLAMP_LO>=2% and CLAMP_HIGH<=98% VDD.
INL_TD is +/-0.5 deg and DAC_NOI is 0.03% VDD rms max (p.7); ANG_NOI excludes DAC noise.
Sensing center offset on SOP-8 (p.3, p.20) is X=1.97..2.27 mm, Y=1.34..1.70 mm from pin-1 corner; Z (die_depth)=0.42..0.62 mm from package top face. No land pattern drawing is included.
