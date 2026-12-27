Maker listed as Analog Devices; PDF bears Linear Technology (`2057f`, `LT 0513`, copyright 2013, initial release with no Rev letter).
`LTC2057HS8#PBF` uses the S8 package; `LTC2057HV` S8 variants are listed in `source.csv` with `operating=4.75V..60V` (abs max 65V vs 40V).
No packing quantity is printed in Order Information (`#TRPBF` denotes tape and reel without count), so `packing` is `-`.
`absolute` low for `-IN`, `+IN`, `nSD`, `SDCOM` is `V- - 0.3V` (relative to `V-`, left `-`); differential abs max: `±6V` (`-IN - +IN`), `-0.3V..5.3V` (`nSD - SDCOM`); input current `±10mA`.
`SDCOM` (p16: reference voltage for `nSD`) is marked `analog`; p22 Table 2 operating ranges are rail-relative (`SDCOM`: `V-..V+-2V`; `nSD`: `V-..V+`; `nSD-SDCOM`: `-0.2V..5.2V`).
Characteristics use p4 (`VS=±2.5V`) over p5 (`VS=±15V`) per rule 1.6d; `IB` max reaches 3.5nA over `-40C..125C` (p4) and 6.0nA at ±15V (p5); `SRRISE=1.2V/us` (first printed) vs `SRFALL=0.45V/us` (p1 headline).
`VOL-V-` and `V+-VOH` list current loads (no `RL`); `No Load` entered with `rl=-` (`ISINK=1mA`: 35/90mV, `5mA`: 180/415mV; `ISOURCE=1mA`: 50/115mV, `5mA`: 250/535mV on p4).
p31 recommended solder pad layout is in inches only, converted exactly (`×25.4`): `land_pitch=.050 BSC`, `land_outer=.245 MIN`, `land_inner=.160±.005`, `land_length=.045±.005`, `land_width=.030±.005`.
`counts_from` groups `pin=nSD/-IN/+IN/SDCOM` because `facts.py:290` `.strip("-")` strips the leading `-` from a standalone `pin=-IN`.
