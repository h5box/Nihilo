Header says SNVS038H (Jan 2015), but Rev History (p2) says "Revision H (March 2013) to Revision I"; used SNVS038H, rev H, JANUARY 2015.
Excluded `.B` orderable suffixes per forms.md; included LM1085IS-3.3/NOPB, -5.0, -12, -ADJ, and LM1085ISX-5.0/NOPB (all KTT/TO-263-3).
`pins.csv` uses `part` column: pad 1 is GND (`ground`) on -3.3 and ADJ (`analog`) on -ADJ; tab (`EP`) is `power-out` (p3).
`limits.csv`: `absolute` INPUT is VIN-VOUT differential (`over-supply` from OUTPUT: 27 V for -3.3, 29 V for -ADJ, p4); `watts` is `-` ("Internally Limited", p4 typo UNIT `V`; p5 note 4/p7 Fig 5 give 30 W for TO-220 case temp).
`operating` INPUT uses p5 characteristics (4.8V..15V for -3.3; -ADJ only gives 1.5V..15V differential so `-`). `ambient` is from p23 Op temp (-40C..125C).
`values.csv`: p5 `line_regulation` and `load_regulation` UNIT column is blank for -ADJ; used `%` confirmed on p1. `load_regulation` upper end is IFULL LOAD (written `..`). IGND is only printed for fixed parts; -ADJ lists Minimum Load Current 5/10 mA (p6).
`short_current` for -ADJ uses ILIMIT at VIN-VOUT=25V (0.2/0.5 A foldback, p6/Fig 2); -3.3 has no second ILIMIT row. `adjust_range` is `-` (p13 1.2-15 V is non-spec example heading).
`input_capacitor`: p1 marks 10 uF as needed if far from filter caps, p20 demands 10 uF or higher. `output_capacitor`: 10 uF Ta (or 50 uF Al; 22 uF Ta/150 uF Al with Cadj, p11); indefinite max (p12). `shutdown_temperature` not printed.
p12: ADJ pin withstands ±25 V transient to VOUT; internal VOUT-VIN diode handles 10-20 A µs surge (`reverse=diode`). p21 splits TJ(max): 125 C control, 150 C output.
`case.csv` KTT0003B (p30-31): height 4.45-4.64 mm (title 4.83 max); tab protrusion `1.27 MAX` is `tab_length`. Pad 4 land (p31) is stepped: `6.99` total across (`6.99-1.91=5.08` unprinted), `8.33` inner along (`land_below_along`), `1.91x10.8` ear (`land_tab_length`x`land_tab_width`).
