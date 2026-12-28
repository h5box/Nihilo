REF20xx is a dual-output series voltage reference providing both `VREF` and `VBIAS` (`VREF/2`); for `REF2033AIDDCR`, `VREF=3.3V` and `VBIAS=1.65V` (p3). Both outputs share the specifications in Section 6.5 (p6).
Addendum date is 9-Sep-2026 (p28-29) and `DDC0005A` (SOT-23-THIN, 5-pin) drawing is `4220752/C 08/2024` (p34-35). `REF2025AISDDCR` is a matte-Sn corrosion-resistant variant (p1); `.B`/`G4` suffixes are omitted per Section 2.
Section 6.1 (p5) lists `Operating` temperature `-55C..150C` (abs max); `ambient` uses `-40C..125C` from Addendum Op temp (p28) and Section 6.5 (p6).
Section 6.2 (p5) gives HBM `+-2500V` and CDM `+-1500V`. Section 6.4 (p5) gives `RthetaJC(top)=40.2 C/W` and `RthetaJC(bot)=N/A`.
Section 6.3 (p5) gives `VIN` min as `VREF + 0.02V` (formula-dependent: `3.32V` for REF2033 at `IL=0mA, TA=25C`), so `operating` `low` is `-`.
Section 6.5 (p6) prints `enable` active high min as `VIN - 0.7V` (formula-dependent, so `enable_high` is `-`) and shutdown max as `0.7V` (`enable_low=0.7V`). Behavior when `EN` is open/floating is not stated.
`quiescent_current` (`360 typ / 460 max uA`) and `shutdown_current` (`3.3 typ / 9 max uA`) use 25C typ and `-40C..125C` max (25C max: `430 uA` and `5 uA`).
`load_regulation` records the sourcing row (`8 typ / 20 max ppm/mA`, `0..20mA`); sinking (`0..-20mA`) has the same `8 / 20 ppm/mA`.
Misprint p1 Description says tracking is "6ppm/°C (maximum) across -40°C to 125°C", whereas Features (p1), Section 6.5 (p6), and Section 8.3.1 (p17) say 6ppm/°C max for -40..85°C and 7ppm/°C max for -40..125°C.
Misprint p35 land pattern title reads "EXPLOSED METAL SHOWN" instead of "EXPOSED METAL SHOWN".
