Datasheet Rev.5.0 (2019-11-26, 18 pp.) from Farnell mirror (3622533.pdf); Toshiba site also lists a Dec 2026 English PDF (812 KB).
Toshiba omits the closing parenthesis in order numbers: TLP2345(TPL,E (p.16) and EN 60747-5-5 VDE option TLP2345(V4-TPL,E (p.13); both SO6 (11-4L1S), TPL 12-mm pitch tape, 3000/reel.
5-pin SO6 omits pin 2 (pins 1, 3, 4, 5, 6); drawing p.17 prints body height 2.1±0.1 mm and standoff 0.1 mm separately (no overall seated height printed, so height is -).
watts is - because p.3 prints P_D=40 mW (LED, derated ≥110 °C) and P_O=100 mW (detector, derated ≥75 °C) separately, not combined. EN 60747-5-5 fault limits (p.13): I_si=250 mA, P_so=400 mW, T_s=150 °C.
Peak transient LED current I_FPT=1 A (PW≤1 µs, 300 pps); recommended I_F(ON)=2..10 mA, V_F(OFF)=0..0.8 V; requires 0.1 µF ceramic bypass cap between pins 6 and 4 within 1 cm.
Non-inverting buffer output: delay_on=t_pLH (I_F=0->3 mA), delay_off=t_pHL (I_F=3->0 mA); |t_pHL-t_pLH|=4 typ / 40 max ns, t_psk=-70..70 ns.
V_OL=0.026/0.2 V (3.5 mA), 0.047/0.4 V (6.5 mA); V_OH=VCC-0.03 typ / VCC-0.2 min V (-3.5 mA); I_OSL/I_OSH min 150 mA (5.5 V), 160 mA (20 V); I_CCL/I_CCH=2.1 typ (5.5 V), 2.4 typ (30 V), 3 mA max.
Fig. 12.2.1 (p.8) curves stop at 15 mA (I_F max), so light_curve at if=20mA is -. working_voltage is - for TLP2345(TPL,E); V_IORM=707 Vpeak is Option (V4) only (p.13, TLP2345(V4-TPL,E). clearance=5.0 mm min, ti=0.4 mm min, CTI=175.
