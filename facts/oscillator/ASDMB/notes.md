Source: Abracon `ASDMB.pdf` (`Revision: I`, `Initial Release 1/8/2025`, 10 pages, no document number).
Order number `ASDMB-25.000MHZ-LC-T` is not printed in full; decoded from p. 6 key (`L` = -40°C..+85°C, `C` = ±50 ppm overall stability, blank load = 15 pF std, `T` = 1000 pcs/reel per pp. 6, 9, 10).
`limits.csv`: `operating` `Vdd` copied from p. 1 (`1.8V`..`3.3V`); pp. 2–4 give rails `1.8±0.15V`, `2.5±0.2V`, `3.3±0.3V`. `Output` is absent from p. 5 abs max (`Input voltage` `-0.3V` to `Vdd+0.3V` applied to `Standby`). p. 5 also lists Storage `-55..+150 °C`, ESD MM `400 V`, CDM `1500 V`.
`edge` and `supply_current` follow `forms.md` §1.6.d (first printed table, p. 2, `Vdd=1.8V±0.15V`, `CL=15pF` std, `1.0–39.9999MHz`). Other rails: `edge` Tr (`CL=15pF`) is `1.0` typ / `2.0` max ns at both `2.5V` (p. 3) and `3.3V` (p. 4); `supply_current` (`CL=0pF`) is `6`/`15` mA at `2.5V` (p. 3) and `7`/`15` mA at `3.3V` (p. 4).
`output_low` (`0.2*Vdd` max) and `output_high` (`0.8*Vdd` min) are identical across `1.8V`/`2.5V`/`3.3V` for `CL=15pF`.
`Standby` thresholds on p. 1 (`VIH≥0.75*Vdd` or Open = Oscillation, `VIL<0.25*Vdd` = Hi Z) entered as `enable_high`/`enable_low` (`xVCC`).
`case.csv`: mm values from p. 7 brackets; `across` = 2.00 mm (rows `{1,2}` and `{4,3}`, matching printed `1.65` mm row pitch and `0.85` mm land pad extension over the 2.00 mm edge), `along` = 2.50 mm. `land_centres` and `land_outer` left `-` rather than computed.
Page 7 recommends a `0.01 uF` bypass capacitor between pins 2 (`GND`) and 4 (`Vdd`). Page 1 notes MSL Level 1 and `10 kΩ` min output load resistance.
