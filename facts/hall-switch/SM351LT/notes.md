Source is Rev A (`50095501-A-EN`, April 2014) from `assets.rs-online.com`; Honeywell's `prod-edam.honeywell.com` (newer Rev C/D) returned HTTP 403 on `robots.txt` and was not accessed.
These are AMR (magnetoresistive) sensors sensing fields parallel to the package face (`axis=along`, Fig. 4 p. 6 and p. 2 text).
`active` is left `-`: Rev A does not state in text or tables whether `OUTPUT` is low or high when a magnet is present (only "ON or OFF state" on p. 4).
Table 1A vs Table 1B contradict each other on typical average current at 1.8 V, 25 °C: Table 1A gives 360 nA (SM351LT) / 310 nA (SM353LT), whereas Table 1B gives 350 nA for both; Table 1A was used per rule 1.6d (and covers the widest range: max 6640 nA / 6350 nA).
`period` uses `Sleep time` from Table 1A (`30..180 ms`, typ `100 ms`; awake time is `15 us` typ, not added). Table 1B gives `90..120 ms` at 1.8 V, 25 °C.
`hysteresis` footnote `*` on p. 4 states hysteresis can reach `0.1 G` at `1.65 V` and `-40 °C`.
`limits.csv` `max` for `OUTPUT` uses `100 uA` (test current of `VOL`/`VOH` in Table 1A); Table 3 gives `Output (load) current` typ `100 uA`, max `150 uA` (`amps`).
Page 4 shows `ESD SENSITIVITY: CLASS 2` with no numeric voltage printed, so `esd-hbm` is `-`.
No recommended PCB land pattern is printed; in `case.csv`, `height` is `1.45 mm` (seating plane to top; body alone is `1.20 mm`) and `0.60 mm` is lead tip to body edge (not foot length).
Note SOT-23 pinout differs from many Hall switches: pad 1 `VCC`, pad 2 `OUTPUT`, pad 3 `GND` (Fig. 4 p. 6).
