Document is DocID13990 Rev 4 (20-Oct-2015), 17 pages. DIP-8 order code `L6387E` is omitted from `source.csv` because it is a different package from `L6387ED` (SO-8). Packing quantities for tube/reel are not printed.
Table 1 (p4) prints `VOUT` absolute maximum as `-3 to VBOOT -18 V`, copied literally as `absolute low=-3V` and `over-supply high=-18V` (`counts_from VBOOT`); Table 3 note 1 clarifies `VOUT` is `-3 to 580 V` when `VBOOT - VOUT < 18 V` (and `VBOOT` max is 618 V).
Table 1 `Ptot = 750 mW` is specified at `TJ = 85 °C` rather than 25 °C ambient, so `limits.csv` `watts` is `-`. `ambient` temperature is not specified (only `TJ = -45..125 °C` in Table 3).
Table 3 gives `VBS = VBOOT - VOUT <= 17 V` (recorded in `boot_operating`), so `operating VBOOT` against ground is `-,-`. Allowed output slew rate `dVOUT/dt` is 50 V/ns (p4).
No UVLO on the high-side floating supply (`VBS`/`VBOOT`); UVLO is on `VCC` only (p3, p6).
Internal bootstrap driver is a patented DMOS synchronous switch with series diode (`Rdson = 125 ohm` typ at `VCC >= 12.5 V`, p6, p9); diode forward voltage `Vf` is not printed.
Table 6 also lists `IQCCU` = 150 typ / 220 max uA at `VCC <= 5 V` (undervoltage), `ILK` = 10 uA max at `Vhvg = VOUT = VBOOT = 600 V`, and `Iil` = 1 uA max at `VIN = 0 V` (`input_current` uses the larger `Iih` = 50 typ / 70 max uA).
Inputs have Schmitt triggers with pull-down resistors (p1, p3), resistance value not printed. Table 6 gives `Vih` in Min (3.6 V) and `Vil` in Max (1.5 V), so recorded as `input_high`/`input_low`.
No dead-time generator or RDT pin; interlocking prevents simultaneous HVG and LVG high (p8, Table 7). Output low level guaranteed <= 0.3 V at Isink = 10 mA (p5 note 1).
SO-8 datasheet pages 14-15 give only the mechanical outline (Figure 11, Table 9), with no recommended PCB land pattern (`land_*` are `-`).
