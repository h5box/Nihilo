AMR (anisotropic magnetoresistive) sensor ICs, not Hall-effect; responds to N or S pole parallel to the package (`axis=along`, p.2 and Fig. 4 p.6).
Datasheet 50095501 Rev A fetched from RS Components (`prod-edam.honeywell.com` returned HTTP 403, not retried).
Active polarity (`active`: low or high near magnet) is not stated in this datasheet, so left as `-`.
Table 3 (p.4) prints `Output (load) current` TYP 100 uA, MAX 150 uA; `amps` uses 150 uA and `max OUTPUT` uses VOL test load 100 uA (Table 1A p.3).
Table 3 shows `ESD SENSITIVITY: CLASS 2` badge without a numeric HBM voltage, so `esd-hbm` is `-`.
Table 1A (p.3, -40..85 C, 1.65..5.5 V) average current typ is 360 nA (SM351LT) / 310 nA (SM353LT), vs Table 1B (1.8 V, 25 C) which prints 350 nA typ for both (max 620 / 600 nA).
`period` uses Table 1A `Sleep time` 30/100/180 ms (Table 1B prints 90/100/120 ms); `Awake time` is 15 us typ (not added to sleep time).
`hysteresis` min cell has `*`: footnote says hysteresis can reach 0.1 G at 1.65 V and -40 C; `startup_time` 10 us is from the p.4 NOTICE box.
Table 3 also prints soldering temperature max 265 C (<10 s); SOT-23 dimensions (Fig. 4 p.6) are reference-only without tolerances (body height above standoff 1.20 mm, total 1.45 mm); 0.60 mm is total lead overhang from body parting line to tip ((2.80-1.60)/2), not foot length, so lead_length is -.
