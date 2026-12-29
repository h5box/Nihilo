Document `AN_SY8303 Rev. 0.9A` (header: `Applications Note: SY8303`, no date printed on pages; PDF metadata title mentions `20151022`). Packing is `reel 3000` (p.9 table).
`theta_jc_bottom` is `-` because TSOT23-8 has no exposed pad; p.2 prints `θJC = 11.2 °C/W` (Note 2: measured at Pin 2). `θJA = 60.2 °C/W` (4-layer JEDEC 51-3 board, TA=25 °C).
`BS` has no absolute GND rating; `BS-LX` is 4 V max, entered as `over-supply` with `counts_from` `LX`.
`feedback_current` (`IFB`, `VFB=VCC`) is printed `-50..50 nA`, entered as `most 50 nA` per forms.md §1 rule 9.
`EN` thresholds (`VENL` min 0.6 V, `VENH` max 1.5 V, p.3) are placed in `enable_fall` / `enable_rise` per forms.md §9 ("with 'high' under MAX"). Pin 2 description says "Do not float."
`overload` is `hiccup` per p.5 Short Circuit Protection waveforms (periodic retry bursts of IL); p.1 text states "Cycle-by-cycle peak current limitation; Short circuit protection" without naming hiccup.
`light_load` is `-` (text says "ultra low quiescent operating to achieve high efficiency under light load" without specifying skip/fixed/pin). Oscillator accuracy is ±15% (`Fsw = 10^5/RFS kHz`, RFS in kΩ).
`input_capacitor`: least 4.7 µF (p.2 "at least 4.7uF"), typical 4.7 µF (p.6 "recommended"). `output_capacitor`: least 22 µF (p.6 "greater than 22uF"). No numerical inductor value is printed (formula only, DCR < 50 mΩ).
TSOT23-8 (p.8): no recommended PCB land pattern is provided (`land_*` all `-`). Extra dims: standoff 0.01–0.10 mm, lead thickness 0.08–0.20 mm, foot angle 0–8°.
