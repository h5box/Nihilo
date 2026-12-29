Source PDF downloaded from `cdn.promelec.ru` mirror of TDK `inductor_commercial_power_spm6530_en.fm` (`20180711`); `product.tdk.com` returned HTTP 403 and `mouser.com` served a bot challenge, so neither was probed further.
No revision letter is printed, only document date `20180711`; package quantity `1000 pcs/reel` comes from p.3.
`source.csv` lists the 3 target part numbers first, followed by the remaining 7 full commercial `SPM6530T-*` part numbers in the p.1 table (all share case `SPM6530-7.1x6.5`).
Note column order on p.1: `DC resistance` prints `(mΩ)max.` BEFORE `(mΩ)typ.`; visually verified on `p01_table.png`.
`Isat` (20% inductance drop) and `Itemp` (40C self-heating rise) are printed as typical values only (`(A)typ.`). Rated current is the smaller of `Isat` and `Itemp`.
Rated voltage (`volts`) and self-resonant frequency (`resonance`) are not tabulated; p.2 shows `L` vs frequency curves only.
Operating temperature `-40C..125C` includes self-temperature rise (p.1); post-assembly storage is `-40C..125C` (unmounted storage p.4: 5..40C, 10..75% RH, <12 months). Cleaning agents cannot be used (p.1).
Shape drawing p.3 shows `(0.15)` mm ref terminal protrusion height and `(3.8)` mm ref underside gap between terminals; `body_across` and `span` both use `7.1±0.3 mm`. Individual weight `0.656 g` (p.1).
Recommended land pattern p.3 prints `1.85`, `3.7`, `1.85`, and `3.4 mm` with no tolerances (placed in `typical`); `land_centres` and `land_outer` are not explicitly printed and left `-` per §6.
