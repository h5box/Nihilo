Title block shows Drawn 04.12.2017, Reviewed/Released 09.06.2020, and Rev 02 24.06.2020 (`date` uses Rev 02); callout triangles 1 and 2 on ambient temp, 20.6±0.5, 21.6±0.5, and current have no rev-text note.
Connector STOCKO MKF 13270-6-0-1010 has 10 positions (PIN 1–10); wiring diagram populates pins 1–8 (1=U GY, 2=V BN, 3=W YE, 4=GND BK, 5=H2 GN, 6=H1 BU, 7=H3 WH, 8=VHall RD), leaving 9–10 as NC.
Hall table gives VHall 3.3..18VDC (no pin operating row in brushless limits.csv) and 48 Impl. per Rev.; H1–H3 are listed as `output` because open-drain vs push-pull is not specified.
Current - No Load / Rated / Peak (<0.4 / 2.36 / 7.0 A) does not state rms, peak phase, or DC supply; tolerances on resistance (±10%), inductance (±20% at 1 kHz), and rated_speed (±10%) are noted instead of computed.
No. of Poles is 16, giving pole_pairs=8; Rated Power 50 W, no-load speed 6700 rpm (±10%), max temp rise 80 C (standstill), insulation class B / 100 Mohm / 500 VAC (1 min), humidity 85%, Fa 10 N max, Fr 28 N max (a1=10 mm).
slots, winding (star/delta), speed_constant (KV), cogging, and thermal (C/W) are not printed on the drawing and are left `-`.
diameter uses the mounting flange OD Ø43.2 0/-0.1 mm; rotor bell OD is Ø42.8 max. and the cable-exit tab reaches R25 (width 24 mm).
length (21.6±0.5 mm) runs from mounting face to rear, excluding the Ø16 0/-0.03 mm pilot boss (3.2±0.5 mm) and shaft (20.6±0.5 mm to tip); shaft is Ø4 -0.005/-0.01 mm.
case.csv fills only pads=10; body_across, body_along, and height are `-` because forms.md gives no axis mapping for brushless. Cable is 300±10 mm UL1430 AWG24; mounting 3x M3 depth 3 min. on Ø22 mm.
Timing diagram (`CW from shaft side`) labels Hall `H1`/`H2`/`H3` and sinusoidal Back EMF `U-V`/`V-W`/`W-U`, but leaves the 3 trapezoidal `Phase Voltage` traces unlabeled and omits any HI/LOW/X commutation table, so `step` is `-` (Back-EMF peaks align as 001=W-V, 101=U-V, 100=U-W, 110=V-W, 010=V-U, 011=W-U).
