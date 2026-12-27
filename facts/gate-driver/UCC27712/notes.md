1. `UCC27712D.B` and `UCC27712DR.B` appear on p.37 (Package Option Addendum, 7-Nov-2025) with `-40 to 150 °C` op temp (vs `-40 to 125 °C` non-`.B`); omitted per TI `.B` suffix rule.
2. Datasheet SLUSCE9B header prints `JUNE 2017–REVISED MARCH 2020` (p.1); appended addendum is dated `7-Nov-2025` (p.37–38) and pack materials `10-Aug-2026` (p.39–41).
3. §6.1 (p.4) gives no absolute max voltage for `HS` to `COM` (`operating` `-11V..600V`, `dVHS/dt` ±50 V/ns); `HB–HS` is `-0.3V..24V` (`low` not in `over-supply`); `HO` DC low is `HS-0.3V`.
4. §6.1 transient (<100 ns) limits allow `HO` down to `HS-2V`, `LO` down to `-2V`, and `IOUT_PULSED` `2.8/-1.8 A`; `IOUT_DC` is `0.15 A` (p.4).
5. `junction` uses §6.1 abs max `-40C..150C` (p.4) since §6.3 lists `TA` (`-40C..125C`), not `TJ`; §6.5/§6.6 headers (p.5–6) state `-40°C < TJ < +125°C`.
6. `operating` `VDD` and `boot_operating` (`HB–HS`) use the first printed row `10V..20V` (IGBT applications, p.4); MOSFET applications recommend `10V..17V`.
7. `esd-hbm` is `1500V` per §6.2 (p.4); §10.1 (p.35) notes 2-kV HBM is achievable only with external 100-pF capacitors from each pin to ground.
8. `delay_match` uses the first printed row `tPDRM` (5 ns nom, 30 ns max, p.6); p.1 headline cites `tPDFM` (12 ns nom, 30 ns max, p.6).
9. `supply_current` uses `IQVDD` (190/320 µA, VDD–COM) since `boot_current` is `IQBS` (65/100 µA); total `IQ` is 180/255/420 µA (p.5).
10. `input_rise`/`input_fall` use `vcc=15V` from §6.5 header (p.5), though §7.3.3 (p.16) says thresholds are independent of VDD; `input_current` is `IINH` (1.7/70 µA at 5 V; `IINL` is -5/0/5 µA at 0 V); pull-down ohms unprinted; `case.csv` uses mm in brackets (p.42–43, Note 1: inches controlling); `RθJC(top)`=61.5 °C/W, `ψJB`=57.2 °C/W (p.5).
