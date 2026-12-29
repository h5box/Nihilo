Source is Nexperia `PMEG10020ELR` v.2 (7 May 2015, 15 pp, SOD123W; also referred to as CFP3 in later Nexperia documents). Table 3 prints `PMEG10020ELR` without packing suffix `X` and omits reel/packing info (`packing` = `-`).
`peak-amps` (`IFSM` = 50 A) is specified for an 8 ms **square wave** (not half-sine), `Tj(init) = 25 C`; `surge_time` = `8 ms`.
Table 5 also gives continuous DC `IF = 2.8 A` at `Tsp = 155 C`, and two `IF(AV) = 2 A` ratings (square wave, delta = 0.5, f = 20 kHz): `Tsp <= 160 C` (chosen for `amps_temperature` as `where=lead`) and `Tamb <= 80 C` on Al2O3 ceramic PCB [1].
`watts` (`Ptot` = 680 mW) and `theta-ja` (`Rth(j-a)` = 220 K/W max, written 220C/W) are for FR4 single-sided copper standard footprint [2]; Table 5/6 also list 1150 mW / 130 K/W (1 cm2 pad) and 2140 mW / 70 K/W (Al2O3 ceramic).
`theta_jl` is `Rth(j-sp)` = 18 K/W max (soldering point of cathode tab).
`forward` omits the extra Table 7 line at `Tj = 125 C` (`IF = 2 A`: 635 typ / 740 max mV) because forms.md specifies 25 C.
`forward_curve` (Fig. 4 curve (5), Tj=25 C) was pixel-calibrated at 0.02/0.2/2 A (0.436/0.548/0.773 V); `reverse_curve` (Fig. 5 at VR=20 V) uses Tj=25 C curve (5) = 5.9 nA and Tj=85 C curve (4) = 1.42 uA (nearest curve to 100 C).
`capacitance` (`Cd`, Table 7) uses the first printed line (70 pF typ at `VR = 1 V`); 42 pF at 4 V and 28 pF at 10 V are also printed. `V(BR)R` is 100 V min; `VFRM` is 690 mV typ.
`SOD123W` two-lead convention: `body_across` (2.4..2.8 mm) is along `span` (3.3..3.7 mm), `body_along` (1.5..1.9 mm) is perpendicular.
In Fig. 17 (`sod123w_fr`), copper solder lands are `1.2 x 1.2 mm` (`1.1 x 1.1 mm` is solder paste opening, `4.4`/`2.9` x `2.1`/`1.6` are occupied area).
