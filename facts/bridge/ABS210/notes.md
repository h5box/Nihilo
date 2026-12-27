diodes.com is skipped; used official DS39047 Rev. 3 - 2 PDF mirrored on ja-bots.com (SHA-256 matches other mirrors); could not check whether a newer revision exists on diodes.com.
amps (2.0A) and theta-ja (62.5C/W, per element) apply to Note 6 board (FR-4 1"x1", 2oz, single-sided, 0.56"x0.73" copper pads); Note 5 board (0.1"x0.15" pads) appears only in Fig. 1 (~1.6A at 25C, ~1.35A at 50C).
Maximum Ratings header (p2) states single-phase, half-wave, 60Hz, resistive/inductive load, and "For capacitive load, derate current by 20%."
RθJL (typical, per element) is 25C/W and I²t (1ms < t < 8.3ms) is 14.9A²s (p2); V(BR)R min is 1000V at IR = 5uA.
reverse leakage rows (p2) list TA = +25C and TA = +125C with short-duration pulse test (Note 7); entered as tj=25C and tj=125C.
forward, reverse, capacitance, and RθJA are all specified "Per Element".
source.csv ambient is `-` (no Op Temp column or recommended operating table); TJ, TSTG is -55C..150C in limits.csv junction.
SOPA-4 height is `-`: p4 prints standoff A1 (max 0.20mm) and body thickness A2 (1.20..1.50mm) separately, with no total height A; lead_length is also not printed.
SOPA-4 land layout (p4) prints X1 = 5.00mm along the row (not land_outer); land_outer is Y1 = 6.90mm across; land_centres and land_inner are not printed.
