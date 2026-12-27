Both `TPS2051CDBVR` (0.5 A) and `TPS2065CDBVR` (1 A) are SOT-23-5 (`DBV`), active-high `EN`, with output discharge (`RPD`).
`source.csv` lists all `SOT-23 (DBV) | 5` orderables from Addendum pp.27-29 (skipping `.A`/`.B`/`G4` plating variants), including `905X0205100` (`-40..85 C`, marking `VBYQ`).
`ambient` discrepancy: Addendum pp.27-29 prints `Op temp -40 to 125 C` (recorded), while p.1 Features says `TA = -40 to 85 C` and Sec 6.3 Note 1 notes 85 C derating.
`limits.csv` `absolute`: p.5 also rates `IN` to `OUT` `-6 to 6 V`; `esd-hbm` is `2000 V` (also IEC 61000-4-2 contact ±8 kV, air ±15 kV, CDM ±500 V).
`on_ohms` uses p.8 `-40..125 C` (`97/154 mohm` 0.5 A, `96/154 mohm` 1 A); p.7 gives max `110 mohm` (25 C) and `130 mohm` (`-40..85 C`).
`quiescent_current` (`ISE`) contradiction: p.7 (25 C, 5 V) prints `60/70 uA` (`85 uA` max `-40..85 C`, 5.5 V), while p.8 (`-40..125 C`, typ 5 V 25 C) prints `65/90 uA`; `ISD` is `0.01/10 uA` on p.8 (`0.01/1 uA` 25 C, `2 uA` max `-40..85 C` on p.7).
`leakage` (`Ilkg`, IN->OUT) applies only to `TPS20xxC-2`; reverse leakage `IREV` (OUT->IN) is `0.2/20 uA` at `VOUT=5.5 V, VIN=0 V` (p.8).
`enable`: filled from Sec 6.3 `VIH/VIL` (`2 V` min / `0.7 V` max, p.5); Sec 6.7 prints rising threshold `1/1.45/2 V` and hysteresis `0.07/0.13/0.2 V` (p.8). `enable_open` must not be left open (p.15).
`discharge_ohms` uses p.8 `VIN=VOUT=5 V` (`300/470/800 ohm`); p.8 also lists `VIN=4 V` (`350/560/1200 ohm`) and p.7 25 C (`400/470/600 ohm`). `shutdown_temperature` is `135 C` min in current limit (`155 C` min not in current limit, p.8).
`junction_most` is `-` (`Internally Limited`, p.5). `input_capacitor` is `0.1 uF` min/recommended (p.1, p.4, p.18, p.22; `1..22 uF` aids transients, p.18). `RthetaJACustom` = `139.3 C/W` (p.6).
