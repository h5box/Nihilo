# PRTR5V0U2X
- Genuine Nexperia datasheet `PRTR5V0U2X v.4` (1 April 2023), downloaded via LCSC `C12333`. Table 3 (p. 2) prints base type `PRTR5V0U2X` in `SOT143B` without packing code `,215`.
- Double rail-to-rail ESD protection diode with an extra internal ESD diode between `GND` (1) and `VCC` (4) so protection works even without supply. Pins printed `I/O 1`, `I/O 2` on p. 2.
- Ambient operating range `Tamb`: `-40..85 C`; storage `-55..125 C`; ESD IEC 61000-4-2 contact `±8 kV` (p. 3). No `Tj`, `Pd`, `RθJA`, `HBM`, or `pulse_power` printed.
- Reverse leakage `IR` (100 nA max, <1 nA typ) is measured at `VR = 3 V` (not at `VRWM = 5.5 V`), pins 2, 3, and 4 to `GND` (p. 4).
- `VBR` (6..9 V) is measured from pin 4 (`VCC`) to `GND` with no test current printed; `VF` (0.7 V typ) has no test current printed (p. 4).
- Extra capacitances (p. 4, `f=1 MHz`, `Tamb=25 C`): `C(I/O-I/O)` 0.6 pF typ at 0 V; `Csup` (pin 4 to `GND`) 16 pF typ at 0 V.
- `SOT143B` is asymmetric (pin 1 wide lead `b1 = 0.78..0.88 mm`, `e1 = 1.7 mm` between pins 1 and 2; pins 2–4 `bp = 0.38..0.48 mm`, `e = 1.9 mm` between pins 3 and 4, p. 7). Land pattern uses `lands.csv` from reflow footprint Fig. 7 (p. 8; wave footprint also in Fig. 8).
- Note: LCSC `C41409257` (`PRTR5V0U2X,215-ES`) is an ElecSuper clone and was ignored.
