Official English datasheet Rev.1.0 from consonance-elec.com (no doc number or issue date printed; PDF creation metadata 2023-12-18).
CN3767 is a 12 V lead-acid battery charger controller (external P-channel MOSFET and Schottky diode), not a lithium-ion charger; `cells` is left `-` because no cell count is printed.
`VG` and `DRV` absolute max ratings are referenced to `VCC` (`-8 V to VCC + 0.3 V`), not `GND`; `COM` and `MPPT` give only a max (`6.5 V`).
`charge_voltage` is over-charge regulation `VOC` (`14.58..15.02 V`, typ `14.8 V`); float charge mode is `13.35..13.75 V` (typ `13.55 V`, `91.57%` of `VOC`). Switching freq is `300 kHz` (`240..360 kHz`), max duty cycle `94%`, MPPT ref `1.205 V` (`1.18..1.23 V`).
`battery_drain` is `IBAT` (`5..15 uA`) at `VBAT=12 V`; p9 notes total sleep-mode battery drain without blocking diode `D1` is ~`52 uA` (`~8 uA` BAT+CSP plus `~44 uA` to VCC).
Single `UVLO` threshold (`4..6.5 V`, typ `5.2 V`) is recorded in `lockout_fall` per p6 ("falls below 5.2V(Typical)"); p5 also references UVLO for startup; no hysteresis is printed.
`slow_current` is `17.5%` (p1/p5/p6; `VCS = 11/21/31 mV` when `VBAT < 75% x VOC`). Overvoltage trip is `1.05/1.07/1.09 x VOC` (not float) and `0.96/0.98/1.0 x VOC` (float).
`max` sink current for `nCHRG`/`nDONE` is `7 mA` (minimum guaranteed IOL at `1 V`, p4). No `VOL` spec is given for `status_low`.
Recommended input cap combines electrolytic + `1..10 uF` ceramic + `47 nF..1 uF` HF cap in parallel; output cap combines `10 uF` electrolytic + `1..10 uF` ceramic.
No `PD`, `theta-ja`, `TJ`, ESD rating, safety timer, thermal regulation, thermistor input, enable pin, or land pattern is printed. Storage temp `-65..150 C`; lead soldering `260 C` (10 s).
