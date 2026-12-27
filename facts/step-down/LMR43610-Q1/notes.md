Datasheet SNVSBE0H (Rev. H, revised March 2026; 57 PDF pages) with addendum dated 7-Oct-2025; `source.csv` omits `.A` plating variants (10 base codes kept).
source.csv: addendum `Op temp` prints -40 to 150 while p.1 specifies AEC-Q100 Grade 1 (-40C..125C TA, -40C..150C TJ); `MC` variants differ from `MSC` only in spread spectrum (No).
pins.csv: `MSC5` is a MODE/SYNC fixed-2.2 MHz variant (pin 1 = `MODE/SYNC`, pin 9 = numbered `GND` pad).
limits.csv: `SW` transient -3.5 V (<100 ns) excluded from `absolute`; `BOOT` is rated -0.3..5.5 V relative to `SW`; `operating` uses 3..36 V (start-up requires 3.6 V); `max` on `PGOOD` is 4 mA from sec. 7.3.4 (p.16; p.7 gives only `RPGD` at 200 uA, no `VOL`); `theta-ja=84.4 C/W` (JEDEC, not EVM 50 C/W); CDM ESD is 750 V.
values.csv: `MSC5` supports both fixed 5 V (`output_voltage=4.94..5.06 V`) and adjustable (`feedback_voltage=0.99..1.01 V`, max `0.95*VIN`).
values.csv: `frequency_range=0.2..2.5 MHz` is `fSYNC` (RT variants allow 200 kHz..2.2 MHz); `duty_most=98%` (foldback; 87% at 1.85 MHz, 5 V, 1 A).
values.csv: `good_rise` omitted because only `PGD_UV` falling (89/91/94.2%, mislabeled "upper" on p.7) and `PGD_HYST` (1.1/3.3/5.9%) are printed; `shutdown_release=153 C` from sec. 7.3.11 (p.21), `shutdown_hysteresis=15/20 C` from `TSD(hyst)` (p.8).
values.csv: `inductor=2.2 uH`, `output_capacitor=44 uF` (2x22 uF), `input_capacitor=4.7 uF min` (p.31) / `4.8 uF typ` (4.7 uF + 100 nF) from Table 8-1/8-2 (p.29) at 2.2 MHz, 3.3 V (5 V row identical); max COUT rule is min(10x, 1000 uF).
values.csv: `enable_rise=1.16/1.23/1.3 V` (`VEN-VOUT`); `VEN-HYST` is 0.3/0.35/0.4 V (falling threshold not printed); `VEN-WAKE=0.5/0.7/1 V`.
case.csv/lands.csv: `pitch=0.5 mm` is printed on p.53 (p.54 basic coords give 0.5 mm between 2/3 and 0.488 mm between 1/2, not printed); `lands.csv` gives outer bounding boxes for L-shaped pads 1/8 (0.75x0.575) and 4/5 (0.7x0.575, arm height 0.225).
