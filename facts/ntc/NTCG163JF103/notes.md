Source is TDK's Chinese automotive-grade NTCG catalog (tpd_automotive_ntc-thermistor_ntcg_zh, March 2017, AEC-Q200) served by LCSC for C435270; TDK refuses automated requests.
NTCG163JF103FT1 (125 C commercial grade) is not in this catalog, so its row in source.csv is `-`; TDK's Sept 2024 commercial catalog (LCSC C76589, tpd_commercial_ntc-thermistor_ntcg_en) lists it with 100 mW max power, -40C..125C ambient, and the same R25, B constants, 0.31 mA current, 1 mW/C dissipation, 1608 case, land pattern, and 4000/reel packing.
LCSC also serves a 2011 1-page TDK-EPC sheet for NTCG163JF103FT1S (C406719) that gives P25 = 100 mW/25 C in still air rather than 125 mW (footnote on p. 6 says rated power depends on board layout); its R-T nominal column matches p. 9 here identically.
Permissible operating current (0.31 mA) is defined on p. 17 as the max load current for <=1 C self-heating, not 0.1 C.
Thermal time constant and maximum voltage are not given numerically in the catalog.
In case.csv, 1608 is JIS 1608 (EIA 0603); the 0.8+/-0.1 mm width arrow spans the terminal caps, so it is entered for both body_along and lead_width.
