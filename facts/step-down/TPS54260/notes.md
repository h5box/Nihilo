Package: two DGQ drawings appear (`DGQ0010H` p50-51 used as first printed, exposed pad 1.45..1.75 x 1.92..2.22 mm; `DGQ0010D` p53-54, exposed pad 1.63..1.83 x 1.69..1.89 mm). Copper thermal land is 2.2 x 3.1 mm (solder-mask-defined; mask opening 1.75 x 2.22 mm on DGQ0010H, 1.83 x 1.89 mm on DGQ0010D).
`source.csv`: `TPS54260DGQ` (tube 80) and `TPS54260DGQR` (reel 2500) listed; `.A`/`.B` plating suffixes omitted; VSON (`DRC`) orderables omitted as a different case.
`limits.csv`: `BOOT-PH` AMR is -0.3 to 8 V (p4), so `BOOT` `absolute` is `-,-` and `over-supply` is `8V` from `PH`. Transient `PH` (10 ns) is -5 to 65 V; `PAD to GND` is -200 to 200 mV (p4).
`limits.csv` `max`: `PWRGD` uses AMR sink current 10 mA (p4); EC table p6 lists 3 mA as `I(PWRGD)` for on-resistance (50 ohm), not VOL.
`limits.csv` `watts`: no fixed power rating (deleted in Rev A, p3); compute from `TJmax = 150 C` and `RthetaJA = 62.5 C/W` (p5).
`output_range`: p11 states output down to 0.8 V reference; no maximum output voltage is printed.
`enable_current`: p5 lists `-3.8 uA` at threshold +50 mV (on) and `-0.9 uA` at -50 mV (off), hysteresis `-2.9 uA`; Figs 27-28 (p15) contradict these with `I1 = 1.18 uA` and `Ihys = 3.35 uA`.
`amplifier_gm` / `power_gm`: p5 prints `310 uS` and `10.5 S` (Rev C changed `A/V` to `S`, p2); entered in `uA/V` and `A/V` per forms.md.
`overload`: peak cycle-by-cycle current limit with frequency foldback (div 8/4/2/1, p21) and SS/TR overload recovery pulldown (p17); entered as `limit`.
`input_capacitor`: p33 requires at least 3 uF effective capacitance; Fig 50 (p29) uses 2 x 2.2 uF = 4.4 uF nominal. `shutdown_release`: p24 says reinitiates below 182 C (same as trip, no hysteresis given).
