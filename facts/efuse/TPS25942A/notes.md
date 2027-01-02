`amps` (5A) is from p. 1 title since Section 7.3 gives no continuous current (adjustable limit goes up to 5.3 A; `IN` 10-ms transient abs max is 22 V).
`max` (10mA) for `PGOOD` and `nFLT` is from Section 7.1 abs max sink current (no recommended current or `VOL` is printed; `R_FLT` and `R_PGOOD` are tested at 5 mA sinking).
`quiescent_current` and `shutdown_current` have three rows (`VIN = 3/12/18 V`); the first row (`3 V`) is taken per Rule 1.6d (`I_Q(OFF)` is up to 25 uA max at 18 V).
`limit_set` omits the `R_ILIM = SHORT` single-point fault row (0.55..0.8 A, typ 0.67 A) and thermal-foldback `I_OS`; `fast_trip` is the formula `1.5 * I_LIM + 0.375 A` (p. 8), so left `-`.
`slope_open` uses the first `C_dVdT = open` line in Table 7.6 (0.12 ms typ to 4.5 V); the second line to 11 V is 0.25/0.37/0.5 ms, and Section 9.3.3 (p. 23) states an internal ramp rate of 30 V/ms.
`reverse_threshold` (3/9.3/15 mV) is `V_OUT - V_IN` (output above input), converted from Table 7.5 `V_REVTH = V_IN - V_OUT = -15/-9.3/-3 mV`.
`EN/UVLO` also has a low-Iq shutdown falling threshold `V_SHUTF = 0.3/0.47/0.63 V` (66 mV typ hyst, p. 7) and must not be left floating (p. 22).
`lockout_fall` (2.1 V) is from Section 9.3.6 text (p. 25, `V_UVF = 2.1 V`), whereas Table 7.5 gives `V_UVR = 2.3 V` typ and `V_UVRhys = 116 mV` typ (~2.18 V, Fig. 1 p. 10).
Rectangular WQFN-20 (`RVC0020A`): `across` is the 3.0 mm axis between 6-pin rows (`land_centres = 2.8 mm`) and `along` is the 4.0 mm axis (centres between 4-pin rows = 3.8 mm, p. 56).
